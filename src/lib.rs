extern crate self as migrateable;

use std::marker::PhantomData;

/// Stored as raw bytes, through [`ByteCodec`]
pub type Type<T> = PhantomData<T>;
/// A storekey-encoded key
pub type KeyType<T> = PhantomData<T>;
pub type RkyvType<T> = PhantomData<T>;
/// Needs the `json` feature. Serde attributes aren't part of the type hash, so changing one that alters the JSON
/// needs a new version by hand.
pub type JsonType<T> = PhantomData<T>;
/// Needs the `msgpack` feature
pub type MsgpackType<T> = PhantomData<T>;

pub type MigrateError = anyhow::Error;
pub type MigrateResult<T> = anyhow::Result<T>;
pub use anyhow::anyhow as migrate_error;

pub use derivation::Derivation;
pub use migrateable_derive::{Derivation, HashedTypeDef, Locked, Migrateable, derivation_part};
pub use type_hash::HashedTypeDef;

mod codec;
mod derivation;
mod type_hash;

/// What generated code uses, so callers don't need these as dependencies of their own
#[doc(hidden)]
pub mod __private {
    pub use anyhow;
    pub use const_panic;

    pub use crate::codec::*;
    pub use crate::derivation::read_hash;
    pub use crate::type_hash::{Recursive, fold_hashes};
}

/// How a [`Type`] version is stored as bytes
pub trait ByteCodec: HashedTypeDef + Sized {
    fn encode(self) -> Vec<u8>;
    fn decode(bytes: &[u8]) -> MigrateResult<Self>;
}

impl ByteCodec for Vec<u8> {
    fn encode(self) -> Vec<u8> {
        self
    }
    fn decode(bytes: &[u8]) -> MigrateResult<Self> {
        Ok(bytes.to_vec())
    }
}

impl<const N: usize> ByteCodec for [u8; N] {
    fn encode(self) -> Vec<u8> {
        self.to_vec()
    }
    fn decode(bytes: &[u8]) -> MigrateResult<Self> {
        bytes.try_into().map_err(|_| migrate_error!("expected {N} bytes, found {}", bytes.len()))
    }
}

impl ByteCodec for String {
    fn encode(self) -> Vec<u8> {
        self.into_bytes()
    }
    fn decode(bytes: &[u8]) -> MigrateResult<Self> {
        Ok(String::from_utf8(bytes.to_vec())?)
    }
}

#[cfg(feature = "fjall")]
impl ByteCodec for fjall::Slice {
    fn encode(self) -> Vec<u8> {
        self.to_vec()
    }
    fn decode(bytes: &[u8]) -> MigrateResult<Self> {
        Ok(fjall::Slice::new(bytes))
    }
}

/// The discriminants are stored in fjall-expanded's schema map, so they never change
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::FromRepr)]
pub enum MigrateDataKind {
    Bytes = 0,
    Key = 1,
    Rkyv = 2,
    Json = 3,
    Msgpack = 4,
}

/// One version of a [`Migrateable`] enum
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    /// The `n` of `V<n>`, which is stored
    pub number: u8,
    pub kind: MigrateDataKind,
    /// The version's type hash
    pub hash: u128,
}

/// Derived on an enum of versions, like `enum Foo { V1(RkyvType<FooV1>), V2(RkyvType<FooV2>) }`. Each version
/// after the first migrates from the one before it, through [`MigrateFrom`].
pub trait Migrateable {
    type Current;
    type CurrentLifetimed<'c>;
    /// The enum's name, for errors
    const NAME: &'static str;
    /// Every version, ascending. The last is the current one.
    const VERSIONS: &'static [Version];
    const CURRENT_VERSION: u8 = Self::VERSIONS[Self::VERSIONS.len() - 1].number;
    const CURRENT_DATA_KIND: MigrateDataKind = Self::VERSIONS[Self::VERSIONS.len() - 1].kind;

    fn version(number: u8) -> Option<&'static Version> {
        Self::VERSIONS.iter().find(|version| version.number == number)
    }

    /// Bytes stored at version `from` to bytes at the current version, through each version between. Errs for an
    /// unknown or current `from`.
    fn migrate(from: u8, bytes: &[u8]) -> MigrateResult<Vec<u8>>;
}

/// The step from one version of a [`Migrateable`] enum to the next: `Self` is `Enum`'s V`VERSION`, and `Prev` the
/// version before it. `Enum` keeps the impl local even when both types are foreign, and `VERSION` tells apart
/// consecutive versions that share a type.
#[diagnostic::on_unimplemented(
    message = "`{Enum}` needs a migration from `{Prev}` to `{Self}` (V{VERSION})",
    label = "no `MigrateFrom<{Prev}, {Enum}, {VERSION}>` for `{Self}`"
)]
pub trait MigrateFrom<Prev, Enum, const VERSION: u8>: Sized {
    fn migrate_from(prev: Prev) -> MigrateResult<Self>;
}
