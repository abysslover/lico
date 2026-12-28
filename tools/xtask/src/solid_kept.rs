//! What a measure found of each small change of a source (`solid.rs`), kept so that it is not found again: a change inside one function is then answered by the
//! changes of that function, and a test that was added by none.
//!
//! What was found of a change is taken again, and the change not run, only when all of this is so:
//!   - it was noticed (by a test that failed, or by tests that did not end) or it did not build: a change that went unnoticed is never kept;
//!   - the function it stands in has the text it had, to the character, under the same head (or, outside the functions, its line has);
//!   - what the file promises is what it was: the lines outside the bodies of its functions;
//!   - the test code of the component holds every line it held: tests may have been added, none taken away or changed;
//!   - the measure tries the same changes with the same patience.
//! Nothing is said by this of what the other functions of the file do now: as a record of one file says nothing of the other files of its component.
//! `cargo xtask solid verify`, and `measure --whole`, take nothing from here and run every change.
//!
//! The files are private (under the build root, beside the copies of the tree): a file that is gone, or that cannot be read, means that every change runs.

use crate::sha256;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FORMAT: u64 = 1;

/// How the tests ended with a change in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    Survived,
    Noticed,
    NoEnd,
    NoBuild,
    /// In a way the measure does not know, which is never taken for noticed.
    Unknown,
}

impl End {
    pub fn word(self) -> &'static str {
        match self {
            End::Survived => "survived",
            End::Noticed => "noticed",
            End::NoEnd => "no_end",
            End::NoBuild => "no_build",
            End::Unknown => "unknown",
        }
    }

    fn kept(word: &str) -> Option<End> {
        [End::Noticed, End::NoEnd, End::NoBuild].into_iter().find(|end| end.word() == word)
    }
}

/// How a change ended, and the tests that did not end.
pub type Ended = (End, Vec<String>);

/// What the last measure must have been made with for its findings to hold now.
#[derive(Debug, Clone, Copy)]
pub struct Made<'a> {
    pub promise: &'a str,
    /// The lines of the test code of the component, as `short` gives them.
    pub tests: &'a [String],
    pub tool: &'a str,
}

/// The lines of the test code of a component, each as a short hash.
pub fn short<S: AsRef<str>>(lines: &[S]) -> Vec<String> {
    lines.iter().map(|line| sha256::hex(line.as_ref().as_bytes())[..16].to_string()).collect()
}

/// Does `now` hold every line of `was`, each as often.
pub fn all_held(was: &[String], now: &[String]) -> bool {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for line in now {
        *count.entry(line).or_default() += 1;
    }
    was.iter().all(|line| count.get_mut(line.as_str()).is_some_and(|left| {
        let there = *left > 0;
        *left = left.saturating_sub(1);
        there
    }))
}

fn file(work: &Path, path: &str) -> PathBuf {
    work.join("kept").join(format!("{}.json", &sha256::hex(path.as_bytes())[..24]))
}

fn words(list: &Value) -> Option<Vec<String>> {
    list.as_array()?.iter().map(|word| word.as_str().map(str::to_string)).collect()
}

fn read_file(work: &Path, path: &str, made: Made) -> Option<BTreeMap<String, Ended>> {
    let got: Value = serde_json::from_slice(&std::fs::read(file(work, path)).ok()?).ok()?;
    if got["format"] != FORMAT || got["file"] != path || got["promise"] != made.promise || got["tool"] != made.tool || !all_held(&words(&got["tests"])?, made.tests) {
        return None;
    }
    let mut found = BTreeMap::new();
    for (name, ended) in got["ended"].as_object()? {
        let [end, left] = ended.as_array()?.as_slice() else { return None };
        let (end, left) = (end.as_str()?, words(left)?);
        if let Some(end) = End::kept(end) {
            found.insert(name.clone(), (end, left));
        }
    }
    Some(found)
}

/// {the name of a change: how it ended} of the last measure of `path`, when it still says something of the tree as it is.
pub fn read(work: &Path, path: &str, made: Made) -> BTreeMap<String, Ended> {
    read_file(work, path, made).unwrap_or_default()
}

/// Keeps what this measure knows of `path`: of the changes that were run now and of those that were taken again.
pub fn write(work: &Path, path: &str, made: Made, ended: &BTreeMap<String, Ended>) -> Result<(), String> {
    let file = file(work, path);
    let part = file.with_extension(format!("{}.part", std::process::id()));
    let ended: BTreeMap<&String, Value> = ended.iter().filter(|(_, (end, _))| End::kept(end.word()).is_some()).map(|(name, (end, left))| (name, json!([end.word(), left]))).collect();
    let text = json!({"format": FORMAT, "file": path, "promise": made.promise, "tool": made.tool, "tests": made.tests, "ended": ended}).to_string();
    std::fs::create_dir_all(work.join("kept")).and_then(|_| std::fs::write(&part, text)).and_then(|_| std::fs::rename(&part, &file)).map_err(|e| format!("{}: {e}", file.display()))
}
