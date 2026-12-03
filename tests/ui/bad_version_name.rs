use migrateable::{HashedTypeDef, Migrateable, RkyvType};

#[derive(HashedTypeDef)]
struct UserV1;

#[derive(Migrateable)]
enum User {
    Version1(RkyvType<UserV1>),
}

fn main() {}
