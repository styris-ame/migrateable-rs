//! Each kind round-trips through `migrate`: V1 and V2 share a type, and the step between them leaves it as it is,
//! so what comes out is what went in, decoded at V1 and encoded at V2.

use std::borrow::Cow;

use fjall::Slice;
use migrateable::{HashedTypeDef, JsonType, KeyType, MigrateFrom, MigrateResult, Migrateable, MsgpackType, RkyvType, Type};

macro_rules! unchanged {
    ($enum:ident, $kind:ident<$ty:ty>) => {
        #[derive(Migrateable)]
        enum $enum {
            V1($kind<$ty>),
            V2($kind<$ty>),
        }

        impl MigrateFrom<$ty, $enum, 2> for $ty {
            fn migrate_from(prev: $ty) -> MigrateResult<Self> {
                Ok(prev)
            }
        }
    };
}

unchanged!(Bytes, Type<Vec<u8>>);
unchanged!(Array, Type<[u8; 4]>);
unchanged!(Text, Type<String>);
unchanged!(Sliced, Type<Slice>);
unchanged!(Archived, RkyvType<File>);
unchanged!(Json, JsonType<File>);
unchanged!(Msgpack, MsgpackType<File>);

#[derive(
    Debug,
    PartialEq,
    HashedTypeDef,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
    serde::Serialize,
    serde::Deserialize,
    zerompk::ToMessagePack,
    zerompk::FromMessagePack,
)]
struct File {
    name: String,
    data: Vec<u8>,
}

fn file() -> File {
    File {
        name: String::from("notes.txt"),
        data: vec![0, 1, 2, 255],
    }
}

#[derive(Debug, PartialEq, HashedTypeDef, storekey::Encode, storekey::BorrowDecode)]
struct NameKey<'a> {
    id: u32,
    name: Cow<'a, str>,
}

#[derive(Migrateable)]
enum Name {
    V1(KeyType<NameKey<'static>>),
    V2(KeyType<NameKey<'static>>),
}

impl<'a> MigrateFrom<NameKey<'a>, Name, 2> for NameKey<'a> {
    fn migrate_from(prev: NameKey<'a>) -> MigrateResult<Self> {
        assert!(matches!(prev.name, Cow::Borrowed(_)), "the key borrows from the bytes being migrated");
        Ok(prev)
    }
}

#[test]
fn bytes() {
    assert_eq!(Bytes::migrate(1, &[1, 2, 3]).unwrap(), [1, 2, 3]);
}

#[test]
fn array() {
    assert_eq!(Array::migrate(1, &[1, 2, 3, 4]).unwrap(), [1, 2, 3, 4]);

    assert_eq!(
        format!("{:#}", Array::migrate(1, &[1, 2, 3]).unwrap_err()),
        "decoding `Array` V1 (`[u8; 4]`, bytes): expected 4 bytes, found 3"
    );
}

#[test]
fn string() {
    assert_eq!(Text::migrate(1, "héllo".as_bytes()).unwrap(), "héllo".as_bytes());

    let error = format!("{:#}", Text::migrate(1, &[b'a', 0xff]).unwrap_err());
    assert!(error.starts_with("decoding `Text` V1 (`String`, bytes): invalid utf-8"), "{error}");
}

#[test]
fn slice() {
    assert_eq!(Sliced::migrate(1, &[7, 8]).unwrap(), [7, 8]);
}

#[test]
fn key() {
    let key = NameKey {
        id: 7,
        name: Cow::Borrowed("ada"),
    };
    let migrated = Name::migrate(1, &storekey::encode_vec(&key).unwrap()).unwrap();
    assert_eq!(storekey::decode_borrow::<NameKey>(&migrated).unwrap(), key);
}

#[test]
fn rkyv() {
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&file()).unwrap();
    let migrated = Archived::migrate(1, &bytes).unwrap();
    assert_eq!(rkyv::from_bytes::<File, rkyv::rancor::Error>(&migrated).unwrap(), file());
}

#[test]
fn json() {
    let migrated = Json::migrate(1, &serde_json::to_vec(&file()).unwrap()).unwrap();
    assert_eq!(serde_json::from_slice::<File>(&migrated).unwrap(), file());
}

#[test]
fn msgpack() {
    let migrated = Msgpack::migrate(1, &zerompk::to_msgpack_vec(&file()).unwrap()).unwrap();
    assert_eq!(zerompk::from_msgpack::<File>(&migrated).unwrap(), file());
}
