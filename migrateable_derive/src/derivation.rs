use proc_macro2::{Delimiter, Group, Ident, Punct, Spacing, TokenStream, TokenTree};
use quote::{format_ident, quote};
use syn::punctuated::Punctuated;
use syn::{DeriveInput, Error, Item, Meta, Path, Result, Token};

use crate::tokens::Hasher;

/// The const holding the hash of `item`, which `#[derivation_part]` puts next to it
pub(crate) fn expand_part(args: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let hash = hash(item.clone());
    let own_name = match syn::parse2(item)? {
        Item::Fn(item) => Some(item.sig.ident),
        Item::Const(item) if item.ident != "_" => Some(item.ident),
        Item::Static(item) => Some(item.ident),
        Item::Impl(_) => None,
        item => return Err(Error::new_spanned(item, "a derivation part is a `fn`, named `const`, `static` or `impl` block")),
    };
    let name = match own_name {
        Some(name) if args.is_empty() => name,
        Some(_) => return Err(Error::new_spanned(args, "only an `impl` block is given a name")),
        None => syn::parse2(args)
            .map_err(|e| Error::new(e.span(), "an `impl` block needs a name, like `#[derivation_part(inbox_roles)]`"))?,
    };

    let part = part_const(&name);
    // Always `pub`, so a derivation in another module can name a private item
    Ok(quote! {
        #[doc(hidden)]
        #[allow(non_upper_case_globals, unreachable_pub)]
        pub const #part: u128 = #hash;
    })
}

pub(crate) fn expand(input: &DeriveInput, m: &TokenStream) -> Result<TokenStream> {
    let mut parts: Vec<Path> = Vec::new();
    let mut reads: Vec<Path> = Vec::new();
    for attr in input.attrs.iter().filter(|attr| attr.path().is_ident("derivation")) {
        for meta in attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)? {
            match meta {
                Meta::Path(path) => parts.push(path),
                Meta::List(list) if list.path.is_ident("reads") => {
                    reads.extend(list.parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)?);
                }
                other => return Err(Error::new_spanned(other, "expected a part's path or `reads(…)`")),
            }
        }
    }
    if parts.is_empty() {
        return Err(Error::new_spanned(&input.ident, "a derivation names its parts, like `#[derivation(normalize, words)]`"));
    }
    for part in &mut parts {
        if let Some(last) = part.segments.last_mut() {
            last.ident = part_const(&last.ident);
        }
    }

    let ident = &input.ident;
    let name = ident.to_string();
    Ok(quote! {
        #[automatically_derived]
        impl #m::Derivation for #ident {
            const NAME: &'static str = #name;
            const FINGERPRINT: u128 = #m::__private::fold_hashes(0, &[
                #(#parts,)*
                #(#m::__private::read_hash::<#reads>(),)*
            ]);
        }
    })
}

fn part_const(name: &Ident) -> Ident {
    format_ident!("__derivation_part_{}", name)
}

fn hash(item: TokenStream) -> u128 {
    let mut hasher = Hasher::new();
    hasher.tokens(normalize(item, &mut Vec::new()));
    hasher.finish()
}

/// Leaves out what doesn't change what code does: doc attributes, lifetimes' names, and what line breaks change,
/// which is the spacing of punctuation and trailing commas (so `(a,)` hashes like `(a)`). Lifetimes and loop labels are
/// numbered as they first appear, since which loop a `break` names does matter.
fn normalize(tokens: TokenStream, lifetimes: &mut Vec<Ident>) -> TokenStream {
    let mut out: Vec<TokenTree> = Vec::new();
    for token in tokens {
        match token {
            TokenTree::Group(group) => match ["#", "#!"].into_iter().find(|start| is_doc(&group) && ends_with(&out, start)) {
                Some(start) => out.truncate(out.len() - start.len()),
                // What a `macro_rules!` macro was given can come in a group without delimiters, depending on the compiler
                None if group.delimiter() == Delimiter::None => out.extend(normalize(group.stream(), lifetimes)),
                None => out.push(Group::new(group.delimiter(), normalize(group.stream(), lifetimes)).into()),
            },
            TokenTree::Ident(ident) if ends_with(&out, "'") && ident != "static" && ident != "_" => {
                let number = lifetimes.iter().position(|known| *known == ident).unwrap_or_else(|| {
                    lifetimes.push(ident);
                    lifetimes.len() - 1
                });
                out.push(format_ident!("_{}", number).into());
            }
            TokenTree::Punct(punct) => {
                if punct.as_char() == '>' {
                    out.pop_if(|last| is_punct(last, ','));
                }
                out.push(Punct::new(punct.as_char(), Spacing::Alone).into());
            }
            other => out.push(other),
        }
    }
    out.pop_if(|last| is_punct(last, ','));
    out.into_iter().collect()
}

/// The `[doc …]` of a doc attribute, which is also what a doc comment is by now
fn is_doc(group: &Group) -> bool {
    group.delimiter() == Delimiter::Bracket
        && matches!(group.stream().into_iter().next(), Some(TokenTree::Ident(ident)) if ident == "doc")
}

fn is_punct(token: &TokenTree, char: char) -> bool {
    matches!(token, TokenTree::Punct(punct) if punct.as_char() == char)
}

fn ends_with(tokens: &[TokenTree], puncts: &str) -> bool {
    tokens.len() >= puncts.len() && tokens[tokens.len() - puncts.len()..].iter().zip(puncts.chars()).all(|(t, c)| is_punct(t, c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn assert_same(a: &str, b: &str) {
        assert_eq!(hash(a.parse().unwrap()), hash(b.parse().unwrap()), "{a}\n{b}");
    }

    #[track_caller]
    fn assert_changed(a: &str, b: &str) {
        assert_ne!(hash(a.parse().unwrap()), hash(b.parse().unwrap()), "{a}\n{b}");
    }

    #[test]
    fn formatting_is_ignored() {
        assert_same("fn a() { b(c)?.d() }", "fn a() {\n    b(c)?\n        .d()\n}");
        assert_same("fn a() { b(c?, &d) }", "fn a() {\n    b(\n        c?,\n        &d,\n    )\n}");
        assert_same("fn a<'a, T>(b: Vec<T>) {}", "fn a<\n    'a,\n    T,\n>(\n    b: Vec<T>,\n) {\n}");
        assert_same("const A: &[u8] = &[1, 2];", "const A:&[u8]=&[\n    1,\n    2,\n];");
    }

    #[test]
    fn comments_are_ignored() {
        let plain = "impl A { fn b() { c!(d) } }";
        assert_same(plain, "impl A { // one\n /* two */ fn b() { c!(d) } }");
        assert_same(plain, "/// one\n impl A { //! two\n /** three */ fn b() { c!(/// four\n d) } }");
        assert_same(plain, "#[doc(hidden)] impl A { #![doc = \"one\"] fn b() { c!(d) } }");
    }

    #[test]
    fn lifetime_names_are_ignored() {
        assert_same("fn a<'a, 'b>(c: &'a str, d: &'b str) {}", "fn a<'x, 'a>(c: &'x str, d: &'a str) {}");
    }

    #[test]
    fn changed_tokens_count() {
        let base = "fn a(b: &str) -> u8 { b[1] + 1 }";
        for changed in [
            "fn a(b: &str) -> u8 { b[1] + 2 }",
            "fn a(b: &str) -> u8 { b[1] - 1 }",
            "fn a(b: &str) -> u8 { b(1) + 1 }",
            "fn a(b: &str) -> u8 { c[1] + 1 }",
            "fn a(b: &str) -> u8 { b[1] + 1; }",
            "#[inline] fn a(b: &str) -> u8 { b[1] + 1 }",
        ] {
            assert_changed(base, changed);
        }
        assert_changed("const A: &str = \"a b\";", "const A: &str = \"a  b\";");
        assert_changed("fn a() { b([doc]) }", "fn a() { b() }");
        assert_changed("fn a() { b(c, d) }", "fn a() { b(c d) }");
        assert_changed("fn a(b: &'static str) {}", "fn a(b: &'_ str) {}");
        assert_changed("{ 'a: loop { 'b: loop { break 'a } } }", "{ 'a: loop { 'b: loop { break 'b } } }");
    }

    #[track_caller]
    fn assert_error(result: Result<TokenStream>, phrase: &str) {
        let error = result.expect_err(phrase).to_string();
        assert!(error.contains(phrase), "{error:?} doesn't contain {phrase:?}");
    }

    #[test]
    fn part_misuse() {
        for (args, item, phrase) in [
            ("", "struct A;", "a derivation part is"),
            ("", "const _: () = ();", "a derivation part is"),
            ("b", "fn a() {}", "only an `impl` block is given a name"),
            ("", "impl A {}", "an `impl` block needs a name"),
            ("a, b", "impl A {}", "an `impl` block needs a name"),
        ] {
            assert_error(expand_part(args.parse().unwrap(), item.parse().unwrap()), phrase);
        }
    }

    #[test]
    fn derivation_misuse() {
        for (input, phrase) in [
            ("struct A;", "names its parts"),
            ("#[derivation(reads(B))] struct A;", "names its parts"),
            ("#[derivation] struct A;", "expected attribute arguments"),
            ("#[derivation(a, raeds(B))] struct A;", "expected a part's path"),
            ("#[derivation(a = 1)] struct A;", "expected a part's path"),
        ] {
            assert_error(expand(&syn::parse_str(input).unwrap(), &quote!(migrateable)), phrase);
        }
    }
}
