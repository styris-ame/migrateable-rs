use proc_macro2::TokenStream;
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{ConstParam, GenericParam, TypeParam};

use super::model::{Model, Version, with_lifetimes};

pub(super) fn generate(model: &Model, m: &TokenStream) -> TokenStream {
    let input = model.input;
    let ident = &input.ident;
    let vis = &input.vis;
    let name = model.name();
    let current = model.current();

    let current_static = with_lifetimes(&current.ty, "static").0;
    let (current_lifetimed, has_lifetimes) = with_lifetimes(&current.ty, "c");
    // The current type can use the enum's type and const parameters, which an alias would have to declare too
    let current_alias = input.generics.params.iter().all(|param| matches!(param, GenericParam::Lifetime(_))).then(|| {
        let alias = format_ident!("Current{ident}");
        let params = has_lifetimes.then(|| quote!(<'c>));
        let doc = format!("The current version of `{name}`");
        quote! {
            #[doc = #doc]
            #vis type #alias #params = #current_lifetimed;
        }
    });

    let impl_params: Vec<_> = input
        .generics
        .params
        .iter()
        .filter_map(|param| match param {
            GenericParam::Lifetime(_) => None,
            GenericParam::Type(param) => Some(
                TypeParam {
                    eq_token: None,
                    default: None,
                    ..param.clone()
                }
                .into_token_stream(),
            ),
            GenericParam::Const(param) => Some(
                ConstParam {
                    eq_token: None,
                    default: None,
                    ..param.clone()
                }
                .into_token_stream(),
            ),
        })
        .collect();
    let self_args = input.generics.params.iter().map(|param| match param {
        GenericParam::Lifetime(_) => quote!('static),
        GenericParam::Type(param) => param.ident.to_token_stream(),
        GenericParam::Const(param) => param.ident.to_token_stream(),
    });
    let self_args = (!input.generics.params.is_empty()).then(|| quote!(<#(#self_args),*>));
    let where_clause = &input.generics.where_clause;

    let versions = model.versions.iter().map(|version| {
        let number = version.number;
        let kind = version.kind.variant();
        let ty = with_lifetimes(&version.ty, "static").0;
        quote!(#m::Version {
            number: #number,
            kind: #m::MigrateDataKind::#kind,
            hash: <#ty as #m::HashedTypeDef>::TYPE_HASH,
        })
    });
    let idents = model.versions.iter().map(|version| &version.ident);
    let count = model.versions.len();
    let migrate_fn = migrate_fn(model, m);

    quote! {
        #current_alias

        #[automatically_derived]
        impl<#(#impl_params),*> #m::Migrateable for #ident #self_args #where_clause {
            type Current = #current_static;
            type CurrentLifetimed<'c> = #current_lifetimed;
            const NAME: &'static str = #name;
            const VERSIONS: &'static [#m::Version] = &[#(#versions),*];

            #migrate_fn
        }

        // The variants only declare versions and are never built, which would warn as dead code. An item allowing
        // dead code counts as used, and so do the variants it builds.
        #[automatically_derived]
        #[allow(dead_code)]
        impl<#(#impl_params),*> #ident #self_args #where_clause {
            const __MIGRATEABLE_VERSIONS: [Self; #count] = [#(Self::#idents(::core::marker::PhantomData)),*];
        }
    }
}

/// Decodes the stored version, steps through each `MigrateFrom` up to the current version, then encodes once
fn migrate_fn(model: &Model, m: &TokenStream) -> TokenStream {
    let name = model.name();
    let current = model.current();
    let current_ident = &current.ident;
    let current_number = current.number;
    let already_current = format!("`{name}` {current_ident} is already current");
    let unknown = format!("`{name}` has no V{{}}");
    let refuse = quote! {
        ::core::result::Result::Err(if from == #current_number {
            #m::migrate_error!(#already_current)
        } else {
            #m::migrate_error!(#unknown, from)
        })
    };

    if model.versions.len() == 1 {
        return quote! {
            fn migrate(from: u8, _bytes: &[u8]) -> #m::MigrateResult<::std::vec::Vec<u8>> {
                #refuse
            }
        };
    }

    let arms = model.versions.iter().enumerate().take(model.versions.len() - 1).map(|(index, version)| {
        let number = version.number;
        let ident = &version.ident;
        let local = version.local_ty();
        let decode = format_ident!("decode_{}", version.kind.name());
        let decode_context = format!("decoding `{name}` {ident} (`{}`, {})", version.type_name(), version.kind.name());
        let steps = model.versions[index..].windows(2).map(|pair| step(&pair[0], &pair[1], &name, m));
        quote! {
            #number => {
                let value = #m::__private::#decode::<#local>(bytes).context(#decode_context)?;
                #(#steps)*
                value
            }
        }
    });

    let encode = format_ident!("encode_{}", current.kind.name());
    let encode_context = format!("encoding `{name}` {current_ident} (`{}`, {})", current.type_name(), current.kind.name());
    let current_local = current.local_ty();

    quote! {
        fn migrate(from: u8, bytes: &[u8]) -> #m::MigrateResult<::std::vec::Vec<u8>> {
            use #m::__private::anyhow::Context as _;
            let current: #current_local = match from {
                #(#arms)*
                _ => return #refuse,
            };
            #m::__private::#encode(current).context(#encode_context)
        }
    }
}

/// `value` from `prev` to `next`. The `MigrateFrom` path is spanned on `next`'s type, so a missing impl points at
/// the version that needs it.
fn step(prev: &Version, next: &Version, name: &str, m: &TokenStream) -> TokenStream {
    let (prev_ty, next_ty) = (prev.local_ty(), next.local_ty());
    let number = next.number;
    let migrate_from = quote_spanned! {next.ty.span()=>
        <#next_ty as #m::MigrateFrom<#prev_ty, Self, #number>>::migrate_from
    };
    let context = format!("`{name}` {} → {}", prev.ident, next.ident);
    quote!(let value = #migrate_from(value).context(#context)?;)
}
