//! Fingerprints as rustc's own tokens give them. What counts as a change is covered case by case in
//! `migrateable_derive`'s unit tests.
// The parts are only ever hashed, and a clippy fix in one would move the pinned hash
#![allow(dead_code, clippy::all)]

use migrateable::{Derivation, MigrateFrom, MigrateResult, Migrateable, Type, derivation_part};

macro_rules! fingerprint {
    ($($part:tt)*) => {{
        #[derive(Derivation)]
        #[derivation($($part)*)]
        struct Rows;
        Rows::FINGERPRINT
    }};
}

mod base {
    use super::*;

    #[derivation_part]
    fn words<'a>(text: &'a str, stop: &str) -> Option<Vec<&'a str>> {
        let first = text.lines().next()?.trim();
        Some(first.split(' ').filter(|word| *word != stop).collect())
    }

    #[derivation_part]
    const LIMIT: usize = 3;

    #[derivation_part]
    static STOP: &[&str] = &["a", "the"];

    pub struct Row<T>(T);

    /// Some of everything tokens can be
    #[derivation_part(row_keys)]
    impl<T: AsRef<str> + 'static> Row<&T>
    where
        T: Clone,
    {
        #[allow(clippy::all)]
        fn keys<const N: usize>(&self) -> Result<Vec<String>, std::fmt::Error> {
            let mut keys = vec![format!("{}\n\u{e9}", self.0.as_ref()); N];
            'outer: for (r#in, byte) in br#"a"b"#.iter().enumerate() {
                while r#in >= 0x1F_usize && *byte != b'\'' || 1.5e3_f64 < 2. {
                    if cfg!(unix) {
                        continue 'outer;
                    }
                    keys.push('é'.to_string());
                    break 'outer;
                }
            }
            #[cfg(any())]
            keys.clear();
            Ok(keys)
        }
    }

    pub struct Plain;

    impl Plain {
        #[derivation_part]
        fn method(&self) {}
    }
}

#[rustfmt::skip]
mod reformatted {
    use super::*;

    /// Documented
    #[derivation_part]
    fn words<
        'text,
    >(
        text: &'text str,
        stop: &str,
    ) -> Option<Vec<&'text str,>> {
        // A comment
        let first=text.lines()
            .next()?
            .trim();
        Some(
            first.split(' ').filter(|word|*word!=stop).collect(),
        )
    }
}

mod changed {
    use super::*;

    #[derivation_part]
    fn words<'a>(text: &'a str, stop: &str) -> Option<Vec<&'a str>> {
        let first = text.lines().next()?.trim_end();
        Some(first.split(' ').filter(|word| *word != stop).collect())
    }
}

#[test]
fn follows_the_code() {
    assert_eq!(fingerprint!(base::words), fingerprint!(reformatted::words));
    assert_ne!(fingerprint!(base::words), fingerprint!(changed::words));
}

#[test]
fn order_counts() {
    assert_ne!(fingerprint!(base::words, base::LIMIT), fingerprint!(base::LIMIT, base::words));
}

/// A compiler or dependency update that moves this would rebuild everything derived
#[test]
fn stays_the_same() {
    let every = fingerprint!(base::words, base::LIMIT, base::STOP, base::row_keys, base::Plain::method);
    assert_eq!(format!("{every:#x}"), "0x45ef2c540fc2133ce562bd16bec40c0f");
}

mod written {
    use super::*;

    #[derivation_part]
    pub(super) fn total(extra: usize) -> Vec<usize> {
        vec![extra * 2, 1]
    }
}

mod from_macro {
    use super::*;

    macro_rules! total {
        ($vis:vis $arg:ident: $arg_ty:ty => $ty:ty, $value:expr) => {
            #[derivation_part]
            $vis fn total($arg: $arg_ty) -> $ty {
                $value
            }
        };
    }
    total!(pub(super) extra: usize => Vec<usize>, vec![extra * 2, 1]);
}

mod with_cfg {
    use super::*;

    #[derivation_part]
    #[cfg(any())]
    pub(super) fn total() {}

    #[derivation_part]
    #[cfg(not(any()))]
    pub(super) fn total(extra: usize) -> Vec<usize> {
        vec![extra * 2, 1]
    }
}

#[test]
fn macros_and_cfg_leave_no_trace() {
    assert_eq!(fingerprint!(written::total), fingerprint!(from_macro::total));
    assert_eq!(fingerprint!(written::total), fingerprint!(with_cfg::total));
}

#[derive(Migrateable)]
enum Value {
    V1(Type<String>),
}

#[derive(Migrateable)]
enum ValueMigrated {
    V1(Type<String>),
    V2(Type<String>),
}

impl MigrateFrom<String, ValueMigrated, 2> for String {
    fn migrate_from(prev: String) -> MigrateResult<Self> {
        Ok(prev.to_lowercase())
    }
}

#[test]
fn follows_what_it_reads() {
    let value = fingerprint!(base::words, reads(Value));
    assert_ne!(fingerprint!(base::words), value);
    assert_ne!(value, fingerprint!(base::words, reads(ValueMigrated)), "a new version with the same type");
}
