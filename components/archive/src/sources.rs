//! Where the programs keep their conversations, and the walk that finds the files to archive (`M25-P29`). Read-only: nothing here writes, and nothing is followed that is a link. Only regular files
//! of the person's own are taken; a folder, a link, a pipe, a file of someone else's, a name that is not text or holds a control character is skipped and counted, never taken.

use std::collections::HashSet;
use lico_os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// One program's folder and what is taken from it.
#[derive(Debug, Clone)]
pub struct Root {
    pub agent: &'static str,
    /// Tells apart two homes of one program that hold different files with the same names (`main`, `orca-<id>`, `acct-<id>`).
    pub label: String,
    pub base: PathBuf,
    /// Folders below `base` that are walked.
    pub dirs: Vec<&'static str>,
    /// Single files directly below `base`.
    pub files: Vec<&'static str>,
}

/// A file to archive.
#[derive(Debug, Clone)]
pub struct Found {
    pub agent: &'static str,
    /// `<label>/<path below the program's folder>`.
    pub path: String,
    pub abs: PathBuf,
    pub size: u64,
    pub mtime_ns: i64,
    pub dev: u64,
    pub ino: u64,
}

/// What the walk left out, by reason.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Skipped {
    pub links: usize,
    pub other: usize,
    pub odd_names: usize,
    pub duplicates: usize,
    pub too_deep: usize,
    pub unreadable: usize,
    pub foreign: usize,
    pub too_big: usize,
    /// The walk stopped at the most entries it takes in one pass.
    pub over_limit: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_entries: usize,
    pub max_depth: usize,
    pub max_file: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { max_entries: 2_000_000, max_depth: 12, max_file: 256 << 30 }
    }
}

fn root(agent: &'static str, label: &str, base: PathBuf, dirs: &[&'static str], files: &[&'static str]) -> Root {
    Root { agent, label: label.to_string(), base, dirs: dirs.to_vec(), files: files.to_vec() }
}

/// The names of the folders directly in `dir`, sorted (a folder that is a link is not one).
pub(crate) fn subfolders(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
        .collect();
    out.sort();
    out
}

/// Every place of the person's home where a program keeps conversations: the programs' own folders, the Orca profile homes of Claude, and the homes Lico made for its own accounts.
pub fn roots(home: &Path) -> Vec<Root> {
    let mut roots = vec![
        root("claude", "main", home.join(".claude"), &["projects"], &["history.jsonl"]),
        root("codex", "main", home.join(".codex"), &["sessions", "archived_sessions"], &["history.jsonl"]),
        root("agy", "main", home.join(".gemini").join("antigravity-cli"), &["conversations"], &["history.jsonl"]),
    ];
    for (id, path) in subfolders(&home.join(".config").join("orca").join("claude-profiles")) {
        let short: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
        roots.push(root("claude", &format!("orca-{short}"), path.join("home"), &["projects"], &["history.jsonl"]));
    }
    let state = home.join(".local").join("state").join("lico");
    for (id, path) in subfolders(&state.join("accounts")) {
        let label = format!("acct-{id}");
        roots.push(root("claude", &label, path.join("claude"), &["projects"], &[]));
        roots.push(root("codex", &label, path.join("codex"), &["sessions", "archived_sessions"], &["history.jsonl"]));
        roots.push(root("agy", &label, path.join("home").join(".gemini").join("antigravity-cli"), &["conversations"], &["history.jsonl"]));
    }
    roots.push(root("lico", "main", state, &["lico-log", "lico-log.times", "lico-log.agy", "registry"], &[]));
    roots
}

/// Whether a file of this agent in this folder is one that is taken: every file of a program's conversation folder, but of the folder of agy only the stores and their write-ahead logs.
fn wanted(agent: &str, dir: &str, name: &str) -> bool {
    !(agent == "agy" && dir == "conversations" && !(name.ends_with(".db") || name.ends_with(".db-wal")))
}

fn text_name(name: std::ffi::OsString) -> Option<String> {
    let name = name.into_string().ok()?;
    (!name.is_empty() && !name.chars().any(char::is_control)).then_some(name)
}

/// The files to archive, with what was left out. A root whose folder is missing contributes nothing, and is reported in the second part (`agent`, `label`) as missing so that a missing disk is
/// never taken for files that went away. `skip` is the archive's own folder (device and inode): it is never walked.
pub fn walk(roots: &[Root], limits: Limits, skip: Option<(u64, u64)>) -> (Vec<Found>, Skipped, Vec<(&'static str, String)>) {
    #[cfg(not(windows))]
    let me = std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(u32::MAX);
    let mut found = Vec::new();
    let mut skipped = Skipped::default();
    let mut missing = Vec::new();
    let mut seen: HashSet<(u64, u64)> = HashSet::new();
    let mut entries = 0usize;
    for root in roots {
        let Ok(base) = lico_os::real_path(&root.base) else {
            missing.push((root.agent, root.label.clone()));
            continue;
        };
        let mut take = |path: &Path, dir: &str, rel: String, skipped: &mut Skipped, found: &mut Vec<Found>| {
            let meta = match std::fs::symlink_metadata(path) {
                Ok(meta) => meta,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return, // a program that keeps no history file, or a file that went between the listing and now
                Err(_) => {
                    skipped.unreadable += 1;
                    return;
                }
            };
            if !meta.file_type().is_file() {
                if meta.file_type().is_symlink() {
                    skipped.links += 1;
                } else {
                    skipped.other += 1;
                }
                return;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !wanted(root.agent, dir, name) {
                return;
            }
            #[cfg(windows)]
            let foreign = !lico_os::path_is_mine(path);
            #[cfg(not(windows))]
            let foreign = meta.uid() != me;
            if foreign {
                skipped.foreign += 1;
                return;
            }
            if meta.len() > limits.max_file {
                skipped.too_big += 1;
                return;
            }
            if !seen.insert((meta.dev(), meta.ino())) {
                skipped.duplicates += 1;
                return;
            }
            found.push(Found { agent: root.agent, path: format!("{}/{}", root.label, rel), abs: path.to_path_buf(), size: meta.len(), mtime_ns: meta.mtime() * 1_000_000_000 + meta.mtime_nsec(), dev: meta.dev(), ino: meta.ino() });
        };
        for name in &root.files {
            take(&base.join(name), "", (*name).to_string(), &mut skipped, &mut found);
        }
        for dir in &root.dirs {
            let top = base.join(dir);
            match std::fs::symlink_metadata(&top) {
                Ok(m) if m.file_type().is_dir() => {}
                Ok(m) => {
                    if m.file_type().is_symlink() {
                        skipped.links += 1;
                    }
                    continue;
                }
                Err(_) => continue,
            }
            let mut stack: Vec<(PathBuf, String, usize)> = vec![(top, (*dir).to_string(), 0)];
            while let Some((path, rel, depth)) = stack.pop() {
                let Ok(read) = std::fs::read_dir(&path) else {
                    skipped.unreadable += 1;
                    continue;
                };
                let mut names: Vec<_> = read.flatten().collect();
                names.sort_by_key(|e| e.file_name());
                for entry in names {
                    entries += 1;
                    if entries > limits.max_entries {
                        skipped.over_limit = true;
                        return (found, skipped, missing);
                    }
                    let Some(name) = text_name(entry.file_name()) else {
                        skipped.odd_names += 1;
                        continue;
                    };
                    let child = entry.path();
                    let child_rel = format!("{rel}/{name}");
                    let meta = match std::fs::symlink_metadata(&child) {
                        Ok(meta) => meta,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue, // gone between the listing and now: nothing to take
                        Err(_) => {
                            skipped.unreadable += 1;
                            continue;
                        }
                    };
                    if meta.file_type().is_dir() {
                        if skip == Some((meta.dev(), meta.ino())) {
                            continue;
                        }
                        if depth + 1 > limits.max_depth {
                            skipped.too_deep += 1;
                        } else {
                            stack.push((child, child_rel, depth + 1));
                        }
                    } else {
                        take(&child, dir, child_rel, &mut skipped, &mut found);
                    }
                }
            }
        }
    }
    (found, skipped, missing)
}
