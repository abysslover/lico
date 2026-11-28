//! One pass of the archive of conversations (`M25-P29`): walk the programs' folders, decide for each file what the archive needs (nothing, a first copy, the bytes it has grown by, a new whole
//! copy), do it, and write what was done in the manifest. The rules that make it safe are in the plan; each is one line below and has a test.
//!
//! - Nothing is ever deleted from the archive, and nothing is ever written to a source.
//! - A file that was written in the last `quiet_secs` is left for the next pass (a half-written line, a half-written page of a database is never taken).
//! - A pair of an `agy` database and its write-ahead log is taken together or not at all, and only if neither changed while it was copied.
//! - A file grown at its end is appended to; anything else is copied whole to `*.part` and put in place by a rename; a source that got smaller keeps the old copy beside it as `*.prev-<time>`.
//! - The oldest files come first: that is the order in which a program's own cleanup would take them.
//! - The disk is never filled: the free space left after a copy stays above `min_free`.

use std::collections::{BTreeMap, HashMap};
use std::fs::{File, OpenOptions};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use super::copy::{self, Pace};
use super::manifest::{self, Entry};
use super::sources::{self, Found, Limits, Root, Skipped};

pub struct Config {
    pub dir: PathBuf,
    /// A file written less than this many seconds ago is left for the next pass.
    pub quiet_secs: i64,
    /// The average speed in bytes a second; 0 is no limit.
    pub rate: u64,
    pub min_free: u64,
    pub now: i64,
    pub dry_run: bool,
    pub free: fn(&Path) -> Option<u64>,
    pub limits: Limits,
}

/// What happened to one program's files in a pass (in a dry run: what would).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Tally {
    pub seen: usize,
    pub seen_bytes: u64,
    pub unchanged: usize,
    pub recent: usize,
    pub copied: usize,
    pub appended: usize,
    pub replaced: usize,
    pub kept_prev: usize,
    pub gone: usize,
    pub changed_during: usize,
    pub failed: usize,
    pub bytes: u64,
}

/// The work a group of files asks for: counted when it is decided on, taken back when it is not done (a source changed while it was copied, or the copy failed).
#[derive(Default)]
struct Work {
    copied: usize,
    appended: usize,
    replaced: usize,
    kept_prev: usize,
    bytes: u64,
}

impl Tally {
    fn add(&mut self, w: &Work) {
        self.copied += w.copied;
        self.appended += w.appended;
        self.replaced += w.replaced;
        self.kept_prev += w.kept_prev;
        self.bytes += w.bytes;
    }

    fn take_back(&mut self, w: &Work) {
        self.copied = self.copied.saturating_sub(w.copied);
        self.appended = self.appended.saturating_sub(w.appended);
        self.replaced = self.replaced.saturating_sub(w.replaced);
        self.kept_prev = self.kept_prev.saturating_sub(w.kept_prev);
        self.bytes = self.bytes.saturating_sub(w.bytes);
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub per_agent: BTreeMap<String, Tally>,
    pub skipped: Skipped,
    pub stopped_for_space: bool,
    /// Another pass holds the lock: nothing was done.
    pub locked: bool,
    pub errors: Vec<String>,
}

enum Act {
    Skip,
    /// A first copy, or a whole new one (`prev`: the old copy is kept beside it because the source got smaller).
    Whole { prev: Option<Entry> },
    Append { from: u64, old: Entry },
}

fn archive_path(dir: &Path, f: &Found) -> PathBuf {
    dir.join(f.agent).join(&f.path)
}

/// What files are taken together: a database and its write-ahead log; every other file is its own group. The agent is part of the key (the three programs each keep a `history.jsonl`).
fn group_key(f: &Found) -> (&'static str, String) {
    match f.path.strip_suffix("-wal") {
        Some(stem) if f.agent == "agy" && stem.ends_with(".db") => (f.agent, stem.to_string()),
        _ => (f.agent, f.path.clone()),
    }
}

/// Whether a file of this name can only have grown at its end (a transcript, a history) and so be appended to; a database is rewritten in place.
fn appendable(path: &str) -> bool {
    !(path.ends_with(".db") || path.ends_with(".db-wal"))
}

fn open_source(f: &Found) -> std::io::Result<File> {
    let file = OpenOptions::new().read(true).custom_flags(crate::provider_record::O_NOFOLLOW | 0o2_000_000).open(&f.abs)?;
    let meta = file.metadata()?;
    if !meta.file_type().is_file() || (meta.dev(), meta.ino()) != (f.dev, f.ino) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "the file is not the one that was found"));
    }
    Ok(file)
}

fn stat_of(f: &Found) -> Option<(u64, i64)> {
    let meta = std::fs::symlink_metadata(&f.abs).ok()?;
    Some((meta.len(), meta.mtime() * 1_000_000_000 + meta.mtime_nsec()))
}

fn ensure_parent(path: &Path) -> std::io::Result<()> {
    match path.parent() {
        Some(parent) => std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent),
        None => Ok(()),
    }
}

/// What the archive needs of this file.
fn decide(dir: &Path, f: &Found, state: Option<&Entry>) -> Act {
    let Some(old) = state else { return Act::Whole { prev: None } };
    let present = std::fs::metadata(archive_path(dir, f)).map(|m| m.is_file() && m.len() == old.size).unwrap_or(false);
    if !present {
        return Act::Whole { prev: None }; // the copy is not there as the manifest says: it is made again, never trusted
    }
    if old.size == f.size && old.mtime_ns == f.mtime_ns {
        return Act::Skip;
    }
    if f.size > old.size && appendable(&f.path) && prefix_is_the_same(dir, f, old) {
        return Act::Append { from: old.size, old: old.clone() };
    }
    Act::Whole { prev: (f.size < old.size).then(|| old.clone()) }
}

/// Whether the first `old.size` bytes of the source are the bytes the archive holds (their fingerprints), and the archive's file is still what the manifest says.
fn prefix_is_the_same(dir: &Path, f: &Found, old: &Entry) -> bool {
    let check = || -> std::io::Result<bool> {
        let mut source = open_source(f)?;
        let mut archived = File::open(archive_path(dir, f))?;
        let mine = copy::fingerprints(&mut source, old.size)?;
        let theirs = copy::fingerprints(&mut archived, old.size)?;
        Ok(mine == theirs && mine == (old.head.clone(), old.tail.clone()))
    };
    check().unwrap_or(false)
}

/// Removes the leftovers `*.part` of a pass that did not end (nothing else is touched, no link is followed).
fn clean_parts(dir: &Path) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            clean_parts(&entry.path());
        } else if kind.is_file() && entry.file_name().to_string_lossy().ends_with(".part") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn entry_for(f: &Found, event: &str, from: u64, sha256: String, head: String, tail: String, now: i64) -> Entry {
    Entry { agent: f.agent.to_string(), path: f.path.clone(), size: f.size, mtime_ns: f.mtime_ns, head, tail, sha256, from, event: event.to_string(), at: now, dev: f.dev, ino: f.ino }
}

/// One pass. `Err` only when the archive's own folder cannot be made or its lock cannot be opened; what goes wrong with one file is counted and written in the report.
pub fn pass(cfg: &Config, roots: &[Root]) -> std::io::Result<Report> {
    let mut report = Report::default();
    let _lock;
    if cfg.dry_run {
        _lock = None;
    } else {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&cfg.dir)?;
        let file = OpenOptions::new().create(true).write(true).truncate(false).mode(0o600).open(cfg.dir.join(".lock"))?;
        if !copy::try_lock(&file) {
            report.locked = true;
            return Ok(report);
        }
        clean_parts(&cfg.dir);
        _lock = Some(file);
    }
    let skip = std::fs::metadata(&cfg.dir).ok().map(|m| (m.dev(), m.ino()));
    let (mut found, skipped, missing) = sources::walk(roots, cfg.limits, skip);
    report.skipped = skipped;
    let mut state = manifest::load(&cfg.dir);
    found.sort_by_key(|f| f.mtime_ns);
    let mut groups: Vec<Vec<Found>> = Vec::new();
    let mut index: HashMap<(&'static str, String), usize> = HashMap::new();
    for f in found.iter().cloned() {
        match index.get(&group_key(&f)) {
            Some(&at) => groups[at].push(f),
            None => {
                index.insert(group_key(&f), groups.len());
                groups.push(vec![f]);
            }
        }
    }
    let mut pace = Pace::new(cfg.rate);
    'groups: for group in &groups {
        let agent = group[0].agent.to_string();
        let tally = report.per_agent.entry(agent).or_default();
        tally.seen += group.len();
        tally.seen_bytes += group.iter().map(|f| f.size).sum::<u64>();
        let newest = group.iter().map(|f| f.mtime_ns).max().unwrap_or(0) / 1_000_000_000;
        if cfg.now - newest < cfg.quiet_secs {
            tally.recent += group.len();
            continue;
        }
        let acts: Vec<Act> = group.iter().map(|f| decide(&cfg.dir, f, state.get(&(f.agent.to_string(), f.path.clone())))).collect();
        let need: u64 = group.iter().zip(&acts).map(|(f, act)| match act { Act::Skip => 0, Act::Whole { .. } => f.size, Act::Append { from, .. } => f.size - from }).sum();
        let mut work = Work::default();
        for (f, act) in group.iter().zip(&acts) {
            match act {
                Act::Skip => tally.unchanged += 1,
                Act::Whole { prev } => {
                    if state.contains_key(&(f.agent.to_string(), f.path.clone())) { work.replaced += 1 } else { work.copied += 1 }
                    work.kept_prev += usize::from(prev.is_some());
                }
                Act::Append { .. } => work.appended += 1,
            }
        }
        work.bytes = need;
        tally.add(&work);
        if need == 0 {
            // a file that is back after it was gone says so
            if !cfg.dry_run {
                let mut back = Vec::new();
                for f in group {
                    if let Some(old) = state.get(&(f.agent.to_string(), f.path.clone())).filter(|e| e.event == "gone") {
                        back.push(Entry { event: "seen".to_string(), at: cfg.now, ..old.clone() });
                    }
                }
                if !back.is_empty() {
                    if let Err(e) = manifest::append(&cfg.dir, &back) {
                        report.errors.push(format!("manifest: {e}"));
                    }
                    for e in back {
                        state.insert((e.agent.clone(), e.path.clone()), e);
                    }
                }
            }
            continue;
        }
        if cfg.dry_run {
            continue;
        }
        if let Some(free) = (cfg.free)(&cfg.dir) {
            if free < need.saturating_add(cfg.min_free) {
                report.stopped_for_space = true;
                break 'groups;
            }
        }
        let tally = report.per_agent.get_mut(group[0].agent).expect("the tally of this agent");
        match stage(cfg, group, &acts, &mut pace) {
            Ok(Some(entries)) => {
                let mut lines = Vec::new();
                for (e, kept) in entries {
                    lines.extend(kept);
                    lines.push(e);
                }
                match manifest::append(&cfg.dir, &lines) {
                    Ok(()) => {
                        for e in lines {
                            state.insert((e.agent.clone(), e.path.clone()), e);
                        }
                    }
                    Err(e) => {
                        report.errors.push(format!("manifest: {e}"));
                        tally.failed += group.len();
                    }
                }
            }
            Ok(None) => {
                // nothing was put in place: the work that was counted at the decision is not work that was done
                tally.take_back(&work);
                tally.changed_during += group.len();
            }
            Err(e) => {
                tally.take_back(&work);
                tally.failed += group.len();
                if report.errors.len() < 20 {
                    report.errors.push(format!("{}: {e}", group[0].path));
                }
            }
        }
    }
    mark_gone(cfg, &found, &missing, &mut state, &mut report);
    Ok(report)
}

/// Copies what the group needs into `*.part` files (or appends), checks that no source changed meanwhile, then puts the copies in place. `Ok(None)` when a source changed (nothing is left behind).
/// Each entry comes with the line of the old copy when it was kept beside the new one.
fn stage(cfg: &Config, group: &[Found], acts: &[Act], pace: &mut Pace) -> std::io::Result<Option<Vec<(Entry, Option<Entry>)>>> {
    let mut staged: Vec<(usize, PathBuf, String)> = Vec::new(); // (member, the .part file, hash)
    let mut appended: Vec<(usize, String)> = Vec::new();
    let undo = |staged: &[(usize, PathBuf, String)], appended: &[(usize, String)]| {
        for (_, part, _) in staged {
            let _ = std::fs::remove_file(part);
        }
        for (i, _) in appended {
            if let Act::Append { old, .. } = &acts[*i] {
                if let Ok(file) = OpenOptions::new().write(true).open(archive_path(&cfg.dir, &group[*i])) {
                    let _ = file.set_len(old.size); // the archive goes back to what the manifest says
                }
            }
        }
    };
    let mut run = || -> std::io::Result<()> {
        for (i, (f, act)) in group.iter().zip(acts).enumerate() {
            let target = archive_path(&cfg.dir, f);
            match act {
                Act::Skip => {}
                Act::Whole { .. } => {
                    ensure_parent(&target)?;
                    let part = PathBuf::from(format!("{}.part", target.display()));
                    let _ = std::fs::remove_file(&part);
                    let mut dst = OpenOptions::new().create_new(true).write(true).mode(0o600).open(&part)?;
                    staged.push((i, part, String::new()));
                    let mut src = open_source(f)?;
                    let sha = copy::copy_range(&mut src, &mut dst, 0, f.size, pace)?;
                    staged.last_mut().expect("just pushed").2 = sha;
                }
                Act::Append { from, .. } => {
                    let mut dst = OpenOptions::new().append(true).open(&target)?;
                    appended.push((i, String::new()));
                    let mut src = open_source(f)?;
                    let sha = copy::copy_range(&mut src, &mut dst, *from, f.size, pace)?;
                    appended.last_mut().expect("just pushed").1 = sha;
                }
            }
        }
        Ok(())
    };
    if let Err(e) = run() {
        undo(&staged, &appended);
        return Err(e);
    }
    // the sources must be what they were when they were found: a pair of database and log is taken together or not at all
    if group.iter().any(|f| stat_of(f) != Some((f.size, f.mtime_ns))) {
        undo(&staged, &appended);
        return Ok(None);
    }
    let mut entries = Vec::new();
    for (i, part, sha) in staged {
        let f = &group[i];
        let target = archive_path(&cfg.dir, f);
        let (event, kept) = match &acts[i] {
            Act::Whole { prev: Some(old) } => ("replaced", Some(old.clone())),
            _ if target.exists() => ("replaced", None),
            _ => ("copied", None),
        };
        let mut kept_line = None;
        if let Some(old) = kept {
            let mut n = 0usize;
            let suffix = loop {
                let suffix = if n == 0 { format!(".prev-{}", cfg.now) } else { format!(".prev-{}-{n}", cfg.now) };
                if !Path::new(&format!("{}{suffix}", target.display())).exists() {
                    break suffix;
                }
                n += 1;
            };
            std::fs::rename(&target, format!("{}{suffix}", target.display()))?;
            kept_line = Some(Entry { path: format!("{}{suffix}", f.path), event: "kept_prev".to_string(), at: cfg.now, ..old });
        }
        std::fs::rename(&part, &target)?;
        let mut file = File::open(&target)?;
        let (head, tail) = copy::fingerprints(&mut file, f.size)?;
        entries.push((entry_for(f, event, 0, sha, head, tail, cfg.now), kept_line));
    }
    for (i, sha) in appended {
        let f = &group[i];
        let Act::Append { from, .. } = &acts[i] else { continue };
        let mut file = File::open(archive_path(&cfg.dir, f))?;
        let (head, tail) = copy::fingerprints(&mut file, f.size)?;
        entries.push((entry_for(f, "appended", *from, sha, head, tail, cfg.now), None));
    }
    if let Some(parent) = archive_path(&cfg.dir, &group[0]).parent() {
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(Some(entries))
}

/// A path the manifest holds that the walk did not find, in a folder that is there, says `gone` once; the copy stays.
fn mark_gone(cfg: &Config, found: &[Found], missing: &[(&'static str, String)], state: &mut HashMap<(String, String), Entry>, report: &mut Report) {
    if report.skipped.over_limit || report.stopped_for_space {
        return; // the walk or the pass did not reach everything: nothing can be said to be gone
    }
    let here: std::collections::HashSet<(&str, &str)> = found.iter().map(|f| (f.agent, f.path.as_str())).collect();
    let mut lines = Vec::new();
    for ((agent, path), entry) in state.iter() {
        if entry.event == "gone" || path.contains(".prev-") || here.contains(&(agent.as_str(), path.as_str())) {
            continue;
        }
        let label = path.split('/').next().unwrap_or("");
        if missing.iter().any(|(a, l)| a == agent && l == label) {
            continue; // the folder itself is not there (a disk that is not mounted): its files are not "gone"
        }
        lines.push(Entry { event: "gone".to_string(), at: cfg.now, ..entry.clone() });
    }
    lines.sort_by(|a, b| (&a.agent, &a.path).cmp(&(&b.agent, &b.path)));
    for line in &lines {
        report.per_agent.entry(line.agent.clone()).or_default().gone += 1;
    }
    if cfg.dry_run || lines.is_empty() {
        return;
    }
    match manifest::append(&cfg.dir, &lines) {
        Ok(()) => {
            for line in lines {
                state.insert((line.agent.clone(), line.path.clone()), line);
            }
        }
        Err(e) => report.errors.push(format!("manifest: {e}")),
    }
}
