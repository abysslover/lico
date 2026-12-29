//! One pass of the archive of conversations (`M25-P29`): walk the programs' folders, decide for each file what the archive needs (nothing, a first copy, the bytes it has grown by, a new whole
//! copy), do it, and write what was done in the manifest. The rules that make it safe are in the plan; each is one line below and has a test.
//!
//! - Nothing is ever deleted from the archive, and nothing is ever written to a source.
//! - A file that was written within `quiet_secs` of now is left for the next pass (a half-written line, a half-written page of a database is never taken).
//! - A pair of an `agy` database and its write-ahead log is taken together or not at all, and only if neither changed while it was copied. A log
//!   that the program folded into its database and removed is not left beside the newer copy of that database, where a reader would take the two for a pair: it is kept as `*.prev-<time>` too.
//! - A file grown at its end is appended to; anything else is copied whole beside its place, as `*.part`, and put there by a rename; a source that got smaller, empty too, keeps the old copy beside it as `*.prev-<time>`, and that
//!   of an `agy` database keeps its log with it. A log that is there without its database, while one is archived, is copied under such a name too (`<log>.prev-<its time>-<its size>`): it may say what is nowhere else.
//! - The oldest files come first: that is the order in which a program's own cleanup would take them.
//! - The disk is never filled: the free space left after a copy stays above `min_free`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{File, OpenOptions};
use lico_os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use super::copy::{self, Pace};
use super::making::Making;
use super::manifest::{self, log_of, Entry, State};
use super::sources::{self, Found, Limits, Root, Skipped};
#[cfg(test)]
pub(super) use super::tests::step;

/// Between two steps that change the archive: the tests end a pass here as a kill does.
#[cfg(not(test))]
pub(super) fn step() {}

pub struct Config {
    pub dir: PathBuf,
    /// A file whose time is less than this many seconds from now is left for the next pass.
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
    /// A first copy, or a whole new one (`prev`: the old copy is kept beside it, because the source got smaller, the old one is longer than the source, or it is the log of an older store or of one that is kept).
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
    let file = OpenOptions::new().read(true).custom_flags(lico_util::flags::O_NOFOLLOW | 0o2_000_000).open(&f.abs)?;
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

/// Whether this is the write-ahead log of an agy store.
fn is_log(f: &Found) -> bool {
    f.agent == "agy" && f.path.ends_with(".db-wal")
}

/// What the archive needs of the files that are taken together. An error when a copy that has to be kept cannot be read: then nothing is put over it.
fn decide_all(dir: &Path, group: &[Found], state: &State) -> std::io::Result<Vec<Act>> {
    let of = |f: &Found| state.get(&(f.agent.to_string(), f.path.clone()));
    let mut acts = group.iter().map(|f| decide(dir, f, of(f))).collect::<std::io::Result<Vec<Act>>>()?;
    // a store that is kept needs the log it had, which may hold what is nowhere else: that one is kept with it, whatever its size, and also when the program has the same one still, which is then copied again for the
    // new store (it could be replaced or gone in a later pass, and that one would not know that an older store needs it)
    if group.iter().zip(&acts).any(|(f, act)| !is_log(f) && matches!(act, Act::Whole { prev: Some(_) })) {
        for (f, act) in group.iter().zip(&mut acts).filter(|(f, act)| is_log(f) && !matches!(act, Act::Whole { prev: Some(_) })) {
            let at = archive_path(dir, f);
            if at.is_file() {
                *act = Act::Whole { prev: Some(held(&at, f.agent, &f.path, of(f))?) };
            }
        }
    }
    Ok(acts)
}

/// What the archive needs of this file.
fn decide(dir: &Path, f: &Found, state: Option<&Entry>) -> std::io::Result<Act> {
    let at = archive_path(dir, f);
    let len = std::fs::metadata(&at).ok().filter(|m| m.is_file()).map(|m| m.len());
    let Some(old) = state.filter(|old| len == Some(old.size)) else {
        // the copy is not there as the manifest says: it is made again, never trusted. One that is longer than the source is not lost under it: a pass may have been ended before it wrote its line
        return Ok(Act::Whole { prev: if len.is_some_and(|len| len > f.size) { Some(held(&at, f.agent, &f.path, state)?) } else { None } });
    };
    if old.parted && old.size > 0 {
        return Ok(Act::Whole { prev: Some(held(&at, f.agent, &f.path, state).unwrap_or_else(|_| old.clone())) }); // the log of an older store: the one the program has now is taken, though it look the same
    }
    if old.size == f.size && old.mtime_ns == f.mtime_ns {
        return Ok(Act::Skip);
    }
    if f.size > old.size && appendable(&f.path) && prefix_is_the_same(dir, f, old) {
        return Ok(Act::Append { from: old.size, old: old.clone() });
    }
    // the copy that is kept can be as long as its line says and be another: a pass was ended before it wrote its line (one that cannot be read is kept too, with the line there is)
    Ok(Act::Whole { prev: (f.size < old.size).then(|| held(&at, f.agent, &f.path, state).unwrap_or_else(|_| old.clone())) })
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

fn entry_for(f: &Found, event: &str, from: u64, sha256: String, head: String, tail: String, now: i64) -> Entry {
    Entry { agent: f.agent.to_string(), path: f.path.clone(), size: f.size, mtime_ns: f.mtime_ns, head, tail, sha256, from, event: event.to_string(), at: now, parted: false, dev: f.dev, ino: f.ino }
}

/// The end of the new names of files that belong together: `end`, or `end-<n>`, one that is free for each of them.
pub(super) fn free_end(paths: &[PathBuf], end: &str) -> String {
    let mut n = 0usize;
    loop {
        let end = if n == 0 { end.to_string() } else { format!("{end}-{n}") };
        if !paths.iter().any(|path| with_end(path, &end).exists()) {
            return end;
        }
        n += 1;
    }
}

pub(super) fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// Gives a file of the archive another name in its own folder. No rename of a pass leaves the folder, because any folder of the archive can be a link to another disk or a mount of its own, and none goes from
/// one mount to another. (In the tests each folder is such a mount.)
pub(super) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    super::tests::on_one_mount(from, to)?;
    std::fs::rename(from, to)
}

/// Puts the copy at `path` beside itself, under its name with this end.
fn set_aside(path: &Path, end: &str) -> std::io::Result<()> {
    rename(path, &with_end(path, end))
}

/// The log of an earlier copy that is in the archive while this group puts a store in place that has none.
fn old_log(dir: &Path, group: &[Found], acts: &[Act]) -> Option<String> {
    let [f] = group else { return None }; // the store came with its log
    let log = log_of(f.agent, &f.path).filter(|_| matches!(acts[0], Act::Whole { .. }))?;
    dir.join(f.agent).join(&log).is_file().then_some(log)
}

/// The entry of the copy at `at`: the one the manifest has when it is of these bytes, else one made from the file (a pass was ended before it wrote its lines).
fn held(at: &Path, agent: &str, path: &str, state: Option<&Entry>) -> std::io::Result<Entry> {
    let mut file = File::open(at)?;
    let meta = file.metadata()?;
    let (head, tail) = copy::fingerprints(&mut file, meta.len())?;
    if let Some(old) = state.filter(|old| (old.size, &old.head, &old.tail) == (meta.len(), &head, &tail)) {
        return Ok(old.clone());
    }
    let (mtime_ns, event) = (meta.mtime() * 1_000_000_000 + meta.mtime_nsec(), String::new());
    Ok(Entry { agent: agent.to_string(), path: path.to_string(), size: meta.len(), mtime_ns, head, tail, sha256: String::new(), from: 0, event, at: 0, parted: false, dev: meta.dev(), ino: meta.ino() })
}

/// Sets the copy of a store or of a log aside, with the two lines that say so.
pub(super) fn set_aside_and_say(cfg: &Config, path: &str, end: &str, state: &State) -> std::io::Result<[Entry; 2]> {
    let at = cfg.dir.join("agy").join(path);
    let old = held(&at, "agy", path, state.get(&("agy".to_string(), path.to_string())))?;
    set_aside(&at, end)?;
    step();
    let kept = Entry { path: format!("{path}{end}"), event: "kept_prev".to_string(), at: cfg.now, ..old.clone() };
    Ok([kept, Entry { event: "moved".to_string(), at: cfg.now, ..old }])
}

/// One pass. `Err` only when the archive's own folder cannot be made or its lock cannot be opened; what goes wrong with one file is counted and written in the report.
pub fn pass(cfg: &Config, roots: &[Root]) -> std::io::Result<Report> {
    let mut report = Report::default();
    let (_lock, mut state, mut making);
    if cfg.dry_run {
        (_lock, state, making) = (None, manifest::load(&cfg.dir), Making::default());
    } else {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&cfg.dir)?;
        let file = OpenOptions::new().create(true).write(true).truncate(false).mode(0o600).open(cfg.dir.join(".lock"))?;
        if !copy::try_lock(&file) {
            report.locked = true;
            return Ok(report);
        }
        state = manifest::load(&cfg.dir);
        making = Making::after_the_last_pass(cfg, &mut state, &mut report.errors);
        _lock = Some(file);
    }
    let skip = std::fs::metadata(&cfg.dir).ok().map(|m| (m.dev(), m.ino()));
    let (mut found, skipped, missing) = sources::walk(roots, cfg.limits, skip);
    report.skipped = skipped;
    making.try_again(|name| found.iter().any(|f| name.strip_prefix(f.agent).and_then(|path| path.strip_prefix('/')) == Some(f.path.as_str())));
    // a log whose store is gone while a store is archived is what a deletion left that was stopped. It may say what is nowhere else, and it may be the log of another time than that store: so it is no log of the
    // archive, unless it is the very one that is there, but a copy that is set aside, under a name of its own for each time and size it is seen with
    let stores: HashSet<String> = found.iter().filter_map(|f| log_of(f.agent, &f.path)).collect();
    for f in found.iter_mut().filter(|f| is_log(f) && !stores.contains(&f.path) && cfg.dir.join(f.agent).join(group_key(f).1).is_file()) {
        if !matches!(decide(&cfg.dir, f, state.get(&(f.agent.to_string(), f.path.clone()))), Ok(Act::Skip)) {
            f.path = format!("{}.prev-{}-{}", f.path, f.mtime_ns, f.size);
        }
    }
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
        // (a time far ahead of now is that of a clock that was wrong: waiting for it could last until the source is gone)
        if group.iter().any(|f| (cfg.now - f.mtime_ns / 1_000_000_000).abs() < cfg.quiet_secs) {
            tally.recent += group.len();
            continue;
        }
        let acts = match decide_all(&cfg.dir, group, &state) {
            Ok(acts) => acts,
            Err(e) => {
                tally.failed += group.len();
                if report.errors.len() < 20 {
                    report.errors.push(format!("{}: {e}", group[0].path));
                }
                continue;
            }
        };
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
        work.kept_prev += usize::from(old_log(&cfg.dir, group, &acts).is_some());
        work.bytes = need;
        tally.add(&work);
        // an empty file over a copy that is not is no copying, and still a change: the old copy is kept now, while the source is seen to be smaller, and an old log would stand beside a store that has nothing of it to come any more
        let emptied = group.iter().zip(&acts).any(|(f, act)| match act {
            Act::Whole { prev } => prev.is_some() || state.get(&(f.agent.to_string(), f.path.clone())).is_some_and(|old| old.size > 0),
            _ => false,
        });
        if need == 0 && !emptied {
            tally.take_back(&work); // an empty file over nothing, or over an empty copy
            // a file that is back after it was gone says so
            if !cfg.dry_run {
                let back: Vec<Entry> = group.iter().filter_map(|f| back_again(cfg, f, &state)).collect();
                if !back.is_empty() {
                    if let Err(e) = manifest::append(&cfg.dir, &back) {
                        report.errors.push(format!("manifest: {e}"));
                    }
                    for e in back {
                        manifest::apply(&mut state, e);
                    }
                }
            }
            continue;
        }
        if cfg.dry_run {
            continue;
        }
        if let Some(free) = (cfg.free)(&cfg.dir).filter(|_| need > 0) {
            if free < need.saturating_add(cfg.min_free) {
                tally.take_back(&work);
                report.stopped_for_space = true;
                break 'groups;
            }
        }
        let tally = report.per_agent.get_mut(group[0].agent).expect("the tally of this agent");
        match stage(cfg, group, &acts, &state, &mut making, &mut pace) {
            Ok(Some(lines)) => {
                match manifest::append(&cfg.dir, &lines) {
                    Ok(()) => {
                        for e in lines {
                            manifest::apply(&mut state, e);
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
    part_from_old_logs(cfg, &found, &mut state, &mut report);
    Ok(report)
}

/// The line that says of a file that it is there as it was.
fn said_there(cfg: &Config, f: &Found, state: &State) -> Option<Entry> {
    Some(Entry { event: "seen".to_string(), at: cfg.now, ..state.get(&(f.agent.to_string(), f.path.clone()))?.clone() })
}

/// The line that says of a file that was gone that it is back.
fn back_again(cfg: &Config, f: &Found, state: &State) -> Option<Entry> {
    state.get(&(f.agent.to_string(), f.path.clone())).filter(|e| e.event == "gone").and_then(|_| said_there(cfg, f, state))
}

/// Makes the new copies the group needs beside their places (or appends), checks that no source changed meanwhile, then puts the copies in place. `Ok(None)` when a source changed (nothing is left behind).
/// It gives the lines for the manifest, that of an old copy that was kept before that of the new one.
fn stage(cfg: &Config, group: &[Found], acts: &[Act], state: &State, making: &mut Making, pace: &mut Pace) -> std::io::Result<Option<Vec<Entry>>> {
    let targets: Vec<PathBuf> = group.iter().map(|f| archive_path(&cfg.dir, f)).collect(); // (all in one folder)
    let end = free_end(&targets, ".part");
    let name = |i: usize| format!("{}/{}{end}", group[i].agent, group[i].path);
    let mut staged: Vec<usize> = Vec::new(); // the members whose new copy is made
    let mut made: Vec<(usize, Entry)> = Vec::new(); // and what the manifest will say of it when it is in place
    let mut appended: Vec<(usize, String)> = Vec::new();
    let undo = |making: &mut Making, staged: &[usize], appended: &[(usize, String)]| {
        staged.iter().for_each(|i| making.remove(name(*i)));
        for (i, _) in appended {
            if let Act::Append { old, .. } = &acts[*i] {
                if let Ok(file) = OpenOptions::new().write(true).open(&targets[*i]) {
                    let _ = file.set_len(old.size); // the archive goes back to what the manifest says
                }
            }
        }
    };
    let mut run = || -> std::io::Result<()> {
        let whole = || (0..group.len()).filter(|i| matches!(acts[*i], Act::Whole { .. }));
        if whole().next().is_some() {
            ensure_parent(&targets[0])?;
            making.say(&whole().map(name).collect::<Vec<_>>(), &whole().map(|i| format!("{}/{}", group[i].agent, group[i].path)).collect::<Vec<_>>())?;
            step();
        }
        for (i, (f, act)) in group.iter().zip(acts).enumerate() {
            match act {
                Act::Skip => {}
                Act::Whole { prev } => {
                    let part = with_end(&targets[i], &end);
                    let mut dst = OpenOptions::new().create_new(true).write(true).mode(0o600).open(&part)?;
                    staged.push(i);
                    step();
                    let mut src = open_source(f)?;
                    let sha = copy::copy_range(&mut src, &mut dst, 0, f.size, pace)?;
                    let (head, tail) = copy::fingerprints(&mut File::open(&part)?, f.size)?;
                    let event = if prev.is_some() || targets[i].exists() { "replaced" } else { "copied" };
                    made.push((i, entry_for(f, event, 0, sha, head, tail, cfg.now)));
                }
                Act::Append { from, .. } => {
                    let mut dst = OpenOptions::new().append(true).open(&targets[i])?;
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
        undo(making, &staged, &appended);
        return Err(e);
    }
    // the sources must be what they were when they were found: a pair of database and log is taken together or not at all
    if group.iter().any(|f| stat_of(f) != Some((f.size, f.mtime_ns))) {
        undo(making, &staged, &appended);
        return Ok(None);
    }
    step();
    if made.len() > 1 {
        // a store and its log: from here on the next pass can finish what this one begins, when it is ended between the two (the store is the last line, as in the manifest)
        let (logs, stores): (Vec<_>, Vec<_>) = made.iter().map(|(_, line)| line).partition(|line| log_of(&line.agent, &line.path).is_none());
        if let Err(e) = making.say_the_pair_is_whole(&end, logs.into_iter().chain(stores)) {
            undo(making, &staged, &appended);
            return Err(e);
        }
        step();
    }
    let made: Vec<(usize, PathBuf, Entry)> = made.into_iter().map(|(i, line)| (i, with_end(&targets[i], &end), line)).collect();
    put_in_place(cfg, group, acts, state, &targets, &made, &appended).map(Some).inspect_err(|_| undo(making, &staged, &appended))
}

/// Sets aside what is to be kept, puts the new copies in place, and gives the lines that say so.
fn put_in_place(cfg: &Config, group: &[Found], acts: &[Act], state: &State, targets: &[PathBuf], made: &[(usize, PathBuf, Entry)], appended: &[(usize, String)]) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    // first, so that a log that is as it was beside a store that is put in place is not taken for one that was gone then
    entries.extend(group.iter().zip(acts).filter(|(_, act)| matches!(act, Act::Skip)).filter_map(|(f, _)| if is_log(f) { said_there(cfg, f, state) } else { back_again(cfg, f, state) }));
    let log = old_log(&cfg.dir, group, acts);
    let mut aside: Vec<(usize, &Entry)> = made.iter().filter_map(|(i, _, _)| if let Act::Whole { prev: Some(old) } = &acts[*i] { Some((*i, old)) } else { None }).collect();
    aside.sort_by_key(|(i, _)| !is_log(&group[*i])); // the log first: when the pass ends after it the store is still there and says that it is to be kept, while a log alone would say nothing
    let paths: Vec<PathBuf> = aside.iter().map(|(i, _)| targets[*i].clone()).chain(log.iter().map(|log| cfg.dir.join("agy").join(log))).collect();
    let end = free_end(&paths, &format!(".prev-{}", cfg.now)); // one for a store and its log, so that the two are found together
    if let Some(log) = log {
        // before the store is in place: the old store without its log is an older state of the conversation, the new one with the old log is none
        entries.extend(set_aside_and_say(cfg, &log, &end, state)?);
    }
    // all that is kept first, for the same reason: a pass that ends here leaves no old log beside a new store
    for (i, old) in aside {
        set_aside(&targets[i], &end)?;
        entries.push(Entry { path: format!("{}{end}", group[i].path), event: "kept_prev".to_string(), at: cfg.now, ..old.clone() });
        step();
    }
    for (i, part, line) in made {
        rename(part, &targets[*i])?;
        step();
        entries.push(line.clone());
    }
    for (i, sha) in appended {
        let Act::Append { from, .. } = &acts[*i] else { continue };
        let mut file = File::open(&targets[*i])?;
        let (head, tail) = copy::fingerprints(&mut file, group[*i].size)?;
        entries.push(entry_for(&group[*i], "appended", *from, sha.clone(), head, tail, cfg.now));
    }
    entries.sort_by_key(|e| log_of(&e.agent, &e.path).is_some()); // the store last: when only some of the lines are written, no store is said to be newer than a log that came with it
    if let Some(parent) = targets[0].parent() {
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(entries)
}

/// A path the manifest holds that the walk did not find, in a folder that is there, says `gone` once; the copy stays.
fn mark_gone(cfg: &Config, found: &[Found], missing: &[(&'static str, String)], state: &mut State, report: &mut Report) {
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
                manifest::apply(state, line);
            }
        }
        Err(e) => report.errors.push(format!("manifest: {e}")),
    }
}

/// Sets aside each log of an agy store that is no longer the log of the copy beside it: what an earlier version of this pass left so, and a log that went away while its store stayed as it was. Told by the
/// manifest, never by the times of the copies: a store and its log that are gone together, and a store that is only not copied again yet, stay the pair they are.
fn part_from_old_logs(cfg: &Config, found: &[Found], state: &mut State, report: &mut Report) {
    let here: HashMap<&str, &Found> = found.iter().filter(|f| f.agent == "agy").map(|f| (f.path.as_str(), f)).collect();
    let mut old: Vec<String> = Vec::new();
    for ((agent, path), db) in state.iter() {
        let Some((path, log)) = log_of(agent, path).and_then(|path| state.get(&(agent.clone(), path.clone())).map(|log| (path, log))) else { continue };
        // the store was put in place while the program had no log, so this one is that of the store before it; when the program has one again, the pass that takes the two puts it here
        let newer = || log.parted && !here.contains_key(path.as_str());
        // the store is what the program has now, and there is no log (which is asked first: the program writes the store before it removes the log)
        let alone = || {
            let Some(f) = here.get(db.path.as_str()).filter(|_| !here.contains_key(path.as_str())) else { return false };
            let gone = std::fs::symlink_metadata(format!("{}-wal", f.abs.display())).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
            gone && stat_of(f) == Some((db.size, db.mtime_ns))
        };
        if (newer() || alone()) && cfg.dir.join(agent).join(&path).is_file() {
            old.push(path);
        }
    }
    old.sort();
    for log in old {
        let tally = report.per_agent.entry("agy".to_string()).or_default();
        if cfg.dry_run {
            tally.kept_prev += 1;
            continue;
        }
        let end = free_end(&[cfg.dir.join("agy").join(&log)], &format!(".prev-{}", cfg.now));
        match set_aside_and_say(cfg, &log, &end, state).and_then(|lines| manifest::append(&cfg.dir, &lines).map(|()| lines)) {
            Ok(lines) => {
                tally.kept_prev += 1;
                lines.into_iter().for_each(|line| manifest::apply(state, line));
            }
            Err(e) => {
                tally.failed += 1;
                if report.errors.len() < 20 {
                    report.errors.push(format!("{log}: {e}"));
                }
            }
        }
    }
}
