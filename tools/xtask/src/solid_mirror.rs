//! The copies of the tree in which the measure of `solid.rs` makes its changes. A copy is by content: a file whose source and whose copy are as they were left is not
//! read again.

use crate::sha256;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

/// What a copy of the tree holds: the sources, and what they read from outside their folders.
const COPIED: [&str; 9] = ["components/", "src/host/", "tools/", "tests/components/", "tests/host/", "tests/tools/", "tests/fixtures/", "tests/stage/", "spec/"];
const COPIED_FILES: [&str; 3] = ["Cargo.toml", "Cargo.lock", "LICENSE"];

/// A call of git. What a hook of git tells of the tree it runs for is taken away: `root` is asked, whoever asks.
pub fn asking_git(root: &Path, args: &[&str]) -> Command {
    let mut run = Command::new("git");
    run.arg("-C").arg(root).args(args);
    for of_a_hook in ["GIT_INDEX_FILE", "GIT_DIR", "GIT_WORK_TREE", "GIT_PREFIX"] {
        run.env_remove(of_a_hook);
    }
    run
}

/// What git says, or none when it refuses.
pub fn git(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let mut run = asking_git(root, args);
    run.stdin(std::process::Stdio::null()).output().ok().filter(|done| done.status.success()).map(|done| done.stdout)
}

fn names(said: &[u8]) -> impl Iterator<Item = String> + '_ {
    said.split(|b| *b == 0).filter(|name| !name.is_empty()).map(|name| String::from_utf8_lossy(name).into_owned())
}

/// The files a copy of the tree holds: tracked, or new and not ignored.
pub fn listed(root: &Path) -> Result<Vec<String>, String> {
    let said = git(root, &["ls-files", "-z", "-co", "--exclude-standard"]).ok_or_else(|| format!("{}: git does not say which files it holds", root.display()))?;
    let copied = |name: &String| (COPIED.iter().any(|top| name.starts_with(top)) || COPIED_FILES.contains(&name.as_str())) && root.join(name).is_file();
    Ok(names(&said).filter(copied).collect())
}

/// {name: `git:` and the hash of the blob} of the files that are as the index holds them; nothing outside a repository.
fn of_the_index(root: &Path, listed: &[String]) -> BTreeMap<String, String> {
    if !root.join(".git").exists() {
        return BTreeMap::new();
    }
    let (Some(index), Some(changed)) = (git(root, &["ls-files", "-v", "-s", "-z"]), git(root, &["diff-files", "--name-only", "-z"])) else { return BTreeMap::new() };
    let (wanted, changed): (BTreeSet<&str>, BTreeSet<String>) = (listed.iter().map(String::as_str).collect(), names(&changed).collect());
    names(&index)
        .filter_map(|entry| {
            let (about, name) = entry.split_once('\t')?;
            let [_, mode, blob, _] = about.split_whitespace().collect::<Vec<_>>()[..] else { return None };
            let as_held = about.starts_with("H ") && about.ends_with(" 0") && matches!(mode, "100644" | "100755") && wanted.contains(name) && !changed.contains(name);
            as_held.then(|| (name.to_string(), format!("git:{blob}")))
        })
        .collect()
}

/// {name: what tells the content of the file from another}.
pub fn digests(root: &Path, listed: &[String]) -> BTreeMap<String, String> {
    let mut known = of_the_index(root, listed);
    for name in listed {
        known.entry(name.clone()).or_insert_with(|| sha256::file_hex(&root.join(name)).unwrap_or_else(|_| "absent".to_string()));
    }
    known
}

/// Reads each file of the tree once, for however many copies.
pub struct Reader {
    root: PathBuf,
    read: Mutex<HashMap<String, Arc<Vec<u8>>>>,
}

impl Reader {
    pub fn new(root: &Path) -> Self {
        Reader { root: root.to_path_buf(), read: Mutex::default() }
    }

    fn get(&self, name: &str) -> Result<Arc<Vec<u8>>, String> {
        let mut read = self.read.lock().map_err(|e| e.to_string())?;
        if let Some(held) = read.get(name) {
            return Ok(held.clone());
        }
        let held = Arc::new(fs::read(self.root.join(name)).map_err(|e| format!("{name}: {e}"))?);
        read.insert(name.to_string(), held.clone());
        Ok(held)
    }

    /// The files that were read.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.read.lock().map(|read| read.keys().cloned().collect()).unwrap_or_default();
        names.sort();
        names
    }
}

fn state_file(tree: &Path) -> PathBuf {
    PathBuf::from(format!("{}.mirror.json", tree.display()))
}

fn state(file: &Path) -> Option<Map<String, Value>> {
    let got: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    (got["format"] == 1).then(|| got["files"].as_object().cloned())?
}

fn entry(digest: &str, about: &fs::Metadata) -> Value {
    json!([digest, about.size(), about.mtime() * 1_000_000_000 + about.mtime_nsec()])
}

fn take_away_others(tree: &Path, at: &Path, wanted: &BTreeSet<&str>) -> std::io::Result<()> {
    for found in fs::read_dir(at)? {
        let found = found?;
        let path = found.path();
        if found.file_type()?.is_dir() {
            take_away_others(tree, &path, wanted)?;
        } else if path.strip_prefix(tree).ok().and_then(Path::to_str).map_or(true, |name| !wanted.contains(name)) {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Makes `tree` hold exactly the `listed` files of the root of `reader`. A copy that has the digest, the size and the time it was written with is not looked into.
pub fn mirror(tree: &Path, listed: &[String], digests: &BTreeMap<String, String>, reader: &Reader) -> Result<(), String> {
    let at = |path: &Path| { let path = path.display().to_string(); move |e: std::io::Error| format!("{path}: {e}") };
    let (file, wanted) = (state_file(tree), listed.iter().map(String::as_str).collect::<BTreeSet<_>>());
    let was = state(&file);
    fs::create_dir_all(tree).map_err(at(tree))?;
    take_away_others(tree, tree, &wanted).map_err(at(tree))?;
    let mut now = Map::new();
    for name in listed {
        let (digest, copy) = (digests.get(name).map_or("absent", String::as_str), tree.join(name));
        let there = fs::symlink_metadata(&copy).ok();
        if let Some(about) = there.as_ref().filter(|about| about.is_file()) {
            let as_left = entry(digest, about);
            if was.as_ref().and_then(|was| was.get(name)) == Some(&as_left) {
                now.insert(name.clone(), as_left);
                continue;
            }
        }
        if there.is_some_and(|about| about.is_symlink()) {
            fs::remove_file(&copy).map_err(at(&copy))?;
        }
        let held = reader.get(name)?;
        fs::create_dir_all(copy.parent().unwrap_or(tree)).map_err(at(&copy))?;
        fs::write(&copy, held.as_slice()).map_err(at(&copy))?;
        now.insert(name.clone(), entry(digest, &fs::symlink_metadata(&copy).map_err(at(&copy))?));
    }
    if was.as_ref() != Some(&now) {
        let part = PathBuf::from(format!("{}.{}.part", file.display(), std::process::id()));
        fs::write(&part, json!({"format": 1, "files": now}).to_string()).and_then(|_| fs::rename(&part, &file)).map_err(at(&file))?;
    }
    Ok(())
}
