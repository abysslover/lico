//! `cargo xtask files`: a file of the tree that belongs to nothing. A source file that no crate declares is never compiled, so its tests never run and nobody sees it; a file of data that nothing names
//! is read by no test. What is there for people only is listed in `tests/files.toml`, each with its reason.

use crate::{graph, toml};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

const TABLE: &str = "tests/files.toml";
/// What cargo and these tools read themselves.
const OWN: [&str; 4] = ["Cargo.toml", "Cargo.lock", "tests/budget.toml", TABLE];
/// Whose words count when they name a file.
const NAMING: [&str; 5] = ["rs", "toml", "sh", "yml", "c"];

/// The table: what belongs to no test, and what changes the bytes of the released program.
#[derive(Debug, Default)]
pub struct Table {
    apart: Vec<(String, String)>,
    release: Vec<String>,
}

impl Table {
    pub fn read(root: &Path) -> Result<Table, String> {
        let text = std::fs::read_to_string(root.join(TABLE)).map_err(|e| format!("{TABLE}: {e}"))?;
        let v = toml::parse(&text).map_err(|e| format!("{TABLE}: {e}"))?;
        let mut apart = Vec::new();
        for entry in v["apart"].as_array().into_iter().flatten() {
            let (Some(files), Some(reason)) = (entry["files"].as_str(), entry["reason"].as_str().filter(|r| !r.trim().is_empty())) else {
                return Err(format!("{TABLE}: an entry of apart needs its files and its reason"));
            };
            apart.push((files.to_string(), reason.to_string()));
        }
        let release = v["release"]["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        Ok(Table { apart, release })
    }

    /// Those of `changed` for which `cargo xtask accept` is due.
    pub fn of_the_release<'a>(&self, changed: &'a [String]) -> Vec<&'a str> {
        changed.iter().filter(|file| self.release.iter().any(|glob| fits(glob, file))).map(String::as_str).collect()
    }
}

/// `*` is anything within a name, `**` anything at all.
pub fn fits(glob: &str, path: &str) -> bool {
    if let Some(rest) = glob.strip_prefix("**") {
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        return rest.is_empty() || fits(rest, path) || path.char_indices().any(|(at, c)| c == '/' && fits(rest, &path[at + 1..]));
    }
    if let Some(rest) = glob.strip_prefix('*') {
        let end = path.find('/').unwrap_or(path.len());
        return (0..=end).filter(|at| path.is_char_boundary(*at)).any(|at| fits(rest, &path[at..]));
    }
    match (glob.chars().next(), path.chars().next()) {
        (None, None) => true,
        (Some(a), Some(b)) if a == b => fits(&glob[a.len_utf8()..], &path[b.len_utf8()..]),
        _ => false,
    }
}

/// The path without `.` and `..`, which a `#[path = "../x.rs"]` leaves in it.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            part => out.push(part),
        }
    }
    out
}

fn below<'a>(files: &'a [String], folder: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let folder = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    files.iter().filter_map(move |file| Some((file.as_str(), file.strip_prefix(&folder)?)))
}

/// The files from which cargo compiles the package at `folder`: those it finds by itself and those the manifest names.
fn roots(files: &[String], folder: &str, manifest: &Value) -> Vec<String> {
    let mut found: Vec<String> = below(files, folder)
        .filter(|(_, at)| ["src/lib.rs", "src/main.rs", "build.rs"].contains(at) || ["src/bin/*.rs", "src/bin/*/main.rs", "tests/*.rs", "tests/*/main.rs", "examples/*.rs", "benches/*.rs"].iter().any(|glob| fits(glob, at)))
        .map(|(file, _)| file.to_string())
        .collect();
    let mut named: Vec<&Value> = vec![&manifest["lib"]];
    for kind in ["bin", "test", "example", "bench"] {
        named.extend(manifest[kind].as_array().into_iter().flatten());
    }
    let paths = named.into_iter().filter_map(|table| table["path"].as_str()).chain(manifest["package"]["build"].as_str());
    found.extend(paths.map(|path| plain(&Path::new(folder).join(path)).to_string_lossy().into_owned()));
    found
}

/// The name of a file, and the name without its ending.
fn names(file: &str) -> [&str; 2] {
    let name = file.rsplit('/').next().unwrap_or(file);
    [name, name.rsplit_once('.').map_or(name, |(stem, _)| stem)]
}

/// Every file that is compiled from one of `starts`; read by some threads, for it is the text of the whole tree.
fn reached(root: &Path, starts: &[String]) -> Result<BTreeSet<PathBuf>, String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let some = || {
        let mut found = Vec::new();
        while let Some(start) = starts.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            found.extend(graph::files_of(&root.join(start))?.iter().map(|file| plain(file)));
        }
        Ok::<_, String>(found)
    };
    std::thread::scope(|threads| {
        let all: Vec<_> = (0..4).map(|_| threads.spawn(some)).collect();
        all.into_iter().try_fold(BTreeSet::new(), |mut sum, one| {
            sum.extend(one.join().map_err(|_| "reading the sources failed".to_string())??);
            Ok(sum)
        })
    })
}

/// What is wrong with the files of the tree at `root`, of which `files` are all, relative to it.
pub fn problems(root: &Path, files: &[String]) -> Result<Vec<String>, String> {
    let table = Table::read(root)?;
    let read = |file: &str| std::fs::read_to_string(root.join(file)).map_err(|e| format!("{file}: {e}"));
    let mut wrong = Vec::new();
    let workspace = toml::parse(&read("Cargo.toml")?).map_err(|e| format!("Cargo.toml: {e}"))?;
    let members: Vec<&str> = workspace["workspace"]["members"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if workspace["workspace"]["resolver"] != "2" {
        wrong.push("Cargo.toml: the resolver of the workspace must be \"2\": the older one gives the program the features of its test tools".to_string());
    }
    let mut starts = Vec::new();
    for manifest in files.iter().filter(|file| file.ends_with("/Cargo.toml")) {
        let folder = manifest.trim_end_matches("/Cargo.toml");
        if !members.iter().any(|member| fits(member, folder)) {
            wrong.push(format!("{manifest}: the package is no member of the workspace, so nothing builds or tests it"));
        }
        let said = toml::parse(&read(manifest)?).map_err(|e| format!("{manifest}: {e}"))?;
        starts.extend(roots(files, folder, &said));
    }
    let reached = reached(root, &starts)?;
    let data: Vec<&String> = files.iter().filter(|file| !file.ends_with(".rs") && !file.ends_with("/Cargo.toml") && !OWN.contains(&file.as_str())).collect();
    let wanted: BTreeSet<&str> = data.iter().flat_map(|file| names(file)).collect();
    // what the files that name others say of a file: its name, or the name without the ending as a text of its own
    let mut named: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    let naming = |file: &str| file != TABLE && Path::new(file).extension().and_then(|e| e.to_str()).is_some_and(|e| NAMING.contains(&e));
    for file in files.iter().filter(|file| naming(file)) {
        let text = String::from_utf8_lossy(&std::fs::read(root.join(file)).unwrap_or_default()).into_owned();
        let mut before = ' ';
        for word in text.split_inclusive(|c: char| !(c.is_alphanumeric() || "_-.".contains(c))) {
            let after = word.chars().last().unwrap_or(' ');
            let word = word.trim_end_matches(after);
            let name = word.trim_end_matches('.');
            if (word.contains('.') || (before == '"' && after == '"')) && wanted.contains(name) {
                named.entry(name.to_string()).or_default().insert(file);
            }
            before = after;
        }
    }
    let mut used = BTreeSet::new();
    for file in files {
        let entry = table.apart.iter().position(|(glob, _)| fits(glob, file));
        used.extend(entry);
        if entry.is_some() || OWN.contains(&file.as_str()) || file.ends_with("/Cargo.toml") {
            continue;
        }
        if file.ends_with(".rs") {
            if !reached.contains(&plain(&root.join(file))) {
                wrong.push(format!("{file}: no crate declares it, so it is never compiled and a test in it never runs"));
            }
            continue;
        }
        if !names(file).iter().any(|word| named.get(*word).is_some_and(|by| by.iter().any(|by| by != file))) {
            wrong.push(format!("{file}: no source, manifest or script names it; read it in a test, or say in {TABLE} why there is none"));
        }
    }
    wrong.extend(table.apart.iter().enumerate().filter(|(at, _)| !used.contains(at)).map(|(_, (glob, _))| format!("{TABLE}: {glob} is there for no file any more")));
    wrong.extend(table.release.iter().filter(|glob| !files.iter().any(|file| fits(glob, file))).map(|glob| format!("{TABLE}: {glob}, a file of the release, is not in the tree")));
    Ok(wrong)
}

/// The files of the tree as git has them, with those it does not have yet; one that was removed is none.
pub fn of_the_tree(root: &Path) -> Result<Vec<String>, String> {
    let said = crate::stage::git(root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).ok_or("git does not name the files of this tree")?;
    let mut files: Vec<String> = said.split('\0').filter(|file| !file.is_empty() && root.join(file).is_file()).map(str::to_string).collect();
    files.sort();
    files.dedup();
    Ok(files)
}
