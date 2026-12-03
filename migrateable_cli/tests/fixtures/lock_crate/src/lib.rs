//! Types for `migrateable lock` to find, written the ways a crate using it would

use std::borrow::Cow;

use migrateable::Locked;

pub mod store;

/// Attributes and docs come before the lock
#[derive(Debug, Clone, Locked)]
#[non_exhaustive]
pub struct User {
    pub name: String,
}

/// Derives on an item passed through, like the site's `wire_type!`
macro_rules! wire_type {
    ($item:item) => {
        #[derive(Debug, Locked)]
        $item
    };
}

wire_type! {
    pub struct Request<'a> {
        pub query: Cow<'a, str>,
    }
}

#[derive(Debug, Locked)] pub struct Flag(pub bool);

wire_type! { pub struct Inline(pub u8); }

/// Two types with one path, which only their file and line tell apart
pub fn locals() -> usize {
    fn first() -> usize {
        #[derive(Locked)]
        struct Local {
            id: u8,
        }
        Local { id: 1 }.id as usize
    }

    fn second() -> usize {
        #[derive(Locked)]
        struct Local {
            id: u16,
        }
        Local { id: 2 }.id as usize
    }

    first() + second()
}

mod nested {
    use migrateable::Locked;

    #[derive(Locked)]
    enum Status {
        Active,
        Closed,
    }

    pub fn statuses() -> usize {
        [Status::Active, Status::Closed].len()
    }
}

pub fn statuses() -> usize {
    nested::statuses()
}
