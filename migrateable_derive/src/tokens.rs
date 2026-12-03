use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};

const FNV_OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
const FNV_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

/// 128-bit FNV-1a over what a derive sees. Every piece is tagged or length-prefixed, so two different inputs can't
/// run together into the same bytes.
pub(crate) struct Hasher(u128);

impl Hasher {
    pub fn new() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    pub fn finish(&self) -> u128 {
        self.0
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u128::from(byte);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    pub fn number(&mut self, number: usize) {
        self.bytes(&(number as u64).to_le_bytes());
    }

    pub fn str(&mut self, text: &str) {
        self.number(text.len());
        self.bytes(text.as_bytes());
    }

    /// Token by token, never through `to_string()`, so how proc_macro2 prints them can't move a hash. Spans and
    /// whitespace don't count.
    pub fn tokens(&mut self, tokens: TokenStream) {
        for token in tokens {
            match token {
                TokenTree::Ident(ident) => {
                    self.bytes(b"i");
                    self.str(&ident.to_string());
                }
                TokenTree::Literal(literal) => {
                    self.bytes(b"l");
                    self.str(&literal.to_string());
                }
                TokenTree::Punct(punct) => {
                    self.bytes(b"p");
                    self.str(punct.as_char().encode_utf8(&mut [0; 4]));
                    self.bytes(match punct.spacing() {
                        Spacing::Alone => b"a",
                        Spacing::Joint => b"j",
                    });
                }
                TokenTree::Group(group) => {
                    self.bytes(match group.delimiter() {
                        Delimiter::Parenthesis => b"(",
                        Delimiter::Brace => b"{",
                        Delimiter::Bracket => b"[",
                        Delimiter::None => b"_",
                    });
                    self.tokens(group.stream());
                    self.bytes(b"}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(tokens: &str) -> u128 {
        let mut hasher = Hasher::new();
        hasher.tokens(tokens.parse().unwrap());
        hasher.finish()
    }

    #[test]
    fn formatting_is_ignored() {
        assert_eq!(hash("with = Foo<u8>"), hash("with=Foo < u8 >"));
        assert_eq!(hash("a(b, c)"), hash("a (\n    b,\n    c\n)"));
    }

    #[test]
    fn tokens_are_told_apart() {
        assert_ne!(hash("ab"), hash("a b"));
        assert_ne!(hash("a(b)"), hash("a[b]"));
        assert_ne!(hash("(a) b"), hash("(a b)"));
        assert_ne!(hash("1"), hash("\"1\""));
        assert_ne!(hash("a::b"), hash("a: :b"));
    }
}
