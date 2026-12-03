//! The derive's output in a crate with strict lints: this only has to compile, and stay quiet under clippy
#![deny(warnings, unsafe_code, unused_qualifications, unreachable_pub, missing_docs, clippy::all, clippy::pedantic)]

use std::borrow::Cow;

use migrateable::{
    Derivation, HashedTypeDef, KeyType, Locked, MigrateFrom, MigrateResult, Migrateable, RkyvType, Type, derivation_part,
};

/// A first version
#[derive(HashedTypeDef, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NoteV2 {
    text: String,
}

/// Versions of a note
#[derive(Migrateable)]
pub enum Note {
    /// Plain text
    V1(Type<String>),
    /// Archived
    V2(RkyvType<NoteV2>),
}

impl MigrateFrom<String, Note, 2> for NoteV2 {
    fn migrate_from(prev: String) -> MigrateResult<Self> {
        Ok(Self {
            text: prev,
        })
    }
}

/// A key borrowing its name
#[derive(HashedTypeDef, storekey::Encode, storekey::BorrowDecode)]
pub struct NameKeyV1<'a> {
    name: Cow<'a, str>,
}

/// Versions of a key
#[derive(Migrateable)]
pub enum NameKey {
    /// The only one
    V1(KeyType<NameKeyV1<'static>>),
}

/// A const param, which the hash folds in
#[derive(HashedTypeDef)]
pub struct Padded<const N: u8> {
    /// What's padded
    pub bytes: [u8; 4],
}

/// Locked, which hashes it too
#[derive(Locked)]
pub struct Unlocked<'a> {
    /// A borrowed name
    pub name: Cow<'a, str>,
}

/// Hashed by a derivation
#[derivation_part]
#[must_use]
pub fn shout(text: &str) -> String {
    text.to_uppercase()
}

#[derivation_part(note_text)]
impl NoteV2 {
    fn shouted(&self) -> String {
        shout(&self.text)
    }
}

#[derive(Derivation)]
#[derivation(shout, note_text, reads(Note))]
struct NoteRowsV1;

#[test]
fn compiles() {
    let note = NoteV2 {
        text: "a".to_owned(),
    };
    assert_eq!(note.shouted(), "A");
    assert_eq!(NoteRowsV1::NAME, "NoteRowsV1");
    assert_eq!(Note::CURRENT_VERSION, 2);
    assert_eq!(NameKey::CURRENT_VERSION, 1);
    assert_ne!(Padded::<1>::TYPE_HASH, Unlocked::TYPE_HASH);
}
