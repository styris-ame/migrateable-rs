use std::borrow::{Cow, ToOwned};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet, LinkedList, VecDeque};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;

const FNV_OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
const FNV_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

/// A hash of what a type stores, which changes when its stored form does. Derive it, or [`Locked`](crate::Locked),
/// which implies it.
pub trait HashedTypeDef {
    const TYPE_HASH: u128;
}

const fn fnv(mut hash: u128, bytes: &[u8]) -> u128 {
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u128;
        hash = hash.wrapping_mul(FNV_PRIME);
        index += 1;
    }
    hash
}

/// `start` with each part's hash folded in, by 128-bit FNV-1a. The derive's `start` is what it saw of the type,
/// and the std impls' is their name.
pub const fn fold_hashes(start: u128, parts: &[u128]) -> u128 {
    let mut hash = start;
    let mut index = 0;
    while index < parts.len() {
        hash = fnv(hash, &parts[index].to_le_bytes());
        index += 1;
    }
    hash
}

/// What a std type's hash starts from
const fn named(name: &str) -> u128 {
    fnv(FNV_OFFSET_BASIS, name.as_bytes())
}

/// Types with nothing inside, told apart by name
macro_rules! leaves {
    ($($ty:ty),*) => {
        $(impl HashedTypeDef for $ty {
            const TYPE_HASH: u128 = named(stringify!($ty));
        })*
    };
}

leaves!(bool, char, u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64, (), str, String);

/// Containers, whose hash folds in each of their type arguments'
macro_rules! containers {
    ($($name:ident<$($param:ident $(: ?$unsized:ident)?),*>;)*) => {
        $(impl<$($param: HashedTypeDef $(+ ?$unsized)?),*> HashedTypeDef for $name<$($param),*> {
            const TYPE_HASH: u128 = fold_hashes(named(stringify!($name)), &[$($param::TYPE_HASH),*]);
        })*
    };
}

containers! {
    Vec<T>;
    VecDeque<T>;
    LinkedList<T>;
    BinaryHeap<T>;
    BTreeSet<T>;
    BTreeMap<K, V>;
    Option<T>;
    Result<T, E>;
    Box<T: ?Sized>;
    Rc<T: ?Sized>;
    Arc<T: ?Sized>;
    PhantomData<T: ?Sized>;
}

/// The hasher doesn't change what's stored
impl<T: HashedTypeDef, S> HashedTypeDef for HashSet<T, S> {
    const TYPE_HASH: u128 = fold_hashes(named("HashSet"), &[T::TYPE_HASH]);
}

impl<K: HashedTypeDef, V: HashedTypeDef, S> HashedTypeDef for HashMap<K, V, S> {
    const TYPE_HASH: u128 = fold_hashes(named("HashMap"), &[K::TYPE_HASH, V::TYPE_HASH]);
}

impl<B: HashedTypeDef + ToOwned + ?Sized> HashedTypeDef for Cow<'_, B> {
    const TYPE_HASH: u128 = fold_hashes(named("Cow"), &[B::TYPE_HASH]);
}

impl<T: HashedTypeDef + ?Sized> HashedTypeDef for &T {
    const TYPE_HASH: u128 = fold_hashes(named("&"), &[T::TYPE_HASH]);
}

impl<T: HashedTypeDef + ?Sized> HashedTypeDef for &mut T {
    const TYPE_HASH: u128 = fold_hashes(named("&mut"), &[T::TYPE_HASH]);
}

impl<T: HashedTypeDef> HashedTypeDef for [T] {
    const TYPE_HASH: u128 = fold_hashes(named("[]"), &[T::TYPE_HASH]);
}

impl<T: HashedTypeDef, const N: usize> HashedTypeDef for [T; N] {
    const TYPE_HASH: u128 = fold_hashes(named("[; ]"), &[T::TYPE_HASH, N as u128]);
}

macro_rules! tuples {
    ($(($($param:ident),+))*) => {
        $(impl<$($param: HashedTypeDef),+> HashedTypeDef for ($($param,)+) {
            const TYPE_HASH: u128 = fold_hashes(named("(,)"), &[$($param::TYPE_HASH),+]);
        })*
    };
}

tuples! {
    (A)
    (A, B)
    (A, B, C)
    (A, B, C, D)
    (A, B, C, D, E)
    (A, B, C, D, E, F)
    (A, B, C, D, E, F, G)
    (A, B, C, D, E, F, G, H)
    (A, B, C, D, E, F, G, H, I)
    (A, B, C, D, E, F, G, H, I, J)
    (A, B, C, D, E, F, G, H, I, J, K)
    (A, B, C, D, E, F, G, H, I, J, K, L)
}

/// Stores the same bytes as `Vec<u8>`
#[cfg(feature = "fjall")]
impl HashedTypeDef for fjall::Slice {
    const TYPE_HASH: u128 = <Vec<u8> as HashedTypeDef>::TYPE_HASH;
}

/// Stores the same bytes as `Vec<u8>`, rkyv included
#[cfg(feature = "bytes")]
impl HashedTypeDef for bytes::Bytes {
    const TYPE_HASH: u128 = <Vec<u8> as HashedTypeDef>::TYPE_HASH;
}

/// What a derived type's field naming the type itself hashes as, which would otherwise never finish evaluating
#[doc(hidden)]
pub enum Recursive {}

impl HashedTypeDef for Recursive {
    const TYPE_HASH: u128 = named("Self");
}
