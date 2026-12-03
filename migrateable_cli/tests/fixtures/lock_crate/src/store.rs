pub mod a {
    use migrateable::Locked;

    #[derive(Locked)]
    pub struct Item {
        pub id: u32,
    }
}

pub mod b {
    use migrateable::Locked;

    #[derive(Locked)]
    pub struct Item {
        pub id: u64,
    }
}
