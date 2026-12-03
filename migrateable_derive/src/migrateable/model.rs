use std::cmp::Ordering;

use proc_macro2::{Ident, Span};
use quote::{ToTokens, format_ident};
use syn::visit_mut::VisitMut;
use syn::{Data, DeriveInput, Error, Fields, GenericArgument, Lifetime, PathArguments, Result, Type, Variant};

const KIND_HELP: &str =
    "a version's type is one of `Type`, `KeyType`, `RkyvType`, `JsonType` or `MsgpackType`, like `RkyvType<FooV1>`";

/// A `#[derive(Migrateable)]` enum, checked
pub(super) struct Model<'a> {
    pub input: &'a DeriveInput,
    /// Ascending, never empty. The last is the current one.
    pub versions: Vec<Version>,
}

pub(super) struct Version {
    pub ident: Ident,
    pub number: u8,
    pub kind: Kind,
    /// As written, lifetimes and all
    pub ty: Type,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Bytes,
    Key,
    Rkyv,
    Json,
    Msgpack,
}

impl<'a> Model<'a> {
    pub fn parse(input: &'a DeriveInput) -> Result<Self> {
        let Data::Enum(data) = &input.data else {
            return Err(Error::new_spanned(
                &input.ident,
                "Migrateable is derived on an enum of versions, like `enum Foo { V1(RkyvType<FooV1>) }`",
            ));
        };
        if data.variants.is_empty() {
            return Err(Error::new_spanned(&input.ident, "a Migrateable enum needs at least one version"));
        }

        let mut versions: Vec<Version> = Vec::with_capacity(data.variants.len());
        for variant in &data.variants {
            let version = Version::parse(variant)?;
            if let Some(previous) = versions.last() {
                let message = match version.number.cmp(&previous.number) {
                    Ordering::Greater => None,
                    Ordering::Equal => Some(format!("`{}` is declared twice", version.ident)),
                    Ordering::Less => Some(format!(
                        "`{}` has to come before `{}`, since versions go in increasing order",
                        version.ident, previous.ident
                    )),
                };
                if let Some(message) = message {
                    return Err(Error::new_spanned(&variant.ident, message));
                }
            }
            versions.push(version);
        }
        Ok(Self {
            input,
            versions,
        })
    }

    /// The last version. `parse` refuses an enum without any.
    pub fn current(&self) -> &Version {
        &self.versions[self.versions.len() - 1]
    }

    pub fn name(&self) -> String {
        self.input.ident.to_string()
    }
}

impl Version {
    fn parse(variant: &Variant) -> Result<Self> {
        let number = parse_number(&variant.ident)?;
        let field = match &variant.fields {
            Fields::Unnamed(fields) if fields.unnamed.len() == 1 => &fields.unnamed[0],
            _ => return Err(Error::new_spanned(variant, "a version holds exactly one type, like `V1(RkyvType<FooV1>)`")),
        };
        let Type::Path(path) = &field.ty else {
            return Err(Error::new_spanned(&field.ty, KIND_HELP));
        };
        let Some(alias) = path.path.segments.last() else {
            return Err(Error::new_spanned(&field.ty, KIND_HELP));
        };
        let kind = Kind::from_alias(&alias.ident).ok_or_else(|| Error::new_spanned(&alias.ident, KIND_HELP))?;
        if let Some(feature) = kind.missing_feature() {
            return Err(Error::new_spanned(&alias.ident, format!("`{}` needs migrateable's `{feature}` feature", alias.ident)));
        }

        let ty = match &alias.arguments {
            PathArguments::AngleBracketed(args) if args.args.len() == 1 => match &args.args[0] {
                GenericArgument::Type(ty) => Some(ty.clone()),
                _ => None,
            },
            _ => None,
        };
        let ty = ty.ok_or_else(|| {
            Error::new_spanned(alias, format!("`{0}` takes the version's type, like `{0}<FooV1>`", alias.ident))
        })?;

        Ok(Self {
            number,
            ident: variant.ident.clone(),
            kind,
            ty,
        })
    }

    /// The type with every lifetime as `'_`, for values borrowed from the bytes being migrated
    pub fn local_ty(&self) -> Type {
        with_lifetimes(&self.ty, "_").0
    }

    pub fn type_name(&self) -> String {
        tidy(&self.ty.to_token_stream().to_string())
    }
}

/// `V1` to `V255`. The number is stored, so it has to be written out exactly.
fn parse_number(ident: &Ident) -> Result<u8> {
    let name = ident.to_string();
    let digits = name.strip_prefix('V').filter(|digits| {
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && (digits.len() == 1 || !digits.starts_with('0'))
    });
    let Some(digits) = digits else {
        return Err(Error::new_spanned(
            ident,
            format!("`{name}` isn't a version: versions are named `V1` to `V255`, and the number is stored"),
        ));
    };
    digits
        .parse()
        .ok()
        .filter(|&number| number != 0)
        .ok_or_else(|| Error::new_spanned(ident, format!("`{name}` is out of range: versions go from `V1` to `V255`")))
}

impl Kind {
    fn from_alias(alias: &Ident) -> Option<Self> {
        Some(match alias.to_string().as_str() {
            "Type" => Self::Bytes,
            "KeyType" => Self::Key,
            "RkyvType" => Self::Rkyv,
            "JsonType" => Self::Json,
            "MsgpackType" => Self::Msgpack,
            _ => return None,
        })
    }

    fn missing_feature(self) -> Option<&'static str> {
        match self {
            Self::Json if !cfg!(feature = "json") => Some("json"),
            Self::Msgpack if !cfg!(feature = "msgpack") => Some("msgpack"),
            _ => None,
        }
    }

    /// Its `MigrateDataKind` variant
    pub fn variant(self) -> Ident {
        format_ident!(
            "{}",
            match self {
                Self::Bytes => "Bytes",
                Self::Key => "Key",
                Self::Rkyv => "Rkyv",
                Self::Json => "Json",
                Self::Msgpack => "Msgpack",
            }
        )
    }

    /// As messages name it, and the suffix of its `decode_` and `encode_` functions in `__private`
    pub fn name(self) -> &'static str {
        match self {
            Self::Bytes => "bytes",
            Self::Key => "key",
            Self::Rkyv => "rkyv",
            Self::Json => "json",
            Self::Msgpack => "msgpack",
        }
    }
}

/// `ty` with every lifetime renamed to `name`, and whether it had any
pub(super) fn with_lifetimes(ty: &Type, name: &str) -> (Type, bool) {
    struct Rename<'a> {
        name: &'a str,
        found: bool,
    }
    impl VisitMut for Rename<'_> {
        fn visit_lifetime_mut(&mut self, lifetime: &mut Lifetime) {
            *lifetime = Lifetime::new(&format!("'{}", self.name), Span::call_site());
            self.found = true;
        }
    }

    let mut ty = ty.clone();
    let mut rename = Rename {
        name,
        found: false,
    };
    rename.visit_type_mut(&mut ty);
    (ty, rename.found)
}

/// A type's tokens as people write them, for messages
fn tidy(tokens: &str) -> String {
    tokens.replace(" < ", "<").replace("< ", "<").replace(" >", ">").replace(" ,", ",").replace(" :: ", "::")
}

#[cfg(test)]
mod tests {
    use syn::{DeriveInput, parse_quote};

    use super::Model;

    #[track_caller]
    fn assert_error(input: DeriveInput, phrase: &str) {
        match Model::parse(&input) {
            Ok(_) => panic!("expected an error containing {phrase:?}"),
            Err(error) => assert!(error.to_string().contains(phrase), "{error:?} doesn't contain {phrase:?}"),
        }
    }

    #[test]
    fn valid() {
        let input = parse_quote!(
            enum Foo {
                V1(Type<Vec<u8>>),
                V3(KeyType<FooKeyV3<'static>>),
                V255(RkyvType<FooV255>),
            }
        );
        let model = Model::parse(&input).unwrap();
        let numbers: Vec<_> = model.versions.iter().map(|version| version.number).collect();
        assert_eq!(numbers, [1, 3, 255]);
        assert_eq!(model.current().type_name(), "FooV255");
    }

    #[test]
    fn not_an_enum() {
        assert_error(
            parse_quote!(
                struct Foo(RkyvType<FooV1>);
            ),
            "derived on an enum of versions",
        );
        assert_error(parse_quote!(union Foo { a: u8 }), "derived on an enum of versions");
    }

    #[test]
    fn no_versions() {
        assert_error(
            parse_quote!(
                enum Foo {}
            ),
            "needs at least one version",
        );
    }

    #[test]
    fn not_one_unnamed_field() {
        assert_error(
            parse_quote!(
                enum Foo {
                    V1,
                }
            ),
            "holds exactly one type",
        );
        assert_error(
            parse_quote!(
                enum Foo {
                    V1 {
                        value: RkyvType<FooV1>,
                    },
                }
            ),
            "holds exactly one type",
        );
        assert_error(
            parse_quote!(
                enum Foo {
                    V1(RkyvType<FooV1>, RkyvType<FooV1>),
                }
            ),
            "holds exactly one type",
        );
    }

    #[test]
    fn unknown_alias() {
        assert_error(
            parse_quote!(
                enum Foo {
                    V1(FooV1),
                }
            ),
            "is one of `Type`, `KeyType`",
        );
        assert_error(
            parse_quote!(
                enum Foo {
                    V1(&'static str),
                }
            ),
            "is one of `Type`, `KeyType`",
        );
        assert_error(
            parse_quote!(
                enum Foo {
                    V1(BincodeType<FooV1>),
                }
            ),
            "is one of `Type`, `KeyType`",
        );
    }

    #[test]
    fn alias_without_one_type() {
        assert_error(
            parse_quote!(
                enum Foo {
                    V1(RkyvType),
                }
            ),
            "takes the version's type",
        );
        assert_error(
            parse_quote!(
                enum Foo {
                    V1(RkyvType<FooV1, FooV2>),
                }
            ),
            "takes the version's type",
        );
        assert_error(
            parse_quote!(
                enum Foo {
                    V1(RkyvType<'static>),
                }
            ),
            "takes the version's type",
        );
    }

    #[test]
    fn not_a_version_name() {
        for name in ["Foo1", "V", "v1", "V1a", "V01", "V00"] {
            let ident = syn::Ident::new(name, proc_macro2::Span::call_site());
            assert_error(parse_quote!(enum Foo { #ident(RkyvType<FooV1>) }), "isn't a version");
        }
    }

    #[test]
    fn out_of_range() {
        assert_error(
            parse_quote!(
                enum Foo {
                    V0(RkyvType<FooV0>),
                }
            ),
            "is out of range",
        );
        assert_error(
            parse_quote!(
                enum Foo {
                    V256(RkyvType<FooV256>),
                }
            ),
            "is out of range",
        );
    }

    #[test]
    fn duplicate() {
        assert_error(
            parse_quote!(
                enum Foo {
                    V1(RkyvType<FooV1>),
                    V1(RkyvType<FooV1>),
                }
            ),
            "`V1` is declared twice",
        );
    }

    #[test]
    fn decrease() {
        assert_error(
            parse_quote!(
                enum Foo {
                    V2(RkyvType<FooV2>),
                    V1(RkyvType<FooV1>),
                }
            ),
            "`V1` has to come before `V2`",
        );
    }

    #[test]
    fn kind_without_its_feature() {
        for (alias, feature) in [("JsonType", "json"), ("MsgpackType", "msgpack")] {
            let ident = syn::Ident::new(alias, proc_macro2::Span::call_site());
            let input = parse_quote!(enum Foo { V1(#ident<FooV1>) });
            let enabled = match feature {
                "json" => cfg!(feature = "json"),
                _ => cfg!(feature = "msgpack"),
            };
            if enabled {
                assert!(Model::parse(&input).is_ok());
            } else {
                assert_error(input, &format!("needs migrateable's `{feature}` feature"));
            }
        }
    }
}
