use migrateable::Derivation;

fn normalize() {}

#[derive(Derivation)]
#[derivation(normalize)]
struct SearchRowsV1;

fn main() {}
