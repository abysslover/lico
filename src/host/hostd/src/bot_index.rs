//! The index of the files of a pinned Bot's folder: made in the background, used by the search (`M25-P28c-4`, step a).
//!
//! `bot_corpus` is what the index is on disk and what it can tell. This file makes it and keeps it fresh, and gives the search one call, `files`, that does what `bot_find::files` does and reads fewer files.
//! The search lists the files of the folder as before; the files the index covers (same path, same size, same time of change) and cannot hold every word of the query are not read; the others are, and each file
//! that is read is judged by `bot_find` as ever, so the answer is the answer of the plain search (the tests compare the two on trees of random text). When the index is missing or too old to be worth it, a
//! build is started on a thread of its own, at the lowest priority, one at a time in the whole host, and never inside a call: the search that started it does not wait for it.
//!
//! A build lists the files like a search, reads each (a file written less than two seconds before is left for the next build: written twice in one tick of the clock it could keep its time of change), makes the text
//! the search matches (`bot_find::corpus_text`) and puts the files in segments of about 4 MiB of text, newest first, at most 128 MiB in all. A binary file and a file that holds a private key are put in with no
//! text (they are passed over by the search; this way they are not read again). What cannot be put in is counted (`left`) so that it is not taken for new. The segments are written first and the manifest last,
//! by a rename: a build that does not end changes nothing a search sees, and the segments of the manifest before are swept at the start of the next build, not at the end of this one (a search may be using them).
//!
//! When a build is started (`wants_build`): there is no index; or files the index does not cover, beyond the ones it left out, are at least 32 and a twentieth of the files in it; or there are some and the index
//! is an hour old; or a segment could not be used. Never twice for one Bot within five minutes, and never while a build runs. The environment can make these shorter, for tests that would otherwise wait the whole
//! of them (`LICO_BOT_INDEX_SPACING_MS`, `LICO_BOT_INDEX_MIN_NEW`, `LICO_BOT_INDEX_AGE_SECS`, `LICO_BOT_INDEX_YOUNG_MS`). A Bot that is let go loses its index (`forget`), and a build that runs then writes nothing.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::bot_corpus::{self, Doc, Manifest, Segment};
use crate::bot_find::{self, Caps, Fetched, Files, Terms};
use crate::fmindex::Fm;

/// How the index is made and kept fresh. The host runs `host()`; the tests make the sizes small.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    pub segment_bytes: usize,
    pub corpus_bytes: usize,
    /// A file written less than this long ago (nanoseconds) is left out of a build.
    pub young_ns: i64,
    /// The least time between two starts of a build for one Bot (milliseconds); the files that are new at the least to start one (and a twentieth of the files that are in); how old an index may be (seconds)
    /// before a single new file starts one.
    pub spacing_ms: u64,
    pub min_new: usize,
    pub age_secs: u64,
}

impl Default for Tuning {
    fn default() -> Tuning {
        Tuning { segment_bytes: bot_corpus::SEGMENT_BYTES, corpus_bytes: bot_corpus::CORPUS_BYTES, young_ns: 2_000_000_000, spacing_ms: 300_000, min_new: 32, age_secs: 3_600 }
    }
}

impl Tuning {
    /// What the host runs with: the defaults, or what the environment makes shorter (read once). A value that is not a number, or is longer than the default, is not used.
    pub fn host() -> Tuning {
        static TUNING: OnceLock<Tuning> = OnceLock::new();
        *TUNING.get_or_init(|| Tuning::from_env(|name| std::env::var(name).ok()))
    }

    fn from_env(get: impl Fn(&str) -> Option<String>) -> Tuning {
        let base = Tuning::default();
        let pick = |name: &str, longest: u64, least: u64| get(name).and_then(|v| v.parse::<u64>().ok()).filter(|n| (least..=longest).contains(n)).unwrap_or(longest);
        Tuning {
            young_ns: pick("LICO_BOT_INDEX_YOUNG_MS", (base.young_ns / 1_000_000) as u64, 0) as i64 * 1_000_000,
            spacing_ms: pick("LICO_BOT_INDEX_SPACING_MS", base.spacing_ms, 0),
            min_new: pick("LICO_BOT_INDEX_MIN_NEW", base.min_new as u64, 1) as usize,
            age_secs: pick("LICO_BOT_INDEX_AGE_SECS", base.age_secs, 0),
            ..base
        }
    }
}

/// What a search says of the index: `none` (there is none), `building`, `fresh` (it covers every file), `partial` (it covers some and the rest were read), and in numbers how it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub state: &'static str,
    /// Files of this search that the index covers, files it does not cover, and covered files that were not read because they cannot hold every word.
    pub covered: usize,
    pub uncovered: usize,
    pub unread: usize,
    /// Segments that could not be used (missing, cut or changed): the files they cover were read.
    pub unusable: usize,
    /// Why the last build of this Bot ended without an index.
    pub failed: Option<&'static str>,
}

impl Note {
    /// What a search says of the index in one line for the answer: `none (every file was read)`, `fresh (120 files in it, 117 of them not read, 0 not in it)`; a part that could not be used and the way the
    /// last build ended are said after it.
    pub fn words(&self) -> String {
        let mut text = if self.covered == 0 {
            format!("{} (every file was read)", self.state)
        } else {
            format!("{} ({} files in it, {} of them not read, {} not in it)", self.state, self.covered, self.unread, self.uncovered)
        };
        if self.unusable > 0 {
            text.push_str(&format!("; {} parts of it could not be used", self.unusable));
        }
        if let Some(why) = self.failed {
            text.push_str(&format!("; the last build ended with {why}"));
        }
        text
    }
}

/// Whose index, in which state folder, of which folder.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    pub state: &'a Path,
    pub id: &'a str,
    pub root: &'a Path,
}

static RUNNING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static CANCELLED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static LAST_START: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
static LAST_FAILED: Mutex<BTreeMap<String, &'static str>> = Mutex::new(BTreeMap::new());

fn locked<T>(lock: &'static Mutex<T>) -> MutexGuard<'static, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Whether a build of this Bot's index runs now.
pub fn building(id: &str) -> bool {
    locked(&RUNNING).contains(id)
}

/// Whether a search that found these numbers starts a build. `uncovered` of `total` files are not covered by `manifest`, `unusable` of its segments could not be used.
pub(crate) fn wants_build(manifest: Option<&Manifest>, total: usize, uncovered: usize, unusable: usize, now_secs: u64, tune: &Tuning) -> bool {
    let Some(manifest) = manifest else { return total > 0 };
    let new = uncovered.saturating_sub(manifest.left);
    unusable > 0 || new >= tune.min_new.max(manifest.docs() / 20) || (new > 0 && now_secs.saturating_sub(manifest.built) >= tune.age_secs)
}

/// The words of what a search found of the index, for the answer.
pub(crate) fn state_of(manifest_there: bool, uncovered: usize, building: bool) -> &'static str {
    match (building, manifest_there, uncovered) {
        (true, _, _) => "building",
        (false, false, _) => "none",
        (false, true, 0) => "fresh",
        (false, true, _) => "partial",
    }
}

/// Search the files of `root` for the words of the query, reading the files that the index of this Bot cannot rule out (all of them when there is no index), and start a build of the index when one is wanted.
/// The Files are the ones the plain search gives (`bot_find::files`), with the files that were not read left out of its counts.
pub fn files(at: Place, terms: &Terms, limit: usize, deadline: Instant) -> (Files, Note) {
    let (tune, now) = (Tuning::host(), now_ms());
    let (files, mut note, wanted) = search(at, terms, limit, deadline, Caps::default(), &tune, now);
    if wanted && start(at, &tune, now) {
        note.state = "building";
    }
    (files, note)
}

/// The search itself: the files, what is to be said of the index, and whether a build is wanted now (the caller starts it, so that a test of the search starts no thread).
pub(crate) fn search(at: Place, terms: &Terms, limit: usize, deadline: Instant, caps: Caps, tune: &Tuning, now_ms: u64) -> (Files, Note, bool) {
    let Place { state, id, root } = at;
    let mut listing = bot_find::candidates(root, deadline, caps);
    let total = listing.candidates.len();
    let manifest = bot_corpus::load(state, id, &root.to_string_lossy());
    let (mut covered, mut unread, mut unusable) = (0usize, 0usize, 0usize);
    if let Some(manifest) = &manifest {
        let cover = bot_corpus::cover(manifest, &listing.candidates);
        covered = cover.iter().flatten().count();
        let narrowed = bot_corpus::narrow(state, id, manifest, &cover, terms, deadline);
        (unread, unusable) = (narrowed.dropped, narrowed.unusable);
        let mut keep = narrowed.keep.into_iter();
        listing.candidates.retain(|_| keep.next().unwrap_or(true));
    }
    let uncovered = total - covered;
    let wanted = wants_build(manifest.as_ref(), total, uncovered, unusable, now_ms / 1000, tune);
    let note = Note { state: state_of(manifest.is_some(), uncovered, building(id)), covered, uncovered, unread, unusable, failed: locked(&LAST_FAILED).get(id).copied() };
    (bot_find::scan(root, listing, terms, limit, deadline, caps), note, wanted)
}

/// Put what `texts` hold in a file as one segment and say what it is.
fn flush(dir: &Path, stamp: u64, n: usize, docs: Vec<Doc>, texts: &[Vec<u8>]) -> Result<Segment, &'static str> {
    let bytes = Fm::build(texts)?.to_bytes();
    let sum = u64::from_le_bytes(bytes[bytes.len() - 8..].try_into().map_err(|_| "settings_failed")?);
    let name = format!("s{stamp:x}k{n:x}.fm");
    bot_corpus::write_private(dir, &name, &bytes)?;
    Ok(Segment { name, bytes: bytes.len() as u64, sum, docs })
}

/// Make the index of the files of `root` for the Bot `id`, on this thread: the segments, then the manifest. `now_ns` is the time the files are judged young by; `cancelled` is asked before each file and
/// before the manifest is written (`cancelled` as the error: nothing was written that a search could see).
pub(crate) fn build_now(at: Place, tune: &Tuning, now_ns: i64, cancelled: &dyn Fn() -> bool) -> Result<Manifest, &'static str> {
    let Place { state, id, root } = at;
    let dir = bot_corpus::make_dir(state, id)?;
    let root_text = root.to_str().ok_or("root_not_plain")?.to_string();
    bot_corpus::sweep(&dir, bot_corpus::load(state, id, &root_text).as_ref());
    let listing = bot_find::candidates(root, Instant::now() + Duration::from_secs(30), Caps::default());
    let (mut checked, stamp) = (HashSet::new(), now_ns.max(0) as u64);
    let (mut segments, mut left, mut text_all) = (Vec::new(), 0usize, 0usize);
    let (mut docs, mut texts, mut text_seg): (Vec<Doc>, Vec<Vec<u8>>, usize) = (Vec::new(), Vec::new(), 0);
    for cand in &listing.candidates {
        if cancelled() {
            return Err("cancelled");
        }
        let odd_name = cand.rel.chars().any(char::is_control); // a name that cannot be a line of the manifest
        if odd_name || text_all >= tune.corpus_bytes || cand.mtime_ns > now_ns - tune.young_ns || !bot_find::way_is_plain(root, &cand.rel, &mut checked) {
            left += 1;
            continue;
        }
        let (text, seen) = match bot_find::read_file(root, &cand.rel) {
            Fetched::Text(bytes, seen) => (bot_find::corpus_text(&String::from_utf8_lossy(&bytes)).unwrap_or_default(), seen),
            Fetched::Binary(seen) => (String::new(), seen),
            Fetched::Failed => {
                left += 1;
                continue;
            }
        };
        if seen.size != cand.size || seen.mtime_ns != cand.mtime_ns {
            left += 1; // it was written since it was listed
            continue;
        }
        (text_all, text_seg) = (text_all + text.len() + 1, text_seg + text.len() + 1);
        docs.push(Doc { rel: cand.rel.clone(), size: cand.size, mtime_ns: cand.mtime_ns });
        texts.push(text.into_bytes());
        if text_seg >= tune.segment_bytes {
            segments.push(flush(&dir, stamp, segments.len(), std::mem::take(&mut docs), &texts)?);
            (texts, text_seg) = (Vec::new(), 0);
        }
    }
    if !docs.is_empty() {
        segments.push(flush(&dir, stamp, segments.len(), docs, &texts)?);
    }
    if cancelled() {
        return Err("cancelled");
    }
    let manifest = Manifest { root: root_text, built: (now_ns.max(0) / 1_000_000_000) as u64, left, segments };
    bot_corpus::store(&dir, &manifest)?;
    Ok(manifest)
}

extern "C" {
    fn setpriority(which: i32, who: u32, prio: i32) -> i32;
}

/// The calling thread asks for the least share of the processor (Linux keeps a nice value for each thread): the build is a favour to later searches, never a cost to this one.
pub(crate) fn lower_priority() {
    unsafe { setpriority(0, 0, 19) };
}

/// Start a build on a thread of its own, unless one runs (for any Bot) or the Bot's last start was within the spacing. True when it started.
fn start(at: Place, tune: &Tuning, now_ms: u64) -> bool {
    let mut running = locked(&RUNNING);
    let mut last = locked(&LAST_START);
    if !running.is_empty() || last.get(at.id).is_some_and(|before| now_ms.saturating_sub(*before) < tune.spacing_ms) {
        return false;
    }
    let (state, id, root, tune) = (at.state.to_path_buf(), at.id.to_string(), at.root.to_path_buf(), *tune);
    let work = std::thread::Builder::new().name("bot-index".to_string()).spawn(move || {
        lower_priority();
        let now_ns = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i64);
        let result = build_now(Place { state: &state, id: &id, root: &root }, &tune, now_ns, &|| locked(&CANCELLED).contains(&id));
        match result {
            Ok(_) => {
                locked(&LAST_FAILED).remove(&id);
            }
            Err(code) => {
                locked(&LAST_FAILED).insert(id.clone(), code);
            }
        }
        let mut running = locked(&RUNNING); // `forget` sets the flag while it holds this lock: the flag is seen here, or it is not set because this build is no longer running
        if locked(&CANCELLED).remove(&id) {
            bot_corpus::forget(&state, &id); // the Bot was let go while it ran: nothing of it stays, and it is still counted as running until then
            locked(&LAST_FAILED).remove(&id);
        }
        running.remove(&id);
    });
    if work.is_err() {
        return false;
    }
    running.insert(at.id.to_string());
    last.insert(at.id.to_string(), now_ms);
    true
}

/// The Bot was let go: its index is removed, and a build that runs stops without writing the manifest.
pub fn forget(state: &Path, id: &str) {
    {
        let running = locked(&RUNNING);
        if running.contains(id) {
            locked(&CANCELLED).insert(id.to_string());
        }
    }
    bot_corpus::forget(state, id);
    locked(&LAST_START).remove(id);
    locked(&LAST_FAILED).remove(id);
}

#[cfg(test)]
#[path = "bot_index_tests.rs"]
mod tests;
