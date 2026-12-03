use migrateable::{HashedTypeDef, Migrateable, RkyvType};

#[derive(HashedTypeDef, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct UserV1 {
    name: String,
}

#[derive(HashedTypeDef, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct UserV2 {
    name: String,
    admin: bool,
}

#[derive(Migrateable)]
enum User {
    V1(RkyvType<UserV1>),
    V2(RkyvType<UserV2>),
}

fn main() {}
