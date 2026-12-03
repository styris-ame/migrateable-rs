use std::borrow::Cow;

use fjall::Slice;
use migrateable::{HashedTypeDef, KeyType, MigrateFrom, MigrateResult, Migrateable, RkyvType, Type, migrate_error};
use rkyv::rancor;

#[derive(HashedTypeDef, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct NoteV1 {
    text: String,
}

#[derive(HashedTypeDef, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct NoteV2 {
    text: String,
    edits: u32,
}

#[derive(Debug, PartialEq, HashedTypeDef, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct NoteV3 {
    text: String,
    summary: String,
}

#[derive(Migrateable)]
enum Note {
    V1(RkyvType<NoteV1>),
    V2(RkyvType<NoteV2>),
    V3(RkyvType<NoteV3>),
}

impl MigrateFrom<NoteV1, Note, 2> for NoteV2 {
    fn migrate_from(prev: NoteV1) -> MigrateResult<Self> {
        Ok(Self {
            text: prev.text.to_uppercase(),
            edits: 1,
        })
    }
}

impl MigrateFrom<NoteV2, Note, 3> for NoteV3 {
    fn migrate_from(prev: NoteV2) -> MigrateResult<Self> {
        Ok(Self {
            summary: format!("{} ({} edits)", prev.text, prev.edits),
            text: prev.text,
        })
    }
}

fn note_v3(bytes: &[u8]) -> NoteV3 {
    rkyv::from_bytes::<NoteV3, rancor::Error>(bytes).unwrap()
}

#[test]
fn each_step_runs_in_order() {
    let v1 = rkyv::to_bytes::<rancor::Error>(&NoteV1 {
        text: String::from("hi"),
    })
    .unwrap();
    assert_eq!(
        note_v3(&Note::migrate(1, &v1).unwrap()),
        NoteV3 {
            text: String::from("HI"),
            summary: String::from("HI (1 edits)"),
        }
    );

    let v2 = rkyv::to_bytes::<rancor::Error>(&NoteV2 {
        text: String::from("hi"),
        edits: 5,
    })
    .unwrap();
    assert_eq!(note_v3(&Note::migrate(2, &v2).unwrap()).summary, "hi (5 edits)");
}

#[derive(Migrateable)]
enum Upload {
    V1(Type<Vec<u8>>),
    V2(RkyvType<NoteV1>),
}

impl MigrateFrom<Vec<u8>, Upload, 2> for NoteV1 {
    fn migrate_from(prev: Vec<u8>) -> MigrateResult<Self> {
        Ok(Self {
            text: String::from_utf8(prev)?,
        })
    }
}

#[test]
fn kind_change() {
    let migrated = Upload::migrate(1, b"plain").unwrap();
    assert_eq!(rkyv::from_bytes::<NoteV1, rancor::Error>(&migrated).unwrap().text, "plain");
}

#[derive(Migrateable)]
enum Port {
    V1(Type<String>),
    V2(Type<[u8; 2]>),
}

impl MigrateFrom<String, Port, 2> for [u8; 2] {
    fn migrate_from(prev: String) -> MigrateResult<Self> {
        let port: u16 = prev.parse().map_err(|_| migrate_error!("`{prev}` isn't a port"))?;
        Ok(port.to_be_bytes())
    }
}

#[test]
fn failing_step_names_itself() {
    assert_eq!(Port::migrate(1, b"443").unwrap(), 443u16.to_be_bytes());

    let error = format!("{:#}", Port::migrate(1, b"https").unwrap_err());
    assert_eq!(error, "`Port` V1 → V2: `https` isn't a port");
}

#[derive(Migrateable)]
enum Stored {
    V1(Type<String>),
    V2(Type<Slice>),
}

impl MigrateFrom<String, Stored, 2> for Slice {
    fn migrate_from(prev: String) -> MigrateResult<Self> {
        Ok(Slice::from(prev.trim()))
    }
}

#[test]
fn foreign_types() {
    assert_eq!(Stored::migrate(1, b" padded ").unwrap(), b"padded");
}

#[derive(HashedTypeDef, storekey::Encode, storekey::BorrowDecode)]
struct TagKeyV1<'a> {
    name: Cow<'a, str>,
}

#[derive(Debug, PartialEq, HashedTypeDef, storekey::Encode, storekey::BorrowDecode)]
struct TagKeyV2<'a> {
    group: u8,
    name: Cow<'a, str>,
}

#[derive(Migrateable)]
enum TagKey {
    V1(KeyType<TagKeyV1<'static>>),
    V2(KeyType<TagKeyV2<'static>>),
}

impl<'a> MigrateFrom<TagKeyV1<'a>, TagKey, 2> for TagKeyV2<'a> {
    fn migrate_from(prev: TagKeyV1<'a>) -> MigrateResult<Self> {
        Ok(Self {
            group: 0,
            name: prev.name,
        })
    }
}

#[test]
fn borrowed_keys() {
    let v1 = storekey::encode_vec(&TagKeyV1 {
        name: Cow::Borrowed("red"),
    })
    .unwrap();
    let migrated = TagKey::migrate(1, &v1).unwrap();
    assert_eq!(
        storekey::decode_borrow::<TagKeyV2>(&migrated).unwrap(),
        TagKeyV2 {
            group: 0,
            name: Cow::Borrowed("red"),
        }
    );
}

#[derive(Migrateable)]
enum Gap {
    V1(Type<String>),
    V3(Type<String>),
}

impl MigrateFrom<String, Gap, 3> for String {
    fn migrate_from(prev: String) -> MigrateResult<Self> {
        Ok(prev + "!")
    }
}

#[test]
fn gaps() {
    assert_eq!(Gap::migrate(1, b"hey").unwrap(), b"hey!");
    assert_eq!(Gap::migrate(2, b"hey").unwrap_err().to_string(), "`Gap` has no V2");
}
