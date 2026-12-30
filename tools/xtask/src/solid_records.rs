//! The records of `tests/solid.toml` (see `solid.rs`): what each says, whether it is of the tree as it is, and whether a change of a file leaves those that use it out.

use crate::solid_kept::{all_held, End};
use crate::solid_mirror::{asking_git, git, listed};
use crate::solid_surface::{decode_text_lossy, digest_lines, is_test_file, parts, push_test_lines, read_text_lossy, test_lines_from_paths, values, SolidIndex, SolidRecord};
use crate::sha256;
use std::collections::BTreeMap;
use std::path::Path;

pub const RECORDS: &str = "tests/solid.toml";
pub const HEADER: &str = "# The source files of components that are SOLID by the tests of their own component: every small change of the file made one of those tests fail
# (`cargo xtask solid measure PATH`, which writes these lines; never by hand). `source` is the hash of the file and `tests` the hash of
# the test code of its component at that moment; `changes` is how many changes were built, each one noticed. A change inside a solid file that
# leaves its promises and the tests of its component as they were selects the component's own tests and no test of the modules that use it
# (tools/xtask/src/solid.rs). A record that no longer matches selects nothing less: the file is asked about as before.
";

/// What a measure found of one source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Got {
    pub built: u64,
    pub noticed: u64,
    pub no_end: u64,
    pub no_build: u64,
    /// How many were not run: the last measure said how they end.
    pub kept: u64,
    /// The changes that went unnoticed: line, kind, text.
    pub missed: Vec<(usize, String, String)>,
    /// The changes that were noticed only because the tests did not end: each of them costs the whole patience of the measure.
    pub waited: Vec<(usize, String, String)>,
}

pub type Results = BTreeMap<String, Got>;

impl Got {
    pub fn holds(&self) -> bool {
        self.built > 0 && self.noticed == self.built
    }

    /// Counts how one change of the source `text` ended.
    pub fn count(&mut self, text: &str, line: usize, kind: &str, end: End, left: &[String], said: &str) {
        let short = |text: &str, most: usize| text.trim().chars().take(most).collect::<String>();
        let code = short(text.split('\n').nth(line - 1).unwrap_or_default(), 150);
        if end == End::NoBuild {
            self.no_build += 1;
            return;
        }
        self.built += 1;
        self.noticed += u64::from(matches!(end, End::Noticed | End::NoEnd));
        if end == End::NoEnd {
            self.no_end += 1;
            let which = if left.is_empty() { String::new() } else { format!("   [did not end: {}]", left.join(", ")) };
            self.waited.push((line, kind.to_string(), code.clone() + &which));
        }
        if end == End::Survived {
            self.missed.push((line, kind.to_string(), code));
        } else if end == End::Unknown {
            let last = short(said.trim().lines().last().unwrap_or_default(), 100);
            self.missed.push((line, kind.to_string(), format!("{code}   [the run ended in a way the measure does not know: {last}]")));
        }
    }
}

/// The folder of the component a source file belongs to; none for what is no source of a component.
pub fn component_of(path: &str) -> Option<&str> {
    let parts: Vec<&str> = path.split('/').collect();
    (parts.len() >= 4 && parts[0] == "components" && parts[2] == "src" && path.ends_with(".rs")).then(|| parts[1])
}

/// The lines of the test code of a component as the tree holds it.
pub fn test_lines(component: &str, files: &[String], root: &Path) -> Vec<String> {
    let src_folder = format!("components/{component}/");
    let test_folder = format!("tests/components/{component}/");
    let matched: Vec<String> = files
        .iter()
        .filter(|f| f.starts_with(&src_folder) || f.starts_with(&test_folder))
        .cloned()
        .collect();
    test_lines_from_paths(root, &matched)
}

pub fn records(root: &Path) -> BTreeMap<String, SolidRecord> {
    SolidIndex::load(root).records
}

/// The records that are not of the tree as it is, each with the reason. A commit holds none (a guard says so): after a change of a solid file, or of the tests of its
/// component, `cargo xtask solid again` measures them again and takes away those that no longer hold.
pub fn stale(root: &Path) -> Result<Vec<(String, &'static str)>, String> {
    let (files, mut found, mut tests_of) = (listed(root)?, Vec::new(), BTreeMap::new());
    for (path, record) in records(root) {
        let (Some(component), Ok(text)) = (component_of(&path), read_text_lossy(&root.join(&path))) else {
            found.push((path, "no source of a component is there"));
            continue;
        };
        let tests = tests_of.entry(component.to_string()).or_insert_with(|| digest_lines(&test_lines(component, &files, root)));
        if sha256::hex(text.as_bytes()) != record.source {
            found.push((path, "the file changed since it was measured"));
        } else if *tests != record.tests {
            found.push((path, "the tests of its component changed since it was measured"));
        }
    }
    Ok(found)
}

/// The text of a file as a commit holds it.
pub fn shown(root: &Path, rev: &str, path: &str) -> Option<String> {
    git(root, &["show", &format!("{rev}:{path}")]).map(|text| decode_text_lossy(&text).into_owned())
}

/// Does a change of this source of a component keep its users out? `Err` says why not; nothing for a file with no record. It does only when, besides the record:
///   - what the file promises is as it was in the base commit: every line outside the bodies of its functions (signatures, types, constants);
///   - no text, character or number in the bodies of its functions changed (the small changes try none of those);
///   - no line of the test code of the component was taken away or changed since the base commit (tests may be added).
pub fn solid_change(path: &str, base: Option<&str>, root: &Path) -> Result<(), Option<String>> {
    let no = |why: &str| Err(Some(why.to_string()));
    let (Some(component), Some(record)) = (component_of(path), records(root).remove(path)) else { return Err(None) };
    let Ok(now) = read_text_lossy(&root.join(path)) else { return no("the file is gone") };
    if sha256::hex(now.as_bytes()) != record.source {
        return no("its record is of another content of the file (measure it again)");
    }
    let mine = test_lines(component, &listed(root).map_err(Some)?, root);
    if digest_lines(&mine) != record.tests {
        return no("its record is of other tests of the component (measure it again)");
    }
    let rev = base.unwrap_or("HEAD");
    let Some(before) = shown(root, rev, path) else { return no("the file is new") };
    if parts(&before).map_err(Some)?.promise != parts(&now).map_err(Some)?.promise {
        return no("what it promises changed (a line outside the bodies of its functions)");
    }
    if values(&before).map_err(Some)? != values(&now).map_err(Some)? {
        return no("a text or a number in the bodies of its functions changed (the measure tries no such change)");
    }
    let src_folder = format!("components/{component}/");
    let test_folder = format!("tests/components/{component}/");
    let names = git(root, &["ls-tree", "-r", "-z", "--name-only", rev, "--", &src_folder, &test_folder]).unwrap_or_default();
    let mut names: Vec<String> = names.split(|b| *b == 0).map(|name| String::from_utf8_lossy(name).into_owned()).filter(|name| name.ends_with(".rs")).collect();
    names.sort();
    let mut was = Vec::new();
    for (name, text) in shown_together(root, rev, &names) {
        if let Some(text) = text {
            let _ = push_test_lines(&name, &text, false, &mut was);
        }
    }
    if !all_held(&was, &mine) {
        return no("a line of the tests of its component was taken away or changed");
    }
    Ok(())
}

/// The texts of many files as a commit holds them, asked of git at once; none for a file that is not in it.
pub fn shown_together(root: &Path, rev: &str, paths: &[String]) -> BTreeMap<String, Option<String>> {
    let one_by_one = || paths.iter().map(|path| (path.clone(), shown(root, rev, path))).collect();
    let asked: String = paths.iter().map(|path| format!("{rev}:{path}\n")).collect();
    let Some(said) = given(root, asked) else { return one_by_one() };
    let (mut found, mut rest) = (BTreeMap::new(), said.as_slice());
    for path in paths {
        let Some(end) = rest.iter().position(|b| *b == b'\n') else { return one_by_one() };
        let head = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        let size = head.rsplit_once(" blob ").and_then(|(_, size)| size.parse::<usize>().ok()).filter(|size| *size < rest.len());
        found.insert(path.clone(), size.map(|size| decode_text_lossy(&rest[..size]).into_owned()));
        rest = &rest[size.map_or(0, |size| size + 1)..];
    }
    found
}

fn given(root: &Path, asked: String) -> Option<Vec<u8>> {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = asking_git(root, &["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut to = child.stdin.take()?;
    // git answers while it is asked: both pipes are served at once
    let asks = std::thread::spawn(move || to.write_all(asked.as_bytes()));
    let done = child.wait_with_output().ok()?;
    asks.join().ok()?.ok()?;
    done.status.success().then_some(done.stdout)
}

pub fn write_records(found: &BTreeMap<String, SolidRecord>, root: &Path) -> Result<(), String> {
    let mut text = HEADER.to_string();
    for (path, r) in found {
        text.push_str(&format!("\n[[solid]]\nfile = \"{path}\"\nsource = \"{}\"\ntests = \"{}\"\nchanges = {}\n", r.source, r.tests, r.changes));
    }
    let file = root.join(RECORDS);
    std::fs::create_dir_all(root.join("tests")).and_then(|_| std::fs::write(&file, text)).map_err(|e| format!("{}: {e}", file.display()))
}

/// Writes the record of each file that holds and takes away the record of each that does not. The paths that hold.
pub fn record(results: &Results, root: &Path) -> Result<Vec<String>, String> {
    let (files, mut found, mut good) = (listed(root)?, records(root), Vec::new());
    for (path, got) in results {
        found.remove(path);
        if let (true, Some(component)) = (got.holds(), component_of(path)) {
            let source = sha256::hex(read_text_lossy(&root.join(path)).map_err(|e| format!("{path}: {e}"))?.as_bytes());
            found.insert(path.clone(), SolidRecord { file: path.clone(), source, tests: digest_lines(&test_lines(component, &files, root)), changes: got.built });
            good.push(path.clone());
        }
    }
    write_records(&found, root)?;
    Ok(good)
}

/// The sources of the component at `folder` (`components/NAME`, or its name) that are no test files.
pub fn sources(root: &Path, component: &str) -> Result<Vec<String>, String> {
    Ok(listed(root)?.into_iter().filter(|f| component_of(f) == Some(component) && !is_test_file(f)).collect())
}
