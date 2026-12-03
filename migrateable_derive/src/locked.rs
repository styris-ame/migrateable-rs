use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::{Data, DeriveInput, Error, GenericParam, LitInt, Result, Visibility};

/// `#[locked(0x…)]`, read
struct Lock {
    hash: u128,
    literal: LitInt,
}

pub(crate) fn expand(input: &DeriveInput, m: &TokenStream) -> Result<TokenStream> {
    if let Some(param) = input.generics.params.iter().find(|p| !matches!(p, GenericParam::Lifetime(_))) {
        return Err(Error::new_spanned(
            param,
            "Locked can't be derived on a type with type or const parameters, since each use of it hashes differently",
        ));
    }

    let lock = read_lock(input)?;
    let hash_impl = crate::hash::expand(input, m);
    let ident = &input.ident;
    let name = ident.to_string();
    let lifetimes: Vec<_> = input.generics.lifetimes().map(|_| quote!('static)).collect();
    let args = (!lifetimes.is_empty()).then(|| quote!(<#(#lifetimes),*>));
    let current = quote!(<#ident #args as #m::HashedTypeDef>::TYPE_HASH);
    // Without `display:`, const_panic quotes a string that isn't a literal
    let path = quote!(display: ::core::concat!(::core::module_path!(), "::", #name, "|"));

    // A type that matches its lock reports nothing even while discovering, so its crate still compiles and the
    // bins and tests after it get checked too
    let Some(Lock {
        hash,
        literal,
    }) = lock
    else {
        if !discovering() {
            return Ok(hash_impl);
        }
        let start = item_start(input);
        let marker = marker("unlocked", start);
        let panic = concat_panic(m, start);
        return Ok(quote! {
            #hash_impl
            const _: () = #panic(#marker, #path, hex: #current, "||");
        });
    };

    let at = literal.span();
    let panic = concat_panic(m, at);
    let report = if discovering() {
        let marker = marker("changed", at);
        quote_spanned!(at=> #panic(#marker, #path, hex: #current, "|", hex: #hash, "|"))
    } else {
        let changed = format!("`{name}` changed after it was locked (locked 0x");
        let advice = format!(
            "). Stored data was written with the locked layout, so put the old definition back and add a new version with \
             a migration from it. Only if nothing was ever stored or sent with it, relock it: `migrateable lock --relock \
             {name}`."
        );
        quote_spanned!(at=> #panic(#changed, hex: #hash, ", now 0x", hex: #current, #advice))
    };
    Ok(quote! {
        #hash_impl
        const _: () = if #current != #hash {
            #report
        };
    })
}

/// `concat_panic!` spanned on `at`, which is where rustc points the failed `const`
fn concat_panic(m: &TokenStream, at: Span) -> TokenStream {
    let m: TokenStream = m
        .clone()
        .into_iter()
        .map(|mut token| {
            token.set_span(at);
            token
        })
        .collect();
    quote_spanned!(at=> #m::__private::const_panic::concat_panic!)
}

/// What `migrateable lock` reads, up to the type's path:
/// `MIGRATEABLE_LOCK|state|file|line|column|` then `path::Name|current|locked|`. The location comes first since only
/// the type's module is filled in later, by `module_path!()`.
fn marker(state: &str, at: Span) -> String {
    let span = at.unwrap();
    let file = span.local_file().map_or_else(|| span.file(), |path| path.display().to_string());
    format!("MIGRATEABLE_LOCK|{state}|{file}|{}|{}|", span.line(), span.column())
}

fn read_lock(input: &DeriveInput) -> Result<Option<Lock>> {
    let mut attrs = input.attrs.iter().filter(|attr| attr.path().is_ident("locked"));
    let Some(attr) = attrs.next() else {
        return Ok(None);
    };
    if let Some(extra) = attrs.next() {
        return Err(Error::new_spanned(extra, "a type takes one `#[locked(…)]`"));
    }

    let help = "`#[locked]` takes the hash `migrateable lock` wrote, like `#[locked(0x…)]`";
    let literal: LitInt = attr.parse_args().map_err(|e| Error::new(e.span(), help))?;
    let hash: u128 = literal.base10_parse().map_err(|_| Error::new_spanned(&literal, help))?;
    if hash == 0 {
        return Err(Error::new_spanned(
            &literal,
            "`#[locked(0x0)]` no longer skips the check. Leave the attribute out to keep the type unlocked",
        ));
    }
    Ok(Some(Lock {
        hash,
        literal,
    }))
}

/// Whether `migrateable lock` is finding hashes in this crate. Only the crates it checks report them: a
/// dependency failing to compile would hide the types of every crate after it.
fn discovering() -> bool {
    cfg!(feature = "__lock_discover") && std::env::var_os("CARGO_PRIMARY_PACKAGE").is_some()
}

/// Where `#[locked(…)]` goes: the item's first token after its attributes
fn item_start(input: &DeriveInput) -> Span {
    match &input.vis {
        Visibility::Public(token) => token.span,
        Visibility::Restricted(restricted) => restricted.pub_token.span,
        Visibility::Inherited => match &input.data {
            Data::Struct(data) => data.struct_token.span,
            Data::Enum(data) => data.enum_token.span,
            Data::Union(data) => data.union_token.span,
        },
    }
}
