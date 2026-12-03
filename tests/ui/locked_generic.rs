use migrateable::{HashedTypeDef, Locked};

#[derive(HashedTypeDef, Locked)]
struct Wrapper<T> {
    inner: T,
}

fn main() {}
