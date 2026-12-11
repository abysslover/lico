//! `lico records chats [claude|codex]` (`M25-P34`) counts the cards of the Chats list. `lico records check [claude|codex|agy] [--versions]` (`M25-P20`, step 7): every conversation of this machine read through the adapters, and **counts only** printed: how many were read,
//! how many hold nothing that was said, how many were refused by name (a version or a layout that was not measured, a compressed record) and how many failed. No text of a conversation, no
//! path and no id is printed. It is the proof that the lists of `lico_records::versions` are the measured ones and the way to extend them: a version that is not in the list is shown with the number of
//! conversations that carry it, and the run is the full read of every line that the survey (`doc/provider_records_survey.md`, the first and last lines of a sample) was not.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lico_records::{read, Found, Refusal, PROGRAMS};
use lico_util::shape::valid_provider_session;

/// What each kind of conversation is read for in a check: the newest of what was said is kept in a small memory, but every line is read (the gate is on every line); an agy store is read
/// to its last page, so that every step of a saying is looked at.
const KEEP: usize = 1 << 20;
const KEEP_AGY: usize = 64 << 20;
/// The most conversations of one program that a check lists.
const MAX_LISTED: usize = 200_000;

/// The homes the programs keep their files in.
#[derive(Debug, Clone, Default)]
pub struct Homes {
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
    pub agy: Option<PathBuf>,
}

impl Homes {
    fn of(&self, program: &str) -> Option<&Path> {
        match program {
            "claude" => self.claude.as_deref(),
            "codex" => self.codex.as_deref(),
            _ => self.agy.as_deref(),
        }
    }
}

/// The homes the host itself gives the programs: `CLAUDE_CONFIG_DIR` else `$HOME/.claude`, `CODEX_HOME` else `$HOME/.codex`, and `$HOME` for agy (which keeps `.gemini` below it).
pub fn default_homes() -> Homes {
    let absolute = |p: PathBuf| p.is_absolute().then_some(p);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    Homes {
        claude: std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(".claude"))).and_then(absolute),
        codex: std::env::var_os("CODEX_HOME").map(PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(".codex"))).and_then(absolute),
        agy: home.and_then(absolute),
    }
}

fn real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

/// The id of a Codex record from its file name: the last 36 characters of `rollout-<time>-<id>`, else the whole stem.
fn codex_id(stem: &str) -> Option<String> {
    if let Some(rest) = stem.strip_prefix("rollout-") {
        if rest.len() > 36 && rest.is_char_boundary(rest.len() - 36) {
            let tail = &rest[rest.len() - 36..];
            if tail.as_bytes().get(8) == Some(&b'-') && valid_provider_session(tail) {
                return Some(tail.to_string());
            }
        }
    }
    valid_provider_session(stem).then(|| stem.to_string())
}

fn walk_codex(dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > 5 || out.len() >= MAX_LISTED || !real_dir(dir) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if meta.file_type().is_dir() {
            walk_codex(&path, depth + 1, out);
        } else if meta.file_type().is_file() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if let Some(id) = name.strip_suffix(".jsonl.zst").or_else(|| name.strip_suffix(".jsonl")).and_then(codex_id) {
                out.push(id);
            }
        }
    }
}

/// The ids of the conversations of `program` under `home`, sorted (a name that is not an id is not listed).
pub fn list(program: &str, home: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    match program {
        "claude" => {
            for project in std::fs::read_dir(kept_in(program, home)).into_iter().flatten().flatten() {
                if !real_dir(&project.path()) {
                    continue;
                }
                for file in std::fs::read_dir(project.path()).into_iter().flatten().flatten() {
                    let is_file = std::fs::symlink_metadata(file.path()).is_ok_and(|m| m.file_type().is_file());
                    let name = file.file_name();
                    if let (true, Some(id)) = (is_file, name.to_str().and_then(|n| n.strip_suffix(".jsonl"))) {
                        if valid_provider_session(id) && ids.len() < MAX_LISTED {
                            ids.push(id.to_string());
                        }
                    }
                }
            }
        }
        "codex" => walk_codex(&kept_in(program, home), 0, &mut ids),
        _ => {
            for file in std::fs::read_dir(kept_in(program, home)).into_iter().flatten().flatten() {
                if let Some(id) = file.file_name().to_str().and_then(|n| n.strip_suffix(".db")) {
                    if valid_provider_session(id) && ids.len() < MAX_LISTED {
                        ids.push(id.to_string());
                    }
                }
            }
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

/// What the check of one program counted.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub program: &'static str,
    pub listed: usize,
    pub read: usize,
    pub empty: usize,
    /// Refused by name, by what the refusal says (`Codex 0.173.0 was not measured`).
    pub refused: BTreeMap<String, usize>,
    /// Failed: not found, more than one file, unreadable, too large, busy.
    pub failed: BTreeMap<&'static str, usize>,
    /// The versions of the conversations that were read, one count for each conversation that carries it.
    pub versions: BTreeMap<String, usize>,
    pub older_left_out: usize,
    pub lines_skipped: u64,
}

impl Tally {
    fn add(&mut self, outcome: Result<Found, Refusal>) {
        match outcome {
            Ok(found) => {
                self.read += 1;
                self.older_left_out += usize::from(found.left_out > 0);
                self.lines_skipped += found.skipped;
                for version in found.versions {
                    *self.versions.entry(version).or_insert(0) += 1;
                }
            }
            Err(Refusal::Empty) => self.empty += 1,
            Err(refusal @ (Refusal::UnknownVersion { .. } | Refusal::Layout { .. } | Refusal::Compressed)) => *self.refused.entry(refusal.words()).or_insert(0) += 1,
            Err(other) => *self.failed.entry(other.code()).or_insert(0) += 1,
        }
    }
}

/// The folder the conversations of `program` are kept in, below its home.
fn kept_in(program: &str, home: &Path) -> PathBuf {
    match program {
        "claude" => home.join("projects"),
        "codex" => home.join("sessions"),
        _ => home.join(".gemini").join("antigravity-cli").join("conversations"),
    }
}

/// Read every conversation of `program` under `home`. A folder that is a link (as the profile of a session may have for `projects`) is not followed, as the readers do not follow it: it is
/// counted as one failure by name and nothing is listed, so that no conversation is listed that the readers would refuse as not found.
pub fn check(program: &'static str, home: &Path) -> Tally {
    let folder = kept_in(program, home);
    if std::fs::symlink_metadata(&folder).is_ok() && !real_dir(&folder) {
        return Tally { program, failed: BTreeMap::from([("folder_is_a_link", 1)]), ..Tally::default() };
    }
    let ids = list(program, home);
    let mut tally = Tally { program, listed: ids.len(), ..Tally::default() };
    for id in ids {
        tally.add(read(program, home, &id, if program == "agy" { KEEP_AGY } else { KEEP }));
    }
    tally
}

/// The tallies as the lines that are printed: counts and the names of versions only.
pub fn render(tallies: &[Tally], versions: bool) -> String {
    let mut out = String::new();
    for t in tallies {
        let failed: usize = t.failed.values().sum();
        let refused: usize = t.refused.values().sum();
        out += &format!("{}: {} conversations: read {}, nothing said {}, refused by name {}, failed {}\n", t.program, t.listed, t.read, t.empty, refused, failed);
        for (words, n) in &t.refused {
            out += &format!("  refused: {words}: {n}\n");
        }
        for (code, n) in &t.failed {
            out += &format!("  failed: {code}: {n}\n");
        }
        if t.older_left_out > 0 || t.lines_skipped > 0 {
            out += &format!("  older sayings left out of the bound in {} conversations; lines that did not parse or were too long: {}\n", t.older_left_out, t.lines_skipped);
        }
        if versions && !t.versions.is_empty() {
            out += &format!("  versions read: {}\n", t.versions.iter().map(|(v, n)| format!("{v} {n}")).collect::<Vec<_>>().join(", "));
        }
    }
    out
}

const USAGE: &str = "usage: lico records check [claude|codex|agy] [--versions]\n  read every conversation of this machine through the adapters of the programs' own records and print counts only (how many were read, refused by name, failed;\n  --versions: how many conversations carry each version)\n       lico records chats [claude|codex]\n  count the cards the Chats list shows of each home, and say how long its first listing took (nothing is written; counts and a time only)\n";

/// `lico records chats [claude|codex]` (`M25-P34`): the Chats list of each home, counted by the index the window reads (the first listing opens the head of every record), so that its cards can
/// be set against the conversations of `check`. A record of a sub-agent is a record of the home and no card. Counts and a time only: no text, no path, no id.
fn chats_run(args: &[&str], homes: &Homes, out: &mut dyn std::io::Write) -> i32 {
    let programs: Vec<&'static str> = match args {
        [] => vec!["claude", "codex"],
        ["claude"] => vec!["claude"],
        ["codex"] => vec!["codex"],
        _ => {
            eprint!("{USAGE}");
            return 1;
        }
    };
    for program in programs {
        let Some(home) = homes.of(program) else { continue };
        let started = std::time::Instant::now();
        let Some((cards, others, left_out)) = crate::chats::list_size(program, home) else { continue };
        let took = started.elapsed().as_secs_f64();
        let _ = writeln!(out, "{program}: Chats list: {cards} cards, {others} records of sub-agents (no card), older left out: {}; first listing {took:.1} s", if left_out { "yes" } else { "no" });
    }
    0
}

/// `lico records ...`: the exit code (0 when every conversation was read or holds nothing, 1 for a usage error, 3 when any was refused by name or failed).
pub fn run(args: &[String]) -> i32 {
    run_in(args, &default_homes(), &mut std::io::stdout())
}

pub(super) fn run_in(args: &[String], homes: &Homes, out: &mut dyn std::io::Write) -> i32 {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Some((&"chats", rest)) = words.split_first() {
        return chats_run(rest, homes, out);
    }
    let (programs, versions): (Vec<&'static str>, bool) = match words.as_slice() {
        ["check"] => (PROGRAMS.to_vec(), false),
        ["check", "--versions"] => (PROGRAMS.to_vec(), true),
        ["check", program] | ["check", program, "--versions"] if PROGRAMS.contains(program) => (vec![PROGRAMS.into_iter().find(|p| p == program).unwrap_or("claude")], words.len() == 3),
        _ => {
            eprint!("{USAGE}");
            return 1;
        }
    };
    let tallies: Vec<Tally> = programs.into_iter().filter_map(|program| homes.of(program).map(|home| check(program, home))).collect();
    let _ = out.write_all(render(&tallies, versions).as_bytes());
    i32::from(tallies.iter().any(|t| !t.refused.is_empty() || !t.failed.is_empty())) * 3
}
