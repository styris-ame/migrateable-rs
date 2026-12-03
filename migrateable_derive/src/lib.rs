mod hash;
mod locked;
mod migrateable;
mod tokens;

use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use quote::{format_ident, quote};
use syn::{DeriveInput, parse_macro_input};

/// Derives `Migrateable` on an enum of versions, like `enum Foo { V1(RkyvType<FooV1>), V2(RkyvType<FooV2>) }`.
/// Each name's number is stored, and each version's type after the first implements `MigrateFrom` from the one
/// before it: `impl MigrateFrom<FooV1, Foo, 2> for FooV2`.
#[proc_macro_derive(Migrateable)]
pub fn derive_migrateable(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    migrateable::expand(&input, &crate_path()).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Hashes what a type stores: its shape, its field and variant names, each field's type, and the layout attributes
/// (`repr`, `rkyv`, `storekey`, `msgpack`). Not its own name, its params' names, its bounds, docs or other attributes.
#[proc_macro_derive(HashedTypeDef)]
pub fn derive_hashed_type_def(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    hash::expand(&input, &crate_path()).into()
}

/// Implements `HashedTypeDef` and locks the hash: `#[locked(0x…)]` fails compilation once the type no longer hashes
/// the same. Without the attribute the type is unlocked, and `migrateable lock` writes it.
#[proc_macro_derive(Locked, attributes(locked))]
pub fn derive_locked(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    locked::expand(&input, &crate_path()).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// `migrateable` as the caller names it. Inside migrateable itself, and in its integration tests (which
/// `proc_macro_crate` also reports as the crate itself), `::migrateable` works through its `extern crate self`.
fn crate_path() -> proc_macro2::TokenStream {
    match crate_name("migrateable") {
        Ok(FoundCrate::Name(name)) => {
            let name = format_ident!("{name}");
            quote!(::#name)
        }
        Ok(FoundCrate::Itself) | Err(_) => quote!(::migrateable),
    }
}
