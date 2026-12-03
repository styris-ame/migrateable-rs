use migrateable::Locked;

/// Only checked once the lib it depends on compiles
#[derive(Locked)]
struct Settings {
    verbose: bool,
}

fn main() {
    let settings = Settings {
        verbose: lock_crate::statuses() > 1,
    };
    println!("{}", settings.verbose);
}
