use std::borrow::Cow;

use fjall::Slice;
use migrateable::{
    ByteCodec, HashedTypeDef, KeyType, MigrateDataKind, MigrateFrom, MigrateResult, Migrateable, RkyvType, Type, Version,
};
use rkyv::rancor;

#[derive(HashedTypeDef, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct UserV2 {
    name: String,
}

#[derive(HashedTypeDef, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct UserV4 {
    name: String,
    admin: bool,
}

#[derive(Migrateable)]
enum User {
    V1(Type<Slice>),
    V2(RkyvType<UserV2>),
    V4(RkyvType<UserV4>),
}

impl MigrateFrom<Slice, User, 2> for UserV2 {
    fn migrate_from(prev: Slice) -> MigrateResult<Self> {
        Ok(Self {
            name: String::from_utf8(prev.to_vec())?,
        })
    }
}

impl MigrateFrom<UserV2, User, 4> for UserV4 {
    fn migrate_from(prev: UserV2) -> MigrateResult<Self> {
        Ok(Self {
            name: prev.name,
            admin: false,
        })
    }
}

#[test]
fn versions() {
    assert_eq!(User::NAME, "User");
    assert_eq!(
        User::VERSIONS,
        [
            Version {
                number: 1,
                kind: MigrateDataKind::Bytes,
                hash: Slice::TYPE_HASH,
            },
            Version {
                number: 2,
                kind: MigrateDataKind::Rkyv,
                hash: UserV2::TYPE_HASH,
            },
            Version {
                number: 4,
                kind: MigrateDataKind::Rkyv,
                hash: UserV4::TYPE_HASH,
            },
        ]
    );
    assert_eq!(User::CURRENT_VERSION, 4);
    assert_eq!(User::CURRENT_DATA_KIND, MigrateDataKind::Rkyv);
}

#[test]
fn byte_hashes() {
    assert_eq!(Slice::TYPE_HASH, <Vec<u8>>::TYPE_HASH, "a slice stores the same bytes");
    assert_eq!(bytes::Bytes::TYPE_HASH, <Vec<u8>>::TYPE_HASH, "and so does `Bytes`");
    assert_ne!(String::TYPE_HASH, <Vec<u8>>::TYPE_HASH);
}

#[test]
fn version() {
    assert_eq!(User::version(2), Some(&User::VERSIONS[1]));
    assert_eq!(User::version(3), None);
    assert_eq!(User::version(0), None);
}

#[test]
fn migrate_errors() {
    assert_eq!(User::migrate(3, b"").unwrap_err().to_string(), "`User` has no V3");
    assert_eq!(User::migrate(4, b"").unwrap_err().to_string(), "`User` V4 is already current");

    let migrated = User::migrate(1, b"ada").unwrap();
    assert_eq!(rkyv::from_bytes::<UserV4, rancor::Error>(&migrated).unwrap().name, "ada");
}

#[derive(Migrateable)]
enum Single {
    V1(Type<String>),
}

#[test]
fn single_version() {
    assert_eq!(Single::CURRENT_VERSION, 1);
    assert_eq!(Single::migrate(1, b"").unwrap_err().to_string(), "`Single` V1 is already current");
    assert_eq!(Single::migrate(2, b"").unwrap_err().to_string(), "`Single` has no V2");
}

#[derive(Debug, PartialEq, HashedTypeDef, storekey::Encode, storekey::BorrowDecode)]
struct PathKeyV1<'a> {
    path: Cow<'a, str>,
}

#[derive(Debug, PartialEq, HashedTypeDef, storekey::Encode, storekey::BorrowDecode)]
struct PathKeyV2<'a> {
    depth: u8,
    path: Cow<'a, str>,
}

/// Its versions' lifetimes are the enum's own
#[derive(Migrateable)]
enum PathKey<'a> {
    V1(KeyType<PathKeyV1<'a>>),
    V2(KeyType<PathKeyV2<'a>>),
}

impl<'a> MigrateFrom<PathKeyV1<'a>, PathKey<'static>, 2> for PathKeyV2<'a> {
    fn migrate_from(prev: PathKeyV1<'a>) -> MigrateResult<Self> {
        Ok(Self {
            depth: prev.path.matches('/').count() as u8,
            path: prev.path,
        })
    }
}

#[test]
fn enum_with_lifetime() {
    let current: CurrentPathKey<'_> = PathKeyV2 {
        depth: 0,
        path: Cow::Borrowed(""),
    };
    assert_eq!(current.depth, 0);
    assert_eq!(PathKey::VERSIONS[1].hash, PathKeyV2::TYPE_HASH);

    let v1 = storekey::encode_vec(&PathKeyV1 {
        path: Cow::Borrowed("a/b"),
    })
    .unwrap();
    let migrated = PathKey::migrate(1, &v1).unwrap();
    assert_eq!(storekey::decode_borrow::<PathKeyV2>(&migrated).unwrap().depth, 1);
}

#[derive(Migrateable)]
enum Raw<T: ByteCodec = Vec<u8>> {
    V1(Type<T>),
}

#[derive(Migrateable)]
enum Padded<const N: usize = 4> {
    V1(Type<Vec<u8>>),
    V2(Type<[u8; N]>),
}

impl<const N: usize> MigrateFrom<Vec<u8>, Padded<N>, 2> for [u8; N] {
    fn migrate_from(mut prev: Vec<u8>) -> MigrateResult<Self> {
        prev.resize(N, 0);
        Ok(prev.try_into().unwrap_or_else(|_| unreachable!()))
    }
}

#[test]
fn enum_with_type_parameters() {
    assert_eq!(<Raw>::VERSIONS[0].hash, <Vec<u8>>::TYPE_HASH);
    assert_eq!(Raw::<String>::VERSIONS[0].hash, String::TYPE_HASH);
    assert_eq!(<Raw<String> as Migrateable>::Current::from("x"), "x");

    assert_eq!(<Padded>::migrate(1, &[1, 2]).unwrap(), [1, 2, 0, 0]);
    assert_eq!(Padded::<2>::migrate(1, &[1, 2, 3]).unwrap(), [1, 2]);
    assert_eq!(Padded::<2>::VERSIONS[1].hash, <[u8; 2]>::TYPE_HASH);
}
