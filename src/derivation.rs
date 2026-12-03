use crate::Migrateable;
use crate::type_hash::fold_hashes;

/// Code that works out stored data, derived on a marker struct naming its parts. A changed fingerprint means the
/// stored data may need working out again.
///
/// ```
/// use migrateable::{Derivation, derivation_part};
///
/// #[derivation_part]
/// fn normalize(text: &str) -> String {
///     text.trim().to_lowercase()
/// }
///
/// struct Words<'a>(&'a str);
///
/// #[derivation_part(split_words)]
/// impl Words<'_> {
///     fn split(&self) -> Vec<String> {
///         self.0.split(' ').map(normalize).collect()
///     }
/// }
///
/// #[derive(Derivation)]
/// #[derivation(normalize, split_words)]
/// struct WordRowsV1;
///
/// assert_eq!(Words("A b").split(), ["a", "b"]);
/// assert_eq!(WordRowsV1::NAME, "WordRowsV1");
/// ```
pub trait Derivation {
    /// The struct's name
    const NAME: &'static str;
    /// Its parts' hashes, and what it reads, in order
    const FINGERPRINT: u128;
}

/// What `reads(…)` folds in. The number counts too, since a version that only changes values can hash like the last.
pub const fn read_hash<M: Migrateable>() -> u128 {
    let current = &M::VERSIONS[M::VERSIONS.len() - 1];
    fold_hashes(current.hash, &[current.number as u128])
}
