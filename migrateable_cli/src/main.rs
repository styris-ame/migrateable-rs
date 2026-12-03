use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use anyhow::{Context, Result, anyhow, bail};
use cargo_metadata::diagnostic::DiagnosticLevel;
use cargo_metadata::{Message, MetadataCommand};
use clap::{Parser, Subcommand};

/// rustc reports every failing `const` of a crate in one pass, but a crate whose types fail stops the targets
/// depending on it (its bins and tests) from being checked. So each pass reaches one more layer of them.
const MAX_PASSES: usize = 10;

#[derive(Parser)]
#[command(name = "migrateable", about = "Locks the type hashes of `#[derive(Locked)]` types")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Writes `#[locked(…)]` on every unlocked type, and relocks changed ones when asked
    Lock {
        /// Relock these changed types, by name or by `module::path::Name`
        #[arg(long, value_name = "TYPE")]
        relock: Vec<String>,
        /// Relock every changed type. For stored data, a changed type needs a new version instead.
        #[arg(long, conflicts_with = "relock")]
        relock_all: bool,
        /// Passed to `cargo check`, which gets `--all-targets` when there are none
        #[arg(last = true)]
        cargo_args: Vec<String>,
    },
}

/// What an unlocked or changed `Locked` type reports while `migrateable lock` checks its crate:
/// `MIGRATEABLE_LOCK|state|file|line|column|path|current hash|locked hash|`, the hashes in bare hex
struct Marker {
    path: String,
    file: PathBuf,
    /// `file:line` as rustc gave it, relative to the workspace root, with `/` separators
    at: String,
    line: usize,
    column: usize,
    current: u128,
    /// The hash it's locked to, for a changed type
    locked: Option<u128>,
}

impl Marker {
    fn parse(text: &str, root: &Path) -> Option<Self> {
        let start = text.find("MIGRATEABLE_LOCK|")?;
        let fields: Vec<&str> = text[start..].lines().next()?.split('|').collect();
        let [_, state, file, line, column, path, current, locked, ..] = fields[..] else {
            return None;
        };
        let hex = |digits: &str| u128::from_str_radix(digits, 16).ok();
        Some(Self {
            path: path.to_owned(),
            file: root.join(file),
            at: format!("{}:{line}", file.replace('\\', "/")),
            line: line.parse().ok()?,
            column: column.parse().ok()?,
            current: hex(current)?,
            locked: match state {
                "unlocked" => None,
                "changed" => Some(hex(locked)?),
                _ => return None,
            },
        })
    }

    /// A macro can give two types one location, so it takes the path too
    fn key(&self) -> (String, String) {
        (self.path.clone(), self.at.clone())
    }

    /// By name, by `module::path::Name`, or by `file:line` for types that share a path
    fn named(&self, name: &str) -> bool {
        self.path == name || self.path.ends_with(&format!("::{name}")) || self.at == name.replace('\\', "/")
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let Commands::Lock {
        relock,
        relock_all,
        cargo_args,
    } = Cli::parse().command;
    let root = workspace_root(&cargo_args)?;
    // A type in a bin or test only reports once the crate it depends on compiles, so a name can match on any pass
    let mut found: HashSet<&str> = HashSet::new();
    // Why each type left alone, by its path and location, couldn't be edited
    let mut unplaced: BTreeMap<(String, String), String> = BTreeMap::new();

    for _ in 0..MAX_PASSES {
        let markers = discover(&cargo_args, &root)?;
        for name in &relock {
            let named: Vec<&Marker> = markers.iter().filter(|m| m.named(name)).collect();
            if let [_, _, ..] = named[..] {
                let types: Vec<String> = named.iter().map(|m| format!("{} at {}", m.path, m.at)).collect();
                bail!("`{name}` names more than one type, so pass its path, or its file and line: {}", types.join(", "));
            }
            if !named.is_empty() {
                found.insert(name);
            }
        }

        let editing = |marker: &Marker| {
            !unplaced.contains_key(&marker.key())
                && (marker.locked.is_none() || relock_all || relock.iter().any(|name| marker.named(name)))
        };
        let (edits, left): (Vec<&Marker>, Vec<&Marker>) = markers.iter().partition(|m| editing(m));
        if edits.is_empty() {
            let left: Vec<&Marker> = left.into_iter().filter(|m| !unplaced.contains_key(&m.key())).collect();
            for marker in &left {
                println!(
                    "{} changed since it was locked ({} → {}), at {}. Add a new version with a migration, or relock it with \
                     `--relock {}` if nothing was ever stored or sent with it.",
                    marker.path,
                    literal(marker.locked.unwrap_or_default()),
                    literal(marker.current),
                    marker.at,
                    marker.path,
                );
            }
            if !left.is_empty() || !unplaced.is_empty() {
                println!(
                    "A crate with a type left like this won't compile until then, so targets depending on it weren't checked."
                );
            }
            if !unplaced.is_empty() {
                bail!("Some types weren't edited:\n{}", unplaced.into_values().collect::<Vec<_>>().join("\n"));
            }
            if let Some(name) = relock.iter().find(|name| !found.contains(name.as_str())) {
                bail!("No changed type is named `{name}`");
            }
            return Ok(());
        }

        let skipped = apply(&edits)?;
        for marker in edits {
            if let Some((_, why)) = skipped.iter().find(|(skipped, _)| std::ptr::eq(*skipped, marker)) {
                unplaced.insert(marker.key(), why.clone());
                continue;
            }
            match marker.locked {
                None => println!("Locked {} at {}", marker.path, marker.at),
                Some(old) => println!("Relocked {}: {} → {}", marker.path, literal(old), literal(marker.current)),
            }
        }
    }
    bail!("Still finding types to lock after {MAX_PASSES} passes")
}

/// The workspace whose root rustc's relative paths start from, which `--manifest-path` can point elsewhere
fn workspace_root(cargo_args: &[String]) -> Result<PathBuf> {
    let mut metadata = MetadataCommand::new();
    metadata.no_deps();
    let mut args = cargo_args.iter();
    while let Some(arg) = args.next() {
        if let Some(path) = arg.strip_prefix("--manifest-path=") {
            metadata.manifest_path(path);
        } else if arg == "--manifest-path"
            && let Some(path) = args.next()
        {
            metadata.manifest_path(path);
        }
    }
    Ok(metadata.exec()?.workspace_root.into_std_path_buf())
}

/// Runs `cargo check` with discovery on, and reads every marker. A type checked for several targets reports once.
fn discover(cargo_args: &[String], root: &Path) -> Result<Vec<Marker>> {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.args(["check", "--message-format=json", "--features", "migrateable/__lock_discover"]);
    if cargo_args.is_empty() {
        command.arg("--all-targets");
    } else {
        command.args(cargo_args);
    }
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("Couldn't run `cargo check`")?;
    let stdout = child.stdout.take().context("`cargo check` gave no output")?;
    // Cargo's own output only matters when it fails without reaching rustc. Read on a thread, so neither pipe can
    // fill up and stall the other.
    let mut stderr = child.stderr.take().context("`cargo check` gave no output")?;
    let stderr = std::thread::spawn(move || {
        let mut text = String::new();
        stderr.read_to_string(&mut text).map(|_| text)
    });

    let mut markers = BTreeMap::new();
    let mut errors: Vec<String> = Vec::new();
    for message in Message::parse_stream(BufReader::new(stdout)) {
        let Message::CompilerMessage(message) = message? else {
            continue;
        };
        let diagnostic = message.message;
        let rendered = diagnostic.rendered.as_deref().filter(|text| !text.is_empty()).unwrap_or(&diagnostic.message);
        match Marker::parse(&diagnostic.message, root).or_else(|| Marker::parse(rendered, root)) {
            Some(marker) => {
                markers.insert((marker.key(), marker.column), marker);
            }
            // A lib and its unit tests are checked apart, so each of their errors comes twice
            None if diagnostic.level == DiagnosticLevel::Error
                && !diagnostic.message.starts_with("aborting due to")
                && !errors.iter().any(|error| error == rendered) =>
            {
                errors.push(rendered.to_owned());
            }
            None => {}
        }
    }
    let status = child.wait()?;
    let stderr = stderr.join().map_err(|_| anyhow!("Couldn't read `cargo check`'s output"))??;

    if !errors.is_empty() {
        bail!("`cargo check` failed, so nothing was edited:\n{}", errors.join("\n"));
    }
    if !status.success() && markers.is_empty() {
        bail!("`cargo check` failed before reaching any `Locked` type ({status}):\n{stderr}");
    }
    Ok(markers.into_values().collect())
}

/// Edits each file in place from its last marker up, so the ones above don't move and every other byte, line
/// endings included, stays as it was. Returns the markers it left alone and why: one whose location doesn't hold
/// what it expects is never edited.
fn apply<'a>(edits: &[&'a Marker]) -> Result<Vec<(&'a Marker, String)>> {
    let mut skipped = Vec::new();
    let mut by_file: BTreeMap<&Path, Vec<&Marker>> = BTreeMap::new();
    for marker in edits {
        by_file.entry(&marker.file).or_default().push(marker);
    }

    for (file, mut markers) in by_file {
        let mut content = fs::read_to_string(file).with_context(|| format!("Couldn't read {}", file.display()))?;
        markers.sort_by_key(|m| std::cmp::Reverse((m.line, m.column)));
        for marker in markers {
            let (line_start, line) =
                find_line(&content, marker.line).with_context(|| format!("{} has no line {}", file.display(), marker.line))?;
            let column = line
                .char_indices()
                .map(|(index, _)| index)
                .chain([line.len()])
                .nth(marker.column.saturating_sub(1))
                .with_context(|| format!("{} has no column {}", marker.at, marker.column))?;
            let at = line_start + column;
            let lock = literal(marker.current);
            let name = marker.path.rsplit("::").next().unwrap_or(&marker.path);
            match marker.locked {
                // A type a macro made can carry another item's location, like `enum_pair`'s with its enum's `pub`
                None if !defines(&content[at..], name) => skipped.push((
                    marker,
                    format!(
                        "{} isn't defined at {}, so a macro probably made it. Lock it with `#[locked({lock})]` among the \
                         attributes the macro gives it.",
                        marker.path, marker.at
                    ),
                )),
                // On its own line when the item starts its line, else right before it, as in a one-line item
                None if line[..column].trim().is_empty() => {
                    let ending = &content[line_start + line.len()..];
                    let newline = if ending.starts_with("\r\n") || ending.is_empty() && content.contains("\r\n") {
                        "\r\n"
                    } else {
                        "\n"
                    };
                    content.insert_str(line_start, &format!("{}#[locked({lock})]{newline}", &line[..column]));
                }
                None => content.insert_str(at, &format!("#[locked({lock})] ")),
                Some(old) => {
                    let found = &line[column..];
                    let found = &found[..found.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(found.len())];
                    if parse_literal(found) == Some(old) {
                        content.replace_range(at..at + found.len(), &lock);
                    } else {
                        skipped.push((
                            marker,
                            format!("Expected {}'s lock {} at {}, but found `{found}`", marker.path, literal(old), marker.at),
                        ));
                    }
                }
            }
        }
        fs::write(file, content).with_context(|| format!("Couldn't write {}", file.display()))?;
    }
    Ok(skipped)
}

/// Whether `text` starts by defining `name`: its visibility if any, then `struct`, `enum` or `union` and the name
fn defines(text: &str, name: &str) -> bool {
    let mut text = text;
    if let Some(rest) = text.strip_prefix("pub").filter(|rest| rest.starts_with(|c: char| c.is_whitespace() || c == '(')) {
        text = rest.trim_start();
        if text.starts_with('(') {
            text = text.find(')').map_or("", |end| text[end + 1..].trim_start());
        }
    }
    ["struct", "enum", "union"]
        .iter()
        .find_map(|keyword| text.strip_prefix(keyword).filter(|rest| rest.starts_with(char::is_whitespace)))
        .and_then(|rest| rest.trim_start().strip_prefix(name))
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

/// Where 1-based line `number` starts, and its text without its line ending
fn find_line(content: &str, number: usize) -> Option<(usize, &str)> {
    let mut start = 0;
    for (index, text) in content.split_inclusive('\n').enumerate() {
        if index + 1 == number {
            let text = text.strip_suffix('\n').unwrap_or(text);
            return Some((start, text.strip_suffix('\r').unwrap_or(text)));
        }
        start += text.len();
    }
    None
}

/// An integer literal as `#[locked]` accepts it: any base, with underscores and an optional `u128` suffix
fn parse_literal(text: &str) -> Option<u128> {
    let text = text.strip_suffix("u128").unwrap_or(text).replace('_', "");
    let (radix, digits) = match text.get(..2) {
        Some("0x" | "0X") => (16, &text[2..]),
        Some("0o" | "0O") => (8, &text[2..]),
        Some("0b" | "0B") => (2, &text[2..]),
        _ => (10, &text[..]),
    };
    u128::from_str_radix(digits, radix).ok()
}

fn literal(hash: u128) -> String {
    format!("{hash:#034x}")
}
