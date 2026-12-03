use proc_macro2::{Ident, TokenStream};
use quote::{ToTokens, quote};
use syn::visit_mut::{self, VisitMut};
use syn::{Attribute, Data, DeriveInput, Field, Fields, Type, parse_quote, punctuated};

use crate::tokens::Hasher;

/// The attributes that change what's stored, hashed wherever they sit on the item, its variants and its fields:
/// - `repr`: field order, alignment and an enum's discriminant type, which rkyv archives with
/// - `rkyv`: rkyv's own options, like `with` wrappers, `remote` and `compare`
/// - `storekey`: storekey's encoding options
/// - `msgpack`: zerompk's, which can rename or reorder what MessagePack holds
///
/// Everything else (docs, `serde`, `specta` and the rest) is left out.
const LAYOUT_ATTRIBUTES: [&str; 4] = ["repr", "rkyv", "storekey", "msgpack"];

/// `impl HashedTypeDef`. What the derive can see (the shape, names and layout attributes) is hashed now, and folded
/// together with each field type's hash and the const params' values when the constant is evaluated. The type's own
/// name, its params' names, bounds and where clause are left out, so renaming any of them keeps the hash.
pub(crate) fn expand(input: &DeriveInput, m: &TokenStream) -> TokenStream {
    let mut hasher = Hasher::new();
    let mut types = Vec::new();

    let generics = &input.generics;
    hasher.number(generics.lifetimes().count());
    hasher.number(generics.type_params().count());
    hasher.number(generics.const_params().count());
    attributes(&mut hasher, &input.attrs);
    match &input.data {
        Data::Struct(data) => {
            hasher.str("struct");
            fields(&mut hasher, shape(&data.fields), data.fields.iter(), &mut types);
        }
        Data::Enum(data) => {
            hasher.str("enum");
            hasher.number(data.variants.len());
            for variant in &data.variants {
                hasher.str(&variant.ident.to_string());
                attributes(&mut hasher, &variant.attrs);
                match &variant.discriminant {
                    Some((_, discriminant)) => hasher.tokens(discriminant.to_token_stream()),
                    None => hasher.str(""),
                }
                fields(&mut hasher, shape(&variant.fields), variant.fields.iter(), &mut types);
            }
        }
        Data::Union(data) => {
            hasher.str("union");
            fields(&mut hasher, "named", data.fields.named.iter(), &mut types);
        }
    }
    let structure = hasher.finish();

    let mut self_references = SelfReferences {
        ident: &input.ident,
        recursive: parse_quote!(#m::__private::Recursive),
    };
    for ty in &mut types {
        self_references.visit_type_mut(ty);
    }

    let mut bounded = generics.clone();
    let predicates = &mut bounded.make_where_clause().predicates;
    for param in generics.type_params() {
        let param = &param.ident;
        predicates.push(parse_quote!(#param: #m::HashedTypeDef));
    }
    let (impl_generics, ty_generics, where_clause) = bounded.split_for_impl();
    let const_params = generics.const_params().map(|param| &param.ident);
    let ident = &input.ident;

    quote! {
        #[automatically_derived]
        impl #impl_generics #m::HashedTypeDef for #ident #ty_generics #where_clause {
            const TYPE_HASH: u128 = #m::__private::fold_hashes(#structure, &[
                #(<#types as #m::HashedTypeDef>::TYPE_HASH,)*
                #(#const_params as u128,)*
            ]);
        }
    }
}

fn shape(fields: &Fields) -> &'static str {
    match fields {
        Fields::Named(_) => "named",
        Fields::Unnamed(_) => "unnamed",
        Fields::Unit => "unit",
    }
}

/// Fields in order: their shape, then each one's name (when named) and layout attributes. Their types go in `types`.
fn fields(hasher: &mut Hasher, shape: &str, fields: punctuated::Iter<'_, Field>, types: &mut Vec<Type>) {
    hasher.str(shape);
    hasher.number(fields.len());
    for field in fields {
        if let Some(ident) = &field.ident {
            hasher.str(&ident.to_string());
        }
        attributes(hasher, &field.attrs);
        types.push(field.ty.clone());
    }
}

/// Puts `Recursive` wherever a field's type names the type itself, whose hash would otherwise need its own to
/// evaluate. Types naming each other in a loop still can't be hashed.
struct SelfReferences<'a> {
    ident: &'a Ident,
    recursive: Type,
}

impl VisitMut for SelfReferences<'_> {
    fn visit_type_mut(&mut self, ty: &mut Type) {
        if let Type::Path(path) = ty
            && path.qself.is_none()
            && (path.path.is_ident("Self") || path.path.segments.len() == 1 && path.path.segments[0].ident == *self.ident)
        {
            *ty = self.recursive.clone();
        } else {
            visit_mut::visit_type_mut(self, ty);
        }
    }
}

fn attributes(hasher: &mut Hasher, attrs: &[Attribute]) {
    let layout: Vec<_> = attrs.iter().filter(|attr| LAYOUT_ATTRIBUTES.iter().any(|name| attr.path().is_ident(name))).collect();
    hasher.number(layout.len());
    for attr in layout {
        hasher.tokens(attr.meta.to_token_stream());
    }
}
