use migrateable::Locked;

#[derive(Locked)]
#[locked(0x1)]
struct User {
    name: String,
}

fn main() {}
