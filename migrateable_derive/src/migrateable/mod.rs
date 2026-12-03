mod codegen;
mod model;

use proc_macro2::TokenStream;
use syn::DeriveInput;

pub(crate) fn expand(input: &DeriveInput, krate: &TokenStream) -> syn::Result<TokenStream> {
    Ok(codegen::generate(&model::Model::parse(input)?, krate))
}
