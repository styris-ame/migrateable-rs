//! How the errors users will actually meet read. Every other misuse of the derive is covered by
//! `migrateable_derive`'s own unit tests.

#[test]
fn misuse() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
