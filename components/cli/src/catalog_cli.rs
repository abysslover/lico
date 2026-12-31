//! `lico catalog list|find <keyword...> [--json]`: ultra-lightweight, read-only local catalog.
//!
//! Reads on demand with zero background daemon and zero idle memory:
//! 1. Lico's registered projects from `<state_dir>/projects.json` (`$XDG_STATE_HOME/lico` or
//!    `$HOME/.local/state/lico`).
//! 2. Optional owner-configured local scan roots from `$XDG_CONFIG_HOME/lico/catalog_roots.txt`
//!    (or `$HOME/.config/lico/catalog_roots.txt`), one absolute directory path per line.
//!    Performs a bounded depth `1..=2` directory scan skipping symlinks, hidden dot-directories,
//!    `node_modules`, `target`, and unreadable directories, capped at `MAX_ENTRIES`.

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Help text printed for `lico catalog -h` / `--help` / `help`.
pub const USAGE: &str = "usage: lico catalog list [--json]\n       lico catalog find <keyword...> [--json]";

const MAX_ROOTS_FILE_BYTES: u64 = 8 * 1024;
const MAX_PROJECTS_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_ROOTS: usize = 32;
pub const MAX_ENTRIES: usize = 512;
const SKIP_DIR_NAMES: &[&str] = &["node_modules", "target"];

/// One catalog entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: &'static str,
    pub name: String,
    pub path: String,
    pub tags: Vec<String>,
}

impl Entry {
    fn to_json(&self) -> Value {
        json!({
            "kind": self.kind,
            "name": self.name,
            "path": self.path,
        })
    }

    fn matches_all(&self, keywords: &[String]) -> bool {
        let kind_l = self.kind.to_lowercase();
        let name_l = self.name.to_lowercase();
        let path_l = self.path.to_lowercase();
        let tags_l: Vec<String> = self.tags.iter().map(|t| t.to_lowercase()).collect();
        keywords.iter().all(|kw| {
            kind_l.contains(kw.as_str())
                || name_l.contains(kw.as_str())
                || path_l.contains(kw.as_str())
                || tags_l.iter().any(|t| t.contains(kw.as_str()))
        })
    }
}

fn sanitize(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).collect()
}

fn basename_of(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(sanitize)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| sanitize(&path.to_string_lossy()))
}

fn env_abs_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn owner_home() -> Option<PathBuf> {
    env_abs_dir("HOME").map(|h| crate::skill_cli::person_home(&h))
}

/// Default Lico state directory (`$XDG_STATE_HOME/lico` or `$HOME/.local/state/lico`).
pub fn default_state_dir() -> Option<PathBuf> {
    env_abs_dir("XDG_STATE_HOME")
        .or_else(|| owner_home().map(|h| h.join(".local").join("state")))
        .map(|base| base.join("lico"))
}

/// Default path to the owner-configured scan roots file
/// (`$XDG_CONFIG_HOME/lico/catalog_roots.txt` or `$HOME/.config/lico/catalog_roots.txt`).
pub fn default_roots_file() -> Option<PathBuf> {
    env_abs_dir("XDG_CONFIG_HOME")
        .or_else(|| owner_home().map(|h| h.join(".config")))
        .map(|base| base.join("lico").join("catalog_roots.txt"))
}

/// Read registered projects from `<state_dir>/projects.json` (read-only, refuses symlinks).
pub fn read_projects(state_dir: &Path) -> Vec<Entry> {
    let path = state_dir.join("projects.json");
    let Ok(meta) = std::fs::symlink_metadata(&path) else {
        return Vec::new();
    };
    if !meta.file_type().is_file() || meta.len() > MAX_PROJECTS_FILE_BYTES {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(list) = value.get("projects").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in list {
        if out.len() >= MAX_ENTRIES {
            break;
        }
        let Some(raw_dir) = item.get("dir").and_then(Value::as_str) else {
            continue;
        };
        let dir = sanitize(raw_dir);
        if dir.is_empty() {
            continue;
        }
        let name = basename_of(Path::new(&dir));
        let mut tags = Vec::new();
        if let Some(id) = item.get("project").and_then(Value::as_str) {
            let clean_id = sanitize(id);
            if !clean_id.is_empty() {
                tags.push(clean_id);
            }
        }
        out.push(Entry { kind: "project", name, path: dir, tags });
    }
    out
}

/// Parse owner-configured absolute directory roots from `catalog_roots.txt`.
/// Refuses symlink files, non-regular files, and files over 8 KiB.
/// Ignores blank lines, `#` comments, non-absolute paths, and lines containing control chars.
pub fn read_roots(path: &Path) -> Vec<PathBuf> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Vec::new();
    };
    if !meta.file_type().is_file() || meta.len() > MAX_ROOTS_FILE_BYTES {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut roots = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line).trim();
        if line.is_empty() || line.starts_with('#') || line.chars().any(char::is_control) {
            continue;
        }
        let candidate = Path::new(line);
        if !candidate.is_absolute() {
            continue;
        }
        if seen.insert(line.to_string()) {
            roots.push(candidate.to_path_buf());
            if roots.len() >= MAX_ROOTS {
                break;
            }
        }
    }
    roots
}

fn should_skip_dir_name(name: &str) -> bool {
    name.is_empty() || name.starts_with('.') || SKIP_DIR_NAMES.contains(&name)
}

fn child_dirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() || !ft.is_dir() {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if should_skip_dir_name(&name) {
            continue;
        }
        dirs.push((name, entry.path()));
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    dirs
}

fn is_git_repo(dir: &Path) -> bool {
    dir.join(".git").symlink_metadata().is_ok()
}

/// Collect catalog entries from `state_dir/projects.json` and bounded depth `1..=2` scans of
/// `roots`, deduplicated by path and capped at `MAX_ENTRIES`.
pub fn collect(state_dir: Option<&Path>, roots: &[PathBuf]) -> Vec<Entry> {
    let mut seen_paths = BTreeSet::new();
    let mut out = Vec::new();

    if let Some(dir) = state_dir {
        for entry in read_projects(dir) {
            if out.len() >= MAX_ENTRIES {
                return out;
            }
            if seen_paths.insert(entry.path.clone()) {
                out.push(entry);
            }
        }
    }

    for root in roots {
        if out.len() >= MAX_ENTRIES {
            break;
        }
        let Ok(meta) = std::fs::symlink_metadata(root) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            continue;
        }
        let root_tag = basename_of(root);
        for (name1, path1) in child_dirs(root) {
            if out.len() >= MAX_ENTRIES {
                return out;
            }
            let repo1 = is_git_repo(&path1);
            let clean_path1 = sanitize(&path1.to_string_lossy());
            let clean_name1 = sanitize(&name1);
            if !clean_path1.is_empty() && seen_paths.insert(clean_path1.clone()) {
                let tags = if root_tag.is_empty() { Vec::new() } else { vec![root_tag.clone()] };
                out.push(Entry {
                    kind: if repo1 { "repo" } else { "dir" },
                    name: clean_name1.clone(),
                    path: clean_path1,
                    tags,
                });
            }
            if repo1 {
                continue;
            }
            for (name2, path2) in child_dirs(&path1) {
                if out.len() >= MAX_ENTRIES {
                    return out;
                }
                let clean_path2 = sanitize(&path2.to_string_lossy());
                if clean_path2.is_empty() || !seen_paths.insert(clean_path2.clone()) {
                    continue;
                }
                let mut tags = Vec::new();
                if !root_tag.is_empty() {
                    tags.push(root_tag.clone());
                }
                if !clean_name1.is_empty() {
                    tags.push(clean_name1.clone());
                }
                out.push(Entry {
                    kind: if is_git_repo(&path2) { "repo" } else { "dir" },
                    name: sanitize(&name2),
                    path: clean_path2,
                    tags,
                });
            }
        }
    }
    out
}

/// Filter entries by case-insensitive AND match across `name`, `kind`, `path`, and `tags`.
pub fn filter_entries(entries: Vec<Entry>, keywords: &[String]) -> Vec<Entry> {
    let lowered: Vec<String> = keywords.iter().map(|k| k.to_lowercase()).collect();
    entries.into_iter().filter(|e| e.matches_all(&lowered)).collect()
}

/// Format entries as plain text lines or a JSON array of `{ "kind", "name", "path" }`.
pub fn format_entries(entries: &[Entry], json_out: bool, query: Option<&[String]>) -> String {
    if json_out {
        let arr: Vec<Value> = entries.iter().map(Entry::to_json).collect();
        return format!("{}\n", Value::Array(arr));
    }
    if entries.is_empty() {
        return match query {
            Some(kws) => {
                let clean = sanitize(&kws.join(" "));
                format!("No catalog matches for \"{clean}\".\n")
            }
            None => "No catalog entries yet. Open a project in Lico or add absolute paths (one per line) to ~/.config/lico/catalog_roots.txt.\n".to_string(),
        };
    }
    let mut out = String::new();
    for e in entries {
        out.push_str(&format!("{}  {}  {}\n", e.kind, e.name, e.path));
    }
    out
}

/// Parsed `lico catalog` arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    List { json: bool },
    Find { keywords: Vec<String>, json: bool },
}

/// Parse arguments after `lico catalog`.
pub fn parse(args: &[&str]) -> Result<Command, &'static str> {
    let (sub, rest) = args.split_first().ok_or("usage")?;
    if matches!(*sub, "-h" | "--help" | "help") {
        return Ok(Command::Help);
    }
    let mut json = false;
    let mut keywords = Vec::new();
    for arg in rest {
        match *arg {
            "--json" => json = true,
            "-h" | "--help" => return Ok(Command::Help),
            flag if flag.starts_with('-') => return Err("usage"),
            word => keywords.push(word.to_string()),
        }
    }
    match *sub {
        "list" if keywords.is_empty() => Ok(Command::List { json }),
        "find" => {
            let kws: Vec<String> = keywords.into_iter().map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect();
            if kws.is_empty() {
                Err("usage")
            } else {
                Ok(Command::Find { keywords: kws, json })
            }
        }
        _ => Err("usage"),
    }
}

/// Execute `lico catalog` with explicit state directory and roots file.
pub fn answer(args: &[&str], state_dir: Option<&Path>, roots_file: Option<&Path>) -> Result<(String, i32), &'static str> {
    let cmd = parse(args)?;
    match cmd {
        Command::Help => Ok((format!("{USAGE}\n"), 0)),
        Command::List { json } => {
            let roots = roots_file.map(read_roots).unwrap_or_default();
            let entries = collect(state_dir, &roots);
            Ok((format_entries(&entries, json, None), 0))
        }
        Command::Find { keywords, json } => {
            let roots = roots_file.map(read_roots).unwrap_or_default();
            let entries = filter_entries(collect(state_dir, &roots), &keywords);
            Ok((format_entries(&entries, json, Some(&keywords)), 0))
        }
    }
}

/// CLI entrypoint for `lico catalog ...` (no host socket needed).
pub fn run(args: &[&str]) -> i32 {
    let state = default_state_dir();
    let roots = default_roots_file();
    match answer(args, state.as_deref(), roots.as_deref()) {
        Ok((text, code)) => {
            print!("{text}");
            code
        }
        Err(_) => {
            eprintln!("{USAGE}");
            1
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/components/cli/unit/catalog_cli__tests.rs"]
mod tests;
