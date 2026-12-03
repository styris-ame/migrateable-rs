//! Pairs of definitions that differ in one way, under different names since a type's name isn't hashed
// The types are only ever hashed
#![allow(dead_code)]

use std::borrow::Cow;
use std::fmt::Debug;
use std::marker::PhantomData;

use migrateable::{HashedTypeDef, Locked};

fn hash<T: HashedTypeDef + ?Sized>() -> u128 {
    T::TYPE_HASH
}

mod same {
    use super::*;

    #[derive(HashedTypeDef)]
    pub struct Before {
        pub id: u32,
        pub name: String,
    }

    #[derive(HashedTypeDef)]
    pub struct Renamed {
        pub id: u32,
        pub name: String,
    }

    #[derive(HashedTypeDef)]
    pub struct Lifetime<'a> {
        pub name: Cow<'a, str>,
        pub tag: &'a str,
    }

    #[derive(HashedTypeDef)]
    pub struct LifetimeRenamed<'b> {
        pub name: Cow<'b, str>,
        pub tag: &'b str,
    }

    #[derive(HashedTypeDef)]
    pub struct Param<T> {
        pub value: T,
    }

    #[derive(HashedTypeDef)]
    pub struct ParamRenamed<U> {
        pub value: U,
    }

    #[derive(HashedTypeDef)]
    pub struct Bound<T: Clone> {
        pub value: PhantomData<T>,
    }

    #[derive(HashedTypeDef)]
    pub struct BoundChanged<T>
    where
        T: Debug + Copy,
    {
        pub value: PhantomData<T>,
    }

    #[derive(HashedTypeDef)]
    pub struct Undocumented {
        pub id: u32,
    }

    /// A doc comment
    #[derive(HashedTypeDef)]
    pub struct Documented {
        /// And another
        pub id: u32,
    }

    #[derive(HashedTypeDef, serde::Serialize)]
    pub struct Serde {
        pub id: u32,
    }

    #[derive(HashedTypeDef, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SerdeRenamed {
        #[serde(rename = "key")]
        pub id: u32,
    }

    #[derive(HashedTypeDef)]
    pub struct Hidden {
        id: u32,
    }
}

#[test]
fn unchanged_by_what_isnt_stored() {
    use same::*;
    assert_eq!(hash::<Before>(), hash::<Renamed>(), "the type's name");
    assert_eq!(hash::<Lifetime<'static>>(), hash::<LifetimeRenamed<'static>>(), "a lifetime's name");
    assert_eq!(hash::<Param<u8>>(), hash::<ParamRenamed<u8>>(), "a type param's name");
    assert_eq!(hash::<Bound<u8>>(), hash::<BoundChanged<u8>>(), "a bound or where clause");
    assert_eq!(hash::<Undocumented>(), hash::<Documented>(), "a doc comment");
    assert_eq!(hash::<Serde>(), hash::<SerdeRenamed>(), "a serde attribute");
    assert_eq!(hash::<Undocumented>(), hash::<Hidden>(), "visibility");
}

mod changed {
    use super::*;

    #[derive(HashedTypeDef)]
    pub struct Base {
        pub id: u32,
        pub name: String,
    }

    #[derive(HashedTypeDef)]
    pub struct FieldRenamed {
        pub key: u32,
        pub name: String,
    }

    #[derive(HashedTypeDef)]
    pub struct FieldsReordered {
        pub name: String,
        pub id: u32,
    }

    #[derive(HashedTypeDef)]
    pub struct FieldAdded {
        pub id: u32,
        pub name: String,
        pub age: u8,
    }

    #[derive(HashedTypeDef)]
    pub struct FieldRetyped {
        pub id: u64,
        pub name: String,
    }

    #[derive(HashedTypeDef)]
    pub struct Tuple(pub u32, pub String);

    #[derive(HashedTypeDef)]
    pub struct Unit;

    #[derive(HashedTypeDef)]
    pub struct Empty {}

    #[derive(HashedTypeDef)]
    pub enum Shape {
        Circle(u32),
        Square {
            side: u32,
        },
        Point,
    }

    #[derive(HashedTypeDef)]
    pub enum VariantRenamed {
        Round(u32),
        Square {
            side: u32,
        },
        Point,
    }

    #[derive(HashedTypeDef)]
    pub enum VariantsReordered {
        Square {
            side: u32,
        },
        Circle(u32),
        Point,
    }

    #[derive(HashedTypeDef)]
    pub enum VariantReshaped {
        Circle {
            radius: u32,
        },
        Square {
            side: u32,
        },
        Point,
    }

    #[derive(HashedTypeDef)]
    pub struct Inner {
        pub id: u32,
    }

    #[derive(HashedTypeDef)]
    pub struct InnerChanged {
        pub id: u64,
    }

    #[derive(HashedTypeDef)]
    pub struct Outer {
        pub inner: Inner,
    }

    #[derive(HashedTypeDef)]
    pub struct OuterOfChanged {
        pub inner: InnerChanged,
    }

    #[derive(HashedTypeDef)]
    pub struct Padded<const N: usize> {
        pub bytes: [u8; 4],
    }
}

#[test]
fn changed_by_what_is_stored() {
    use changed::*;
    let base = hash::<Base>();
    for (other, what) in [
        (hash::<FieldRenamed>(), "a field renamed"),
        (hash::<FieldsReordered>(), "fields reordered"),
        (hash::<FieldAdded>(), "a field added"),
        (hash::<FieldRetyped>(), "a field retyped"),
        (hash::<Tuple>(), "named fields made a tuple"),
    ] {
        assert_ne!(base, other, "{what}");
    }
    assert_ne!(hash::<Unit>(), hash::<Empty>(), "a unit struct and one with no fields");

    let shape = hash::<Shape>();
    for (other, what) in [
        (hash::<VariantRenamed>(), "a variant renamed"),
        (hash::<VariantsReordered>(), "variants reordered"),
        (hash::<VariantReshaped>(), "a variant's fields named"),
    ] {
        assert_ne!(shape, other, "{what}");
    }

    assert_ne!(hash::<Outer>(), hash::<OuterOfChanged>(), "a nested type changed");
    assert_ne!(hash::<Padded<4>>(), hash::<Padded<5>>(), "a const param's value");
}

mod layout {
    use super::*;

    #[derive(HashedTypeDef)]
    pub enum Plain {
        A,
        B,
    }

    #[derive(HashedTypeDef)]
    #[repr(u8)]
    pub enum Byte {
        A,
        B,
    }

    #[derive(HashedTypeDef)]
    #[repr(u16)]
    pub enum Wide {
        A,
        B,
    }

    #[derive(HashedTypeDef)]
    #[repr(u8)]
    pub enum Numbered {
        A = 1,
        B,
    }

    #[derive(HashedTypeDef, rkyv::Archive)]
    pub struct Archived {
        pub id: u32,
    }

    #[derive(HashedTypeDef, rkyv::Archive)]
    #[rkyv(derive(Debug))]
    pub struct ArchivedDebug {
        pub id: u32,
    }

    #[derive(HashedTypeDef, rkyv::Archive)]
    pub struct ArchivedSkipping {
        #[rkyv(with = rkyv::with::Skip)]
        pub id: u32,
    }

    #[derive(HashedTypeDef, storekey::Encode)]
    pub struct Key {
        pub id: u32,
    }

    #[derive(HashedTypeDef, storekey::Encode)]
    #[storekey(format = "()")]
    pub struct KeyFormatted {
        pub id: u32,
    }
}

#[test]
fn changed_by_layout_attributes() {
    use layout::*;
    assert_ne!(hash::<Plain>(), hash::<Byte>(), "a repr added");
    assert_ne!(hash::<Byte>(), hash::<Wide>(), "a repr changed");
    assert_ne!(hash::<Byte>(), hash::<Numbered>(), "a discriminant");
    assert_ne!(hash::<Archived>(), hash::<ArchivedDebug>(), "an rkyv attribute on the type");
    assert_ne!(hash::<Archived>(), hash::<ArchivedSkipping>(), "an rkyv attribute on a field");
    assert_ne!(hash::<Key>(), hash::<KeyFormatted>(), "a storekey attribute");
}

mod locked {
    use super::*;

    #[derive(HashedTypeDef)]
    pub struct Derived<'a> {
        pub name: Cow<'a, str>,
        pub values: Vec<u64>,
    }

    #[derive(Locked)]
    pub struct Unlocked<'a> {
        pub name: Cow<'a, str>,
        pub values: Vec<u64>,
    }
}

#[test]
fn locked_hashes_like_the_derive() {
    assert_eq!(hash::<locked::Derived<'static>>(), hash::<locked::Unlocked<'static>>());
}

mod more_layout {
    use super::*;

    #[derive(HashedTypeDef, zerompk::ToMessagePack)]
    pub struct Packed {
        pub id: u32,
    }

    #[derive(HashedTypeDef, zerompk::ToMessagePack)]
    #[msgpack(map)]
    pub struct PackedAsMap {
        pub id: u32,
    }

    #[derive(HashedTypeDef)]
    pub struct NoLifetime {
        pub tag: PhantomData<&'static u8>,
    }

    #[derive(HashedTypeDef)]
    pub struct OneLifetime<'a> {
        pub tag: PhantomData<&'a u8>,
    }

    #[derive(HashedTypeDef)]
    pub struct NoParam {
        pub tag: PhantomData<u8>,
    }

    #[derive(HashedTypeDef)]
    pub struct OneParam<T> {
        pub tag: PhantomData<T>,
    }
}

#[test]
fn changed_by_more_of_what_decision_8_hashes() {
    use more_layout::*;
    assert_ne!(hash::<Packed>(), hash::<PackedAsMap>(), "a msgpack attribute");
    assert_ne!(hash::<NoLifetime>(), hash::<OneLifetime<'static>>(), "the count of lifetimes");
    assert_ne!(hash::<NoParam>(), hash::<OneParam<u8>>(), "the count of type params");
}

/// Each std type's hash follows its type arguments, and tells it apart from the others
#[test]
fn std_types() {
    use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
    use std::hash::BuildHasherDefault;
    use std::rc::Rc;
    use std::sync::Arc;

    for (a, b, what) in [
        (hash::<u8>(), hash::<i8>(), "u8 and i8"),
        (hash::<u32>(), hash::<u64>(), "u32 and u64"),
        (hash::<str>(), hash::<String>(), "str and String"),
        (hash::<Vec<u32>>(), hash::<Vec<u64>>(), "Vec"),
        (hash::<VecDeque<u32>>(), hash::<VecDeque<u64>>(), "VecDeque"),
        (hash::<Option<u32>>(), hash::<Option<u64>>(), "Option"),
        (hash::<Result<u32, u8>>(), hash::<Result<u64, u8>>(), "Result's Ok"),
        (hash::<Result<u8, u32>>(), hash::<Result<u8, u64>>(), "Result's Err"),
        (hash::<Box<u32>>(), hash::<Box<u64>>(), "Box"),
        (hash::<Rc<str>>(), hash::<Rc<[u8]>>(), "Rc"),
        (hash::<Arc<u32>>(), hash::<Arc<u64>>(), "Arc"),
        (hash::<Cow<'static, str>>(), hash::<Cow<'static, [u8]>>(), "Cow"),
        (hash::<PhantomData<u32>>(), hash::<PhantomData<u64>>(), "PhantomData"),
        (hash::<HashMap<u8, u32>>(), hash::<HashMap<u8, u64>>(), "HashMap's values"),
        (hash::<HashMap<u32, u8>>(), hash::<HashMap<u64, u8>>(), "HashMap's keys"),
        (hash::<BTreeMap<u8, u32>>(), hash::<BTreeMap<u8, u64>>(), "BTreeMap"),
        (hash::<HashSet<u32>>(), hash::<HashSet<u64>>(), "HashSet"),
        (hash::<BTreeSet<u32>>(), hash::<BTreeSet<u64>>(), "BTreeSet"),
        (hash::<[u32; 4]>(), hash::<[u64; 4]>(), "an array's elements"),
        (hash::<[u8; 4]>(), hash::<[u8; 5]>(), "an array's length"),
        (hash::<[u32]>(), hash::<[u64]>(), "a slice"),
        (hash::<&u32>(), hash::<&u64>(), "a reference"),
        (hash::<(u8, u16)>(), hash::<(u16, u8)>(), "a tuple's order"),
        (hash::<(u8,)>(), hash::<(u8, u8)>(), "a tuple's length"),
        (hash::<Vec<u8>>(), hash::<VecDeque<u8>>(), "Vec and VecDeque"),
        (hash::<Vec<u8>>(), hash::<Option<u8>>(), "Vec and Option"),
        (hash::<Vec<u8>>(), hash::<[u8]>(), "Vec and a slice"),
        (hash::<BTreeMap<u8, u8>>(), hash::<HashMap<u8, u8>>(), "BTreeMap and HashMap"),
    ] {
        assert_ne!(a, b, "{what}");
    }
    assert_eq!(
        hash::<HashMap<u8, u8>>(),
        hash::<HashMap<u8, u8, BuildHasherDefault<std::hash::DefaultHasher>>>(),
        "a map's hasher isn't stored"
    );
    assert_eq!(hash::<&'static str>(), hash::<&str>(), "a lifetime isn't stored");
}

mod nested {
    use super::*;

    #[derive(HashedTypeDef)]
    pub struct Inner {
        pub id: u32,
    }

    #[derive(HashedTypeDef)]
    pub struct InnerChanged {
        pub id: u64,
    }

    #[derive(HashedTypeDef)]
    pub struct Outer<T> {
        pub list: Vec<T>,
        pub maybe: Option<Box<T>>,
    }

    #[derive(HashedTypeDef)]
    pub enum Tree {
        Leaf(u32),
        Node(Vec<Tree>),
        Boxed(Box<Self>),
    }

    #[derive(HashedTypeDef)]
    pub enum TreeChanged {
        Leaf(u64),
        Node(Vec<TreeChanged>),
        Boxed(Box<Self>),
    }

    #[derive(HashedTypeDef)]
    pub struct Generic<T> {
        pub value: T,
        pub children: Vec<Generic<T>>,
    }
}

#[test]
fn nested_types() {
    use nested::*;
    assert_ne!(hash::<Outer<Inner>>(), hash::<Outer<InnerChanged>>(), "a type inside std containers");
    assert_ne!(hash::<Tree>(), hash::<TreeChanged>(), "a type naming itself");
    assert_ne!(hash::<Generic<u32>>(), hash::<Generic<u64>>(), "a generic type naming itself");
}
