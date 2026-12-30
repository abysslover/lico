//! The chat index (`M22-P02`): what every scope of `session.chats` reads, so that no call scans a home.
//!
//! One index per provider home (a managed account's home, or the provider's own). It holds the newest `MAX_SCAN_FILES` records of the home: for each, the size and modification time it
//! had when it was last read, and what its head says (session id, folder, title). A call refreshes the home it reads by an INCREMENTAL pass: the directories are listed, each record is
//! `stat`ed (a link is never followed and only `*.jsonl` counts, and `*.jsonl.zst` for Codex, `M25-P34`), and a record is opened again only when its size or time changed or it is new; one that is gone is dropped. So an answer is
//! exact (a record written a moment ago is in it) and a repeated call costs one `stat` per record. The host builds the indexes of the homes that exist in the background when it starts
//! (`prewarm`), so the first call finds them ready. Memory only: nothing of a record's text is written to a second place.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use lico_os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde_json::Value;

use lico_sayings::{claude_msg_text, codex_msg_text, is_codex_system_text};
use super::{clean_title, codex_stem_id, norm_path, open_regular_nofollow, real_dir, Scanned, MAX_CODEX_HEAD_BYTES, MAX_HEAD_BYTES, MAX_SCAN_FILES, MAX_SCAN_LINES};
use super::scan_max;
use crate::port::AccountsPort;
use lico_core::core::Shared;
use lico_core::wire::derive_auto_title;
use lico_util::shape::valid_path_shape;
use lico_util::shape::valid_provider_session;

/// How many `*.jsonl` files a listing of one home looks at at the most; a home with more says it left some out. It bounds the walk, not the memory (the index keeps `MAX_SCAN_FILES`).
const LIST_MAX: usize = MAX_SCAN_FILES;
const _: () = assert!(LIST_MAX >= MAX_SCAN_FILES, "the walk must see every record the index may keep, or `left_out` would be said wrongly");
/// How many homes the registry keeps before it lets go of those nobody is using.
const MAX_HOMES: usize = 64;
/// The newest records of a home whose turn counts the background build prepares (one page of the window).
const WARM_TURNS: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Kind {
    Claude,
    Codex,
}

impl Kind {
    fn of(provider: &str) -> Option<Kind> {
        match provider {
            "claude" => Some(Kind::Claude),
            "codex" => Some(Kind::Codex),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::Codex => "codex",
        }
    }
}

/// A record's size and modification time as the listing saw them; a change of either (to the nanosecond) is what makes the head be read again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Stamp {
    size: u64,
    secs: i64,
    nanos: i64,
}

type Listed = (PathBuf, Stamp);

struct Entry {
    stamp: Stamp,
    /// What the head said; `None` for a file that is no chat (no folder, a name that is no session id): it is remembered so that it is not opened again until it changes.
    rec: Option<Scanned>,
}

#[derive(Default)]
struct Home {
    entries: HashMap<OsString, Entry>, // keyed by the path's bytes (hashing a `PathBuf` walks its components, which cost more than the `stat` it saves)
    left_out: bool,
}

/// What one home gives a call: its records (any order) and whether older ones were left out of the index.
pub(super) struct Found {
    pub(super) found: Vec<Scanned>,
    pub(super) left_out: bool,
}

/// The newest `MAX_SCAN_FILES` of `listed` (newest first, a tie broken by the path so that the choice does not depend on the order the directory gave), and whether any were left out.
/// A listing that fits is returned as it is: its order does not matter to the index.
fn newest(mut listed: Vec<Listed>, listing_cut: bool) -> (Vec<Listed>, bool) {
    let bound = scan_max();
    let over = listed.len() > bound;
    if over {
        listed.sort_by(|a, b| (b.1.secs, b.1.nanos).cmp(&(a.1.secs, a.1.nanos)).then_with(|| a.0.as_os_str().cmp(b.0.as_os_str())));
        listed.truncate(bound);
    }
    (listed, listing_cut || over)
}

impl Home {
    /// The incremental pass: keep what is unchanged, read what is new or changed, drop what is gone. Returns how many heads were read.
    /// When nothing changed (the usual call) it only looks each record up: no head is opened and the index is not rebuilt.
    fn update(&mut self, listed: Vec<Listed>, listing_cut: bool, head: &dyn Fn(&Path) -> Option<Scanned>) -> usize {
        let (chosen, left_out) = newest(listed, listing_cut);
        self.left_out = left_out;
        let unchanged = chosen.iter().filter(|(path, stamp)| self.entries.get(path.as_os_str()).is_some_and(|e| e.stamp == *stamp)).count();
        if unchanged == chosen.len() && unchanged == self.entries.len() {
            return 0;
        }
        let mut old = std::mem::take(&mut self.entries);
        let mut reads = 0;
        let mut entries = HashMap::with_capacity(chosen.len());
        for (path, stamp) in chosen {
            let entry = match old.remove(path.as_os_str()) {
                Some(kept) if kept.stamp == stamp => kept,
                _ => {
                    reads += 1;
                    let rec = head(&path);
                    Entry { stamp, rec }
                }
            };
            entries.insert(path.into_os_string(), entry);
        }
        self.entries = entries;
        reads
    }

    fn read(&self) -> Found {
        Found { found: self.entries.values().filter_map(|e| e.rec.clone()).collect(), left_out: self.left_out }
    }
}

/// What a listing of one home looks at: the records are `*.jsonl` regular files (and, for Codex, `*.jsonl.zst`, which Codex makes of a record that has been cold for a week, `M25-P34`) of the
/// root and, up to `max_depth` levels down, below it; only those at `files_from` levels down or deeper are listed. A link is never followed (a linked folder is not entered, a linked file is
/// not listed) and no file other than a record is looked at beyond its name.
struct Walk {
    files_from: usize,
    max_depth: usize,
    limit: usize,
    packed: bool,
    out: Vec<Listed>,
    cut: bool,
}

impl Walk {
    fn is_record(&self, name: &[u8]) -> bool {
        name.ends_with(b".jsonl") || (self.packed && name.ends_with(b".jsonl.zst"))
    }

    fn dir(&mut self, dir: &Path, depth: usize) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            if self.cut {
                return;
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if depth < self.max_depth {
                    self.dir(&entry.path(), depth + 1);
                }
            } else if kind.is_file() && depth >= self.files_from && self.is_record(entry.file_name().as_encoded_bytes()) {
                if self.out.len() >= self.limit {
                    self.cut = true;
                    return;
                }
                if let Ok(meta) = entry.metadata() {
                    if meta.file_type().is_file() {
                        self.out.push((entry.path(), Stamp { size: meta.len(), secs: meta.mtime(), nanos: meta.mtime_nsec() }));
                    }
                }
            }
        }
    }
}

/// A compressed record whose plain one is listed too is one conversation, and the plain one is it: Codex writes a plain file again when a compressed conversation goes on and reads that one
/// first (`lico-records`, `codex.rs`, says the same), so it is not listed twice.
fn plain_wins(out: &mut Vec<Listed>) {
    let plain: HashSet<Vec<u8>> = out.iter().map(|(path, _)| path.as_os_str().as_encoded_bytes()).filter(|name| !name.ends_with(b".zst")).map(<[u8]>::to_vec).collect();
    out.retain(|(path, _)| path.as_os_str().as_encoded_bytes().strip_suffix(b".zst").is_none_or(|stem| !plain.contains(stem)));
}

/// The records of a home: a Claude home is `projects/<folder>/<session>.jsonl`, a Codex home `sessions/<year>/<month>/<day>/rollout-*.jsonl[.zst]` (a few levels, as the provider keeps them).
fn list(kind: Kind, home: &Path, limit: usize) -> (Vec<Listed>, bool) {
    let (root, files_from, max_depth) = match kind {
        Kind::Claude => (home.join("projects"), 1, 1),
        Kind::Codex => (home.join("sessions"), 0, 5),
    };
    let mut walk = Walk { files_from, max_depth, limit, packed: kind == Kind::Codex, out: Vec::new(), cut: false };
    if real_dir(&root) {
        walk.dir(&root, 0);
    }
    if walk.packed {
        plain_wins(&mut walk.out);
    }
    (walk.out, walk.cut)
}

/// When a record was last spoken in; the time of the file when it does not say. A program writes into its record when it only starts or ends, which is no word (M33-P34).
fn said_at(record: &mut std::fs::File, len: u64, mtime: u64) -> u64 {
    super::model::spoken_in_file(record, len).map_or(mtime, |at| at.min(mtime))
}

/// A Claude transcript's head: its session id (the file name), its folder and the first thing the person asked. `None` when it has no folder or its name is no session id.
fn head_claude(path: &Path) -> Option<Scanned> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".jsonl")?;
    if !valid_provider_session(stem) {
        return None;
    }
    let (mut file, len, mtime) = open_regular_nofollow(path)?;
    let mut found_cwd: Option<String> = None;
    let mut first_prompt: Option<String> = None;
    {
        let reader = BufReader::new((&mut file).take(MAX_HEAD_BYTES));
        for line in reader.lines().take(MAX_SCAN_LINES).flatten() {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if found_cwd.is_none() {
                if let Some(c) = v.get("cwd").and_then(Value::as_str).filter(|s| lico_os::rooted(s) && valid_path_shape(s)) {
                    found_cwd = Some(norm_path(c).to_string());
                }
            }
            if first_prompt.is_none() && v.get("type").and_then(Value::as_str) == Some("user") {
                if let Some(txt) = claude_msg_text(&v, true) {
                    if derive_auto_title(&txt).is_some() {
                        first_prompt = Some(txt);
                    }
                }
            }
            if found_cwd.is_some() && first_prompt.is_some() {
                break;
            }
        }
    }
    let cwd = found_cwd?;
    let title = clean_title(first_prompt.as_deref().unwrap_or(""), "claude", stem);
    let updated_at = said_at(&mut file, len, mtime);
    let kin = super::kin::Kin { own: super::kin::claude_files(path, stem), ..Default::default() };
    Some((stem.to_string(), cwd, title, updated_at, path.to_path_buf(), kin))
}

/// A Codex transcript's head: its thread id (the `session_meta` record, else the file name), its folder and the first thing the person asked. A compressed record (`.jsonl.zst`, `M25-P34`) is
/// read the same way from the first `MAX_CODEX_HEAD_BYTES` of what it holds decoded: no more of it is decoded than that, and nothing is written.
fn head_codex(path: &Path) -> Option<Scanned> {
    let name = path.file_name()?.to_str()?;
    let (stem, packed) = match name.strip_suffix(".jsonl.zst") {
        Some(stem) => (stem, true),
        None => (name.strip_suffix(".jsonl")?, false),
    };
    let (mut file, len, mtime) = open_regular_nofollow(path)?;
    let mut meta_id: Option<String> = None;
    let mut kin = super::kin::Kin::default();
    let mut found_cwd: Option<String> = None;
    let mut first_prompt: Option<String> = None;
    {
        let reader: Box<dyn Read> = if packed {
            Box::new(lico_zstd::Frames::new((&mut file).take(len), u64::MAX).take(MAX_CODEX_HEAD_BYTES))
        } else {
            Box::new((&mut file).take(MAX_CODEX_HEAD_BYTES))
        };
        let reader = BufReader::new(reader);
        for line in reader.lines().take(MAX_SCAN_LINES).flatten() {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            let vtype = v.get("type").and_then(Value::as_str).unwrap_or("");
            if vtype == "session_meta" {
                kin = v.get("payload").map(super::kin::of_codex_meta).unwrap_or_default();
                if let Some(id) = v.pointer("/payload/id").and_then(Value::as_str).filter(|s| valid_provider_session(s)) {
                    meta_id = Some(id.to_string());
                }
                if let Some(c) = v.pointer("/payload/cwd").and_then(Value::as_str).filter(|s| lico_os::rooted(s) && valid_path_shape(s)) {
                    found_cwd = Some(norm_path(c).to_string());
                }
            } else if found_cwd.is_none() {
                if let Some(c) = v.get("cwd").and_then(Value::as_str).filter(|s| lico_os::rooted(s) && valid_path_shape(s)) {
                    found_cwd = Some(norm_path(c).to_string());
                }
            }
            if first_prompt.is_none() {
                if let Some((true, txt)) = codex_msg_text(&v) {
                    if derive_auto_title(&txt).is_some() {
                        first_prompt = Some(txt);
                    }
                } else if vtype == "event_msg" && v.pointer("/payload/type").and_then(Value::as_str) == Some("user_message") {
                    if let Some(m) = v.pointer("/payload/message").and_then(Value::as_str) {
                        if !is_codex_system_text(m) && derive_auto_title(m).is_some() {
                            first_prompt = Some(m.to_string());
                        }
                    }
                }
            }
            if found_cwd.is_some() && first_prompt.is_some() && meta_id.is_some() {
                break;
            }
        }
    }
    let cwd = found_cwd?;
    let prov_sid = meta_id.or_else(|| codex_stem_id(stem))?;
    let title = clean_title(first_prompt.as_deref().unwrap_or(""), "codex", &prov_sid);
    let updated_at = if packed { mtime } else { said_at(&mut file, len, mtime) };
    Some((prov_sid, cwd, title, updated_at, path.to_path_buf(), kin))
}

fn slot(kind: Kind, home: &Path) -> Arc<Mutex<Home>> {
    static HOMES: OnceLock<Mutex<HashMap<(Kind, PathBuf), Arc<Mutex<Home>>>>> = OnceLock::new();
    let mut homes = HOMES.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    let key = (kind, home.to_path_buf());
    if homes.len() >= MAX_HOMES && !homes.contains_key(&key) {
        homes.retain(|_, slot| Arc::strong_count(slot) > 1); // a home nobody holds is built again when it is asked for
    }
    homes.entry(key).or_default().clone()
}

/// The records of one home, after the incremental pass. The home's index is behind a lock of its own: a call waits at most for one pass of the same home.
fn read(kind: Kind, home: &Path) -> Found {
    let slot = slot(kind, home);
    let mut index = slot.lock().unwrap_or_else(PoisonError::into_inner);
    let (listed, cut) = list(kind, home, LIST_MAX);
    match kind {
        Kind::Claude => index.update(listed, cut, &head_claude),
        Kind::Codex => index.update(listed, cut, &head_codex),
    };
    index.read()
}

pub(super) fn claude_home(home: &Path) -> Found {
    read(Kind::Claude, home)
}

pub(super) fn codex_home(home: &Path) -> Found {
    read(Kind::Codex, home)
}

/// The homes of this machine that hold chats the host lists: the managed accounts' (not an ssh account's: that home is on the other machine) and the provider's own where it is on.
fn local_homes(shared: &Shared, port: &dyn AccountsPort) -> Vec<(Kind, PathBuf)> {
    let mut homes = Vec::new();
    for account in port.snapshot(shared) {
        if let (None, Some(kind), Some(provider_home)) = (&account.ssh_host, Kind::of(&account.provider), account.provider_home) {
            homes.push((kind, provider_home));
        }
    }
    for kind in [Kind::Claude, Kind::Codex] {
        if crate::native::enabled(shared, kind.word()) {
            if let Some(home) = crate::native::home(shared, kind.word()) {
                homes.push((kind, home));
            }
        }
    }
    homes
}

/// Build the indexes of the homes that exist, on a thread of its own, newest page of turn counts included, so that the first call of the window finds them ready. A call never waits for this
/// thread longer than for one pass of one home (their locks are the same).
pub fn prewarm(shared: &Arc<Shared>, port: Arc<dyn AccountsPort>) {
    let shared = shared.clone();
    let _ = std::thread::Builder::new().name("chat-index".into()).spawn(move || {
        for (kind, home) in local_homes(&shared, port.as_ref()) {
            let mut found = read(kind, &home).found;
            found.sort_by(|a, b| b.3.cmp(&a.3));
            for rec in found.iter().take(WARM_TURNS) {
                let _ = super::turns::count(kind.word(), &rec.4);
            }
        }
    });
}

/// What the Chats list holds of the home `home` of `provider`: its cards, the records of sub-agents that are no card, and whether older records were left out of the index. What
/// `lico records chats` counts (`M25-P34`); `None` for a provider whose records the list does not read.
pub fn list_size(provider: &str, home: &Path) -> Option<(usize, usize, bool)> {
    let found = read(Kind::of(provider)?, home);
    let cards = chats_among(&found.found);
    Some((cards, found.found.len() - cards, found.left_out))
}

/// How many chats the provider's own home holds, for `account.list` (`None` when there is no such home).
pub fn count_of(shared: &Shared, provider: &str) -> Option<usize> {
    let (kind, home) = (Kind::of(provider)?, crate::native::home(shared, provider)?);
    Some(chats_among(&read(kind, &home).found))
}

/// How many of the records are chats of the list: the record of a sub-agent is none (`kin.rs`).
pub(super) fn chats_among(found: &[Scanned]) -> usize {
    found.iter().filter(|rec| !rec.5.sub).count()
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/index__tests.rs"]
mod tests;
