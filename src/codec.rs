//! How generated `migrate` functions decode and encode each kind, one `decode_` and `encode_` function per kind.
//! Keeping them here leaves the generated code a call each, with the trait bounds and `unsafe` in this crate rather
//! than every caller's.

use rkyv::api::high::{HighDeserializer, HighSerializer, HighValidator};
use rkyv::bytecheck::CheckBytes;
use rkyv::rancor;
use rkyv::ser::allocator::ArenaHandle;

use crate::{ByteCodec, MigrateError, MigrateResult};

pub fn decode_bytes<T: ByteCodec>(bytes: &[u8]) -> MigrateResult<T> {
    T::decode(bytes)
}

pub fn encode_bytes<T: ByteCodec>(value: T) -> MigrateResult<Vec<u8>> {
    Ok(value.encode())
}

pub fn decode_key<'a, T: storekey::BorrowDecode<'a>>(bytes: &'a [u8]) -> MigrateResult<T> {
    Ok(storekey::decode_borrow(bytes)?)
}

pub fn encode_key<T: storekey::Encode>(value: T) -> MigrateResult<Vec<u8>> {
    storekey::encode_vec(&value).map_err(MigrateError::from_boxed)
}

/// Checked in debug builds only. In release fjall has already checked every value's checksum on read.
pub fn decode_rkyv<T>(bytes: &[u8]) -> MigrateResult<T>
where
    T: rkyv::Archive,
    T::Archived: for<'a> CheckBytes<HighValidator<'a, rancor::Error>> + rkyv::Deserialize<T, HighDeserializer<rancor::Error>>,
{
    Ok(if cfg!(debug_assertions) {
        rkyv::from_bytes::<T, rancor::Error>(bytes)?
    } else {
        // SAFETY: the bytes were written as a `T`, and fjall checksums them
        unsafe { rkyv::from_bytes_unchecked::<T, rancor::Error>(bytes)? }
    })
}

pub fn encode_rkyv<T>(value: T) -> MigrateResult<Vec<u8>>
where
    T: for<'a> rkyv::Serialize<HighSerializer<Vec<u8>, ArenaHandle<'a>, rancor::Error>>,
{
    Ok(rkyv::api::high::to_bytes_in::<_, rancor::Error>(&value, Vec::new())?)
}

#[cfg(feature = "json")]
pub fn decode_json<'a, T: serde::Deserialize<'a>>(bytes: &'a [u8]) -> MigrateResult<T> {
    Ok(serde_json::from_slice(bytes)?)
}

#[cfg(feature = "json")]
pub fn encode_json<T: serde::Serialize>(value: T) -> MigrateResult<Vec<u8>> {
    Ok(serde_json::to_vec(&value)?)
}

#[cfg(feature = "msgpack")]
pub fn decode_msgpack<'a, T: zerompk::FromMessagePack<'a>>(bytes: &'a [u8]) -> MigrateResult<T> {
    zerompk::from_msgpack(bytes).map_err(|error| anyhow::anyhow!(error))
}

#[cfg(feature = "msgpack")]
pub fn encode_msgpack<T: zerompk::ToMessagePack>(value: T) -> MigrateResult<Vec<u8>> {
    zerompk::to_msgpack_vec(&value).map_err(|error| anyhow::anyhow!(error))
}
