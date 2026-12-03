//! `migrateable lock` on copies of `fixtures/lock_crate`, built in a directory under migrateable's own `target`

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SOURCES: [&str; 3] = ["src/lib.rs", "src/store.rs", "src/main.rs"];

/// A fresh copy of the fixture crate, depending on this checkout of migrateable, with `\n` line endings whatever
/// git checked it out with
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
        let root = tmp.join("lock_crate").join(name);
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lock_crate");
        copy_dir(&fixture, &root);
        let fixture = Self {
            root,
        };

        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let migrateable = workspace.display().to_string().replace('\\', "/");
        // Cargo leaves a workspace root's directory out of where it builds it, so copies sharing a name would share
        // their build too
        fixture.edit("Cargo.toml", "[package]\nname = \"lock_crate\"", &format!("[package]\nname = \"lock_crate_{name}\""));
        fixture.edit("Cargo.toml", r#"path = "../../../..""#, &format!(r#"path = "{migrateable}""#));
        for file in SOURCES {
            fixture.write(file, &fixture.read(file));
        }
        // migrateable's own lock file, so resolving the copy needs no network
        fs::copy(workspace.join("Cargo.lock"), fixture.root.join("Cargo.lock")).unwrap();
        fixture
    }

    fn command(&self, program: &str, dir: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(dir)
            .env("CARGO_TARGET_DIR", Path::new(env!("CARGO_TARGET_TMPDIR")).join("lock_crate/target"));
        command
    }

    fn lock(&self, args: &[&str]) -> Output {
        self.lock_from(&self.root, args)
    }

    fn lock_from(&self, dir: &Path, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_migrateable"), dir).arg("lock").args(args).output().unwrap()
    }

    /// Whether the crate compiles as it would without the tool, so every lock it holds matches
    fn compiles(&self) -> bool {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        self.command(&cargo, &self.root).args(["check", "--all-targets", "--quiet"]).status().unwrap().success()
    }

    /// With `\n` line endings
    fn read(&self, file: &str) -> String {
        self.raw(file).replace("\r\n", "\n")
    }

    fn raw(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).unwrap()
    }

    fn write(&self, file: &str, content: &str) {
        fs::write(self.root.join(file), content).unwrap();
    }

    fn sources(&self) -> [String; 3] {
        SOURCES.map(|file| self.raw(file))
    }

    fn edit(&self, file: &str, from: &str, to: &str) {
        let content = self.read(file);
        assert!(content.contains(from), "{file} has no `{from}`");
        self.write(file, &content.replacen(from, to, 1));
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(entry.file_name()));
        } else {
            fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn succeeded(output: &Output) {
    assert!(output.status.success(), "migrateable lock failed:\n{}{}", stdout(output), stderr(output));
}

const LOCK: &str = "#[locked(0x";
/// `#[locked(0x` with its 32 digits and `)]`
const LOCK_LEN: usize = LOCK.len() + 32 + 2;

/// The 1-based line `needle` (which can span lines) starts on
fn line_of(content: &str, needle: &str) -> usize {
    let start = content.find(needle).unwrap_or_else(|| panic!("no `{needle}`"));
    content[..start].matches('\n').count() + 1
}

/// The hash locked on the line above `item`, indented like it
fn lock_above(content: &str, item: &str) -> u128 {
    let index = line_of(content, item) - 1;
    let lines: Vec<&str> = content.lines().collect();
    let indent = &lines[index][..lines[index].len() - lines[index].trim_start().len()];
    let above = lines[index - 1];
    let hex = above
        .strip_prefix(indent)
        .and_then(|line| line.strip_prefix(LOCK))
        .and_then(|line| line.strip_suffix(")]"))
        .unwrap_or_else(|| panic!("`{above}` isn't a lock above `{item}`"));
    u128::from_str_radix(hex, 16).unwrap_or_else(|_| panic!("`{above}` isn't a lock above `{item}`"))
}

/// The hash locked right before `item`, on its line
fn lock_inline(content: &str, item: &str) -> u128 {
    let start = content.find(item).unwrap_or_else(|| panic!("no `{item}`"));
    let lock = &content[start - LOCK_LEN - 1..start];
    let hex = lock.strip_prefix(LOCK).and_then(|lock| lock.strip_suffix(")] "));
    u128::from_str_radix(hex.unwrap_or_else(|| panic!("`{lock}` isn't a lock before `{item}`")), 16).unwrap()
}

/// `content` with every lock the tool wrote taken out again: a lock on its own line with that line, and one before
/// an item with the space after it
fn without_locks(content: &str) -> String {
    let mut content = content.to_owned();
    while let Some(start) = content.find(LOCK) {
        let line_start = content[..start].rfind('\n').map_or(0, |index| index + 1);
        let end = start + LOCK_LEN;
        if content[line_start..start].trim().is_empty() {
            let line_end = content[end..].find('\n').map_or(content.len(), |index| end + index + 1);
            content.replace_range(line_start..line_end, "");
        } else {
            content.replace_range(start..=end, "");
        }
    }
    content
}

#[test]
fn locks_every_type_in_one_run() {
    let fixture = Fixture::new("every_type");
    // Edits keep each line's own ending, in a CRLF file and in one mixing both
    fixture.write("src/store.rs", &fixture.read("src/store.rs").replace('\n', "\r\n"));
    let mixed: String = fixture
        .read("src/main.rs")
        .split_inclusive('\n')
        .enumerate()
        .map(|(index, line)| {
            if index % 2 == 0 {
                line.replace('\n', "\r\n")
            } else {
                line.to_owned()
            }
        })
        .collect();
    fixture.write("src/main.rs", &mixed);
    let before = fixture.sources();

    let output = fixture.lock(&[]);
    succeeded(&output);

    let after = fixture.sources();
    for (file, (before, after)) in SOURCES.iter().zip(before.iter().zip(&after)) {
        assert_eq!(&without_locks(after), before, "{file} changed beyond its locks");
    }
    assert!(!after[1].replace("\r\n", "").contains('\n'), "a CRLF file stays CRLF:\n{}", after[1]);

    let lib = fixture.read("src/lib.rs");
    let store = fixture.read("src/store.rs");
    // Below its doc comment and attributes, inside a `macro_rules!` wrapper, indented in a module, in a function,
    // and in a bin that's only checked once the lib compiles
    assert!(lib.contains("#[non_exhaustive]\n#[locked("), "the lock goes right above the item:\n{lib}");
    lock_above(&lib, "pub struct User");
    lock_above(&lib, "pub struct Request");
    lock_above(&lib, "enum Status");
    lock_above(&lib, "struct Local {\n            id: u8");
    lock_above(&lib, "struct Local {\n            id: u16");
    lock_above(&store, "pub struct Item {\n        pub id: u32");
    lock_above(&store, "pub struct Item {\n        pub id: u64");
    lock_above(&fixture.read("src/main.rs"), "struct Settings");
    // An item that shares its line with what comes before it gets its lock on that line
    lock_inline(&lib, "pub struct Flag");
    lock_inline(&lib, "pub struct Inline");

    let printed = stdout(&output);
    for path in ["User", "Request", "Flag", "Inline", "Local", "nested::Status", "store::a::Item", "store::b::Item", "Settings"] {
        assert!(printed.contains(&format!("Locked lock_crate::{path} at ")), "{path} isn't listed:\n{printed}");
    }
    assert!(fixture.compiles());

    succeeded(&fixture.lock(&[]));
    assert_eq!(fixture.sources(), after, "a second run has nothing to do");
}

#[test]
fn relocks_only_what_it_is_asked_to() {
    let fixture = Fixture::new("relock");
    succeeded(&fixture.lock(&[]));
    fixture.edit("src/lib.rs", "pub name: String", "pub name: Vec<u8>");
    fixture.edit("src/lib.rs", "id: u8,", "id: u32,");
    fixture.edit("src/lib.rs", "id: u16,", "id: i32,");
    fixture.edit("src/store.rs", "pub id: u32", "pub id: u16");
    fixture.edit("src/store.rs", "pub id: u64", "pub id: i64");
    let changed = fixture.sources();
    let (a, b) = ("pub struct Item {\n        pub id: u16", "pub struct Item {\n        pub id: i64");
    let (first, second) = ("struct Local {\n            id: u32", "struct Local {\n            id: i32");

    let output = fixture.lock(&[]);
    succeeded(&output);
    let printed = stdout(&output);
    for path in ["User", "Local", "store::a::Item", "store::b::Item"] {
        assert!(printed.contains(&format!("lock_crate::{path} changed since it was locked")), "{path}:\n{printed}");
    }
    assert_eq!(fixture.sources(), changed, "changed types are only listed");

    // A name shared by two types, or a path shared by two, is refused with what would tell them apart
    let item = format!("src/store.rs:{}", line_of(&changed[1], a) - 1);
    let local = format!("src/lib.rs:{}", line_of(&changed[0], first) - 1);
    for (name, types) in [
        (
            "Item",
            [format!("lock_crate::store::a::Item at {item}"), "lock_crate::store::b::Item at src/store.rs:".into()],
        ),
        ("Local", [format!("lock_crate::Local at {local}"), "lock_crate::Local at src/lib.rs:".into()]),
    ] {
        let output = fixture.lock(&["--relock", name]);
        assert!(!output.status.success());
        let refused = stderr(&output);
        assert!(refused.contains(&format!("`{name}` names more than one type")), "{refused}");
        for each in types {
            assert!(refused.contains(&each), "{refused}");
        }
        assert_eq!(fixture.sources(), changed);
    }

    let output = fixture.lock(&["--relock", "a::Item", "--relock", &local]);
    succeeded(&output);
    let printed = stdout(&output);
    assert!(printed.contains("Relocked lock_crate::store::a::Item: "), "{printed}");
    assert_eq!(printed.matches("Relocked lock_crate::Local: ").count(), 1, "{printed}");
    let [lib, store, _] = fixture.sources();
    assert_ne!(lock_above(&store, a), lock_above(&changed[1], a));
    assert_eq!(lock_above(&store, b), lock_above(&changed[1], b), "b::Item is left alone");
    assert_ne!(lock_above(&lib, first), lock_above(&changed[0], first));
    assert_eq!(lock_above(&lib, second), lock_above(&changed[0], second), "the other Local is left alone");
    assert_eq!(lock_above(&lib, "pub struct User"), lock_above(&changed[0], "pub struct User"), "User is left alone");

    let output = fixture.lock(&["--relock-all"]);
    succeeded(&output);
    let printed = stdout(&output);
    for path in ["User", "Local", "store::b::Item"] {
        assert!(printed.contains(&format!("Relocked lock_crate::{path}: 0x")), "{path}:\n{printed}");
    }
    assert!(!printed.contains("store::a::Item"), "{printed}");
    assert!(fixture.compiles());
}

/// A bin's types only report once the lib compiles, so a name for one is found on a later pass
#[test]
fn relocks_a_type_found_on_a_later_pass() {
    let fixture = Fixture::new("later_pass");
    succeeded(&fixture.lock(&[]));
    fixture.edit("src/store.rs", "pub mod b {", "#[derive(migrateable::Locked)]\npub struct Fresh;\n\npub mod b {");
    fixture.edit("src/main.rs", "    verbose: bool,\n", "    verbose: bool,\n    _quiet: (),\n");
    fixture.edit(
        "src/main.rs",
        "        verbose: lock_crate::statuses() > 1,\n",
        "        verbose: lock_crate::statuses() > 1,\n        _quiet: (),\n",
    );

    let output = fixture.lock(&["--relock", "Settings"]);
    succeeded(&output);
    let printed = stdout(&output);
    assert!(printed.contains("Locked lock_crate::store::Fresh at "), "{printed}");
    assert!(printed.contains("Relocked lock_crate::Settings: "), "{printed}");
    assert!(fixture.compiles());

    let output = fixture.lock(&["--relock", "Missing"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("No changed type is named `Missing`"), "{}", stderr(&output));
}

#[test]
fn a_compile_error_edits_nothing() {
    let fixture = Fixture::new("compile_error");
    fixture.edit("src/lib.rs", "pub mod store;", "pub mod store;\n\npub fn broken() -> u8 {\n    \"text\"\n}");
    let before = fixture.sources();

    let output = fixture.lock(&[]);
    assert!(!output.status.success());
    let error = stderr(&output);
    assert!(error.contains("`cargo check` failed, so nothing was edited"), "{error}");
    assert!(error.contains("mismatched types"), "{error}");
    assert_eq!(error.matches("mismatched types").count(), 1, "reported once, not per target:\n{error}");
    assert_eq!(fixture.sources(), before);
}

#[test]
fn runs_from_a_subdirectory() {
    let fixture = Fixture::new("subdirectory");
    succeeded(&fixture.lock_from(&fixture.root.join("src"), &["--", "--lib"]));
    lock_above(&fixture.read("src/lib.rs"), "pub struct User");
    lock_above(&fixture.read("src/store.rs"), "pub struct Item");
    assert!(!fixture.read("src/main.rs").contains("#[locked("), "`--lib` leaves the bin unchecked");
}

/// A type a macro made with another item's tokens, like `enum_pair`'s, reports that item's location. It's left for
/// the user, with its hash, rather than locking the other item with it.
#[test]
fn a_type_without_its_own_location_is_left_alone() {
    let fixture = Fixture::new("macro_made");
    let paired = r"
macro_rules! paired {
    ($(#[$attr:meta])* $vis:vis enum $name:ident { $($variant:ident($ty:ty)),* } as $data:ident) => {
        $(#[$attr])* $vis enum $name { $($variant),* }

        #[derive(Locked)]
        $vis enum $data { $($variant($ty)),* }
    };
}

paired! {
    #[derive(Locked)]
    pub enum Kind { Text(String), Number(u64) } as KindData
}
";
    fixture.write("src/lib.rs", &(fixture.read("src/lib.rs") + paired));

    let output = fixture.lock(&[]);
    assert!(!output.status.success());
    let lib = fixture.read("src/lib.rs");
    let kind = lock_above(&lib, "pub enum Kind {");
    assert_eq!(lib.matches(&format!("{kind:#034x}")).count(), 1, "only Kind's own lock goes there:\n{lib}");
    let error = stderr(&output);
    let at = format!("src/lib.rs:{}", line_of(&lib, "pub enum Kind {"));
    assert!(
        error.contains(&format!(
            "lock_crate::KindData isn't defined at {at}, so a macro probably made it. Lock it with `#[locked(0x"
        )),
        "{error}"
    );
    assert!(stdout(&output).contains("Locked lock_crate::User at "), "the rest are locked:\n{}", stdout(&output));
}
