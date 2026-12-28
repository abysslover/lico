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
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::fs;
    use std::time::{Duration, UNIX_EPOCH};

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lico_index_{tag}_{}", lico_util::random::random_hex(6)));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn at(path: &Path, secs: u64) {
        fs::File::options().write(true).open(path).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
    }

    fn claude_record(home: &Path, folder: &str, sid: &str, cwd: &str, prompt: &str, mtime: u64) -> PathBuf {
        let dir = home.join("projects").join(folder);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{sid}.jsonl"));
        fs::write(&path, format!("{{\"type\":\"user\",\"cwd\":\"{cwd}\",\"message\":{{\"role\":\"user\",\"content\":\"{prompt}\"}}}}\n")).unwrap();
        at(&path, mtime);
        path
    }

    fn ids(read: &Found) -> Vec<String> {
        let mut found = read.found.clone();
        found.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0)));
        found.into_iter().map(|s| s.0).collect()
    }

    /// An update with a counter of the heads it was asked to read.
    fn counted_update(home: &mut Home, dir: &Path, kind: Kind) -> usize {
        let (listed, cut) = list(kind, dir, LIST_MAX);
        let opened = Cell::new(0usize);
        let reads = home.update(listed, cut, &|p| {
            opened.set(opened.get() + 1);
            match kind {
                Kind::Claude => head_claude(p),
                Kind::Codex => head_codex(p),
            }
        });
        assert_eq!(reads, opened.get(), "the count says what was opened");
        reads
    }

    #[test]
    fn a_bound_that_was_asked_for_stays_between_one_record_and_the_most() {
        assert_eq!((super::super::bounded(0), super::super::bounded(2500), super::super::bounded(usize::MAX)), (1, 2500, MAX_SCAN_FILES));
    }

    #[test]
    fn the_newest_are_kept_a_tie_is_broken_by_the_path_and_the_rest_is_said_to_be_left_out() {
        let stamp = |secs| Stamp { size: 1, secs, nanos: 0 };
        let many: Vec<Listed> = (0..MAX_SCAN_FILES + 3).map(|n| (PathBuf::from(format!("/h/{n:07}")), stamp(10 + n as i64))).collect();
        let (kept, left_out) = newest(many, false);
        assert_eq!(kept.len(), MAX_SCAN_FILES);
        assert!(left_out, "three files were not kept");
        assert_eq!(kept[0].0, PathBuf::from(format!("/h/{:07}", MAX_SCAN_FILES + 2)), "the newest first");
        assert!(kept.iter().all(|(p, _)| p != &PathBuf::from("/h/0000000")), "the oldest are the ones left out");
        let tie: Vec<Listed> = (0..=MAX_SCAN_FILES).rev().map(|n| (PathBuf::from(format!("/h/{n:07}")), stamp(5))).collect();
        let (kept, left_out) = newest(tie, false);
        assert!(left_out && kept.len() == MAX_SCAN_FILES);
        assert!(kept.iter().all(|(p, _)| p != &PathBuf::from(format!("/h/{MAX_SCAN_FILES:07}"))), "a tie is broken by the path: the last path is the one left out");
        let few = vec![(PathBuf::from("/h/b"), stamp(5)), (PathBuf::from("/h/a"), stamp(5))];
        assert_eq!(newest(few.clone(), false).1, false, "all of them fit: nothing is left out");
        assert!(newest(few, true).1, "a listing that was cut says so even when what it found fits");
    }

    #[test]
    fn an_unchanged_record_is_not_opened_again_a_grown_one_is_a_new_one_is_and_a_removed_one_goes() {
        let home = scratch("incremental");
        let old = claude_record(&home, "p", "cl-old", "/work/one", "old question", 1_000);
        claude_record(&home, "p", "cl-mid", "/work/two", "mid question", 2_000);
        let mut index = Home::default();
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 2, "the first pass opens both");
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 0, "nothing changed: nothing is opened");
        assert_eq!(ids(&index.read()), ["cl-mid", "cl-old"]);

        claude_record(&home, "q", "cl-new", "/work/one", "new question", 3_000);
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1, "only the new record is opened");
        assert_eq!(ids(&index.read()), ["cl-new", "cl-mid", "cl-old"]);

        claude_record(&home, "p", "cl-old", "/work/one", "an older question that was edited and is longer now", 1_000);
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1, "a record whose size changed is opened again");
        let title = index.read().found.into_iter().find(|s| s.0 == "cl-old").unwrap().2;
        assert!(title.starts_with("an older question"), "{title}");

        let same_size = fs::read_to_string(&old).unwrap().replace("an older", "a newer!");
        assert_eq!(same_size.len(), fs::read_to_string(&old).unwrap().len());
        fs::write(&old, same_size).unwrap();
        at(&old, 1_001);
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1, "a record whose time changed is opened again, whatever its size");

        fs::remove_file(&old).unwrap();
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 0);
        assert_eq!(ids(&index.read()), ["cl-new", "cl-mid"], "a removed record goes");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_file_that_is_no_chat_is_remembered_and_not_opened_again_until_it_changes() {
        let home = scratch("nochat");
        let dir = home.join("projects").join("p");
        fs::create_dir_all(&dir).unwrap();
        let broken = dir.join("cl-broken.jsonl");
        fs::write(&broken, "not json at all\n").unwrap();
        claude_record(&home, "p", "cl-ok", "/work/x", "a question", 5_000);
        let mut index = Home::default();
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 2);
        assert_eq!(ids(&index.read()), ["cl-ok"], "a file without a folder is no chat");
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 0, "and it is not read again while it is the same");
        fs::write(&broken, "{\"cwd\":\"/work/x\",\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"now it is one\"}}\n").unwrap();
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1);
        assert_eq!(ids(&index.read()).len(), 2, "once it has a folder it is a chat");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn only_jsonl_files_are_records_and_a_link_is_never_followed() {
        let home = scratch("jsonl");
        claude_record(&home, "p", "cl-real", "/work/x", "a question", 5_000);
        let dir = home.join("projects").join("p");
        for n in 0..50 {
            fs::write(dir.join(format!("note-{n}.txt")), "x").unwrap();
        }
        fs::write(dir.join("cl-packed.jsonl.zst"), lico_zstd::testing::fixture("codex_one")).unwrap(); // only Codex compresses its records
        fs::write(home.join("projects").join("stray.jsonl"), "{}\n").unwrap(); // a file straight in `projects`: no folder level, no record
        let nested = dir.join("cl-real").join("subagents");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("agent-1.jsonl"), "{}\n").unwrap(); // deeper than a Claude record lives: not listed
        let elsewhere = scratch("elsewhere");
        claude_record(&elsewhere, "q", "cl-outside", "/work/y", "outside", 9_000);
        lico_os::unix::fs::symlink(elsewhere.join("projects").join("q"), home.join("projects").join("linked")).unwrap();
        lico_os::unix::fs::symlink(elsewhere.join("projects").join("q").join("cl-outside.jsonl"), dir.join("cl-link.jsonl")).unwrap();
        let (listed, cut) = list(Kind::Claude, &home, LIST_MAX);
        let names: Vec<String> = listed.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["cl-real.jsonl"], "neither a linked folder, a linked file, another extension nor another depth is listed");
        assert!(!cut);
        let none = list(Kind::Claude, &home.join("absent"), LIST_MAX);
        assert!(none.0.is_empty() && !none.1, "a missing home is empty");
        fs::remove_dir_all(&home).unwrap();
        fs::remove_dir_all(&elsewhere).unwrap();
    }

    #[test]
    fn a_codex_home_is_walked_down_the_dated_folders_and_the_listing_stops_at_its_bound() {
        let home = scratch("codex");
        let day = home.join("sessions").join("2026").join("11").join("12");
        fs::create_dir_all(&day).unwrap();
        for n in 0..5 {
            fs::write(day.join(format!("rollout-2026-11-12T10-00-0{n}-th-{n}.jsonl")), "{}\n").unwrap();
        }
        fs::write(day.join("history.db"), "x").unwrap();
        let too_deep = home.join("sessions").join("a").join("b").join("c").join("d").join("e").join("f");
        fs::create_dir_all(&too_deep).unwrap();
        fs::write(too_deep.join("rollout-deep.jsonl"), "{}\n").unwrap();
        let (listed, cut) = list(Kind::Codex, &home, LIST_MAX);
        assert_eq!((listed.len(), cut), (5, false), "five records; the other file and the one below the depth bound are not listed");
        let (listed, cut) = list(Kind::Codex, &home, 3);
        assert_eq!((listed.len(), cut), (3, true), "a listing that hits its bound says so");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_heads_give_the_session_the_folder_and_the_first_question_and_a_codex_thread_may_be_named_by_its_file() {
        let home = scratch("heads");
        let c = claude_record(&home, "p", "cl-1", "/work/a/", "what is the plan", 1_000);
        let (sid, cwd, title, mtime, path, _) = head_claude(&c).unwrap();
        assert_eq!((sid.as_str(), cwd.as_str(), mtime, &path), ("cl-1", "/work/a", 1_000, &c), "the folder has no trailing slash");
        assert!(title.starts_with("what is the plan"), "{title}");
        let bad = home.join("projects").join("p").join("-bad.jsonl");
        fs::write(&bad, fs::read(&c).unwrap()).unwrap();
        assert!(head_claude(&bad).is_none(), "a name that is no session id is no chat");

        let day = home.join("sessions");
        fs::create_dir_all(&day).unwrap();
        let x = day.join("rollout-2026-11-12T10-00-00-019a7654-1234-7000-8000-abcdef123456.jsonl");
        fs::write(&x, "{\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/work/b\"}}\n{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"fix the sidebar\"}}\n").unwrap();
        let (sid, cwd, title, ..) = head_codex(&x).unwrap();
        assert_eq!((sid.as_str(), cwd.as_str()), ("019a7654-1234-7000-8000-abcdef123456", "/work/b"), "no id in the meta record: the file name has it");
        assert!(title.starts_with("fix the sidebar"), "{title}");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_command_its_output_and_orcas_wake_up_are_no_first_question_in_the_head_of_a_chat() {
        let home = scratch("injected");
        let wake_up = "You have 1 orchestration message. Run `orca orchestration check --terminal term_1`.";
        let command = "<command-name>/model</command-name>\n            <command-message>model</command-message>\n            <command-args></command-args>";
        let user = |cwd: Option<&str>, text: &str| {
            let mut v = serde_json::json!({"type": "user", "message": {"role": "user", "content": text}});
            if let Some(cwd) = cwd {
                v["cwd"] = serde_json::json!(cwd);
            }
            v.to_string()
        };
        let dir = home.join("projects").join("p");
        fs::create_dir_all(&dir).unwrap();
        let head = [user(Some("/work/a"), command), user(None, "<local-command-stdout>Kept model as `Sonnet`</local-command-stdout>"), user(None, wake_up)];
        let only = dir.join("cl-only.jsonl");
        fs::write(&only, head.join("\n") + "\n").unwrap();
        assert_eq!(head_claude(&only).unwrap().2, "claude (cl-only)", "nothing of the person's in it: the provider and the id");
        let asked = dir.join("cl-asked.jsonl");
        fs::write(&asked, head.join("\n") + "\n" + &user(None, "plan the release") + "\n").unwrap();
        assert!(head_claude(&asked).unwrap().2.starts_with("plan the release"), "the first thing the person said is the title");

        let day = home.join("sessions");
        fs::create_dir_all(&day).unwrap();
        let x = day.join("rollout-2026-11-12T10-00-00-019a7654-1234-7000-8000-abcdef123456.jsonl");
        let codex = |text: &str| serde_json::json!({"type": "event_msg", "payload": {"type": "user_message", "message": text}}).to_string();
        let item = serde_json::json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": wake_up}]}}).to_string();
        fs::write(&x, ["{\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/work/b\"}}".to_string(), item, codex(wake_up), codex("fix the sidebar")].join("\n") + "\n").unwrap();
        assert!(head_codex(&x).unwrap().2.starts_with("fix the sidebar"), "the wake-up sentence typed into the terminal is no question, as a record or as an event");
        fs::remove_dir_all(&home).unwrap();
    }

    /// The id of the records the real `zstd` program made (`make-zstd-fixtures`): `session_meta` names it, the folder is `/work/proj`.
    const PACKED_ID: &str = "0f3a9c52-1111-4222-8333-444455556666";

    /// The frames of the fixture `fixture` as the compressed record of Codex conversation `id`, on day `day` of the sessions tree of `home`.
    fn packed_record(home: &Path, day: &str, id: &str, bytes: &[u8]) -> PathBuf {
        let dir = home.join("sessions").join("2026").join("11").join(day);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("rollout-2026-11-{day}T10-00-00-{id}.jsonl.zst"));
        fs::write(&path, bytes).unwrap();
        path
    }

    /// What the frames of the fixture `name` decode to.
    fn decoded(name: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        lico_zstd::Frames::new(lico_zstd::testing::fixture(name), u64::MAX).read_to_end(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn a_compressed_codex_record_is_a_card_with_the_head_its_plain_form_gives_and_a_plain_one_of_the_same_name_is_listed_in_its_place() {
        let home = scratch("packed");
        let packed = packed_record(&home, "01", PACKED_ID, lico_zstd::testing::fixture("codex_one"));
        let alone = scratch("packed_plain");
        let plain = alone.join(format!("rollout-2026-11-01T10-00-00-{PACKED_ID}.jsonl"));
        fs::write(&plain, decoded("codex_one")).unwrap();
        let (sid, cwd, title, _, path, kin) = head_codex(&packed).unwrap();
        let (plain_sid, plain_cwd, plain_title, _, _, plain_kin) = head_codex(&plain).unwrap();
        assert_eq!((sid.as_str(), cwd.as_str(), path), (PACKED_ID, "/work/proj", packed.clone()));
        assert!(title.starts_with("a secret question"), "{title}");
        assert_eq!((sid, cwd, title, kin), (plain_sid, plain_cwd, plain_title, plain_kin), "the record gives the same head compressed or not");

        let both = "2f3a9c52-1111-4222-8333-444455556666";
        let twin = packed_record(&home, "02", both, lico_zstd::testing::fixture("codex_one"));
        fs::write(twin.with_extension(""), decoded("codex_one")).unwrap(); // Codex writes a plain file again when the conversation goes on
        packed_record(&home, "03", "3f3a9c52-1111-4222-8333-444455556666", lico_zstd::testing::fixture("codex_one"));
        let (listed, cut) = list(Kind::Codex, &home, LIST_MAX);
        let mut names: Vec<String> = listed.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        assert!(!cut);
        assert_eq!(
            names,
            [
                format!("rollout-2026-11-01T10-00-00-{PACKED_ID}.jsonl.zst"),
                format!("rollout-2026-11-02T10-00-00-{both}.jsonl"),
                "rollout-2026-11-03T10-00-00-3f3a9c52-1111-4222-8333-444455556666.jsonl.zst".to_string(),
            ],
            "each conversation once: the compressed one whose plain form exists is not listed beside it"
        );
        fs::remove_dir_all(&home).unwrap();
        fs::remove_dir_all(&alone).unwrap();
    }

    #[test]
    fn the_head_of_a_compressed_record_stops_where_the_head_of_a_plain_one_does() {
        let home = scratch("packed_head");
        let record = |id: &str, between: &[String]| {
            let meta = serde_json::json!({"type": "session_meta", "payload": {"id": id, "cwd": "/work/proj"}}).to_string();
            let question = serde_json::json!({"type": "event_msg", "payload": {"type": "user_message", "message": "the first question"}}).to_string();
            let lines: Vec<String> = std::iter::once(meta).chain(between.iter().cloned()).chain(std::iter::once(question)).collect();
            lico_zstd::testing::raw_frame((lines.join("\n") + "\n").as_bytes())
        };
        let put = |id: &str, bytes: Vec<u8>| {
            let path = home.join(format!("rollout-2026-11-01T10-00-00-{id}.jsonl.zst"));
            fs::write(&path, bytes).unwrap();
            path
        };
        let filler = serde_json::json!({"type": "turn_context", "payload": {"text": "x".repeat(MAX_CODEX_HEAD_BYTES as usize + 1000)}}).to_string();
        let near = put(PACKED_ID, record(PACKED_ID, &[]));
        assert!(head_codex(&near).unwrap().2.starts_with("the first question"));
        let far_id = "2f3a9c52-1111-4222-8333-444455556666";
        let far = put(far_id, record(far_id, &[filler]));
        let title = head_codex(&far).unwrap().2;
        assert!(title.starts_with("codex (") && !title.contains("first question"), "a question after more than the head's bytes of what the record holds decoded is not reached, as for a plain record: {title}");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_compressed_record_that_is_cut_off_or_no_zstd_or_holds_no_chat_is_no_card_and_is_not_opened_again_until_it_changes() {
        let home = scratch("packed_bad");
        packed_record(&home, "01", PACKED_ID, lico_zstd::testing::fixture("codex_400"));
        let whole = lico_zstd::testing::fixture("codex_400");
        packed_record(&home, "02", "2f3a9c52-1111-4222-8333-444455556666", &whole[..whole.len() / 2]);
        packed_record(&home, "03", "3f3a9c52-1111-4222-8333-444455556666", b"this is not a compressed record at all");
        packed_record(&home, "04", "4f3a9c52-1111-4222-8333-444455556666", lico_zstd::testing::fixture("noise_20k"));
        let mut index = Home::default();
        assert_eq!(counted_update(&mut index, &home, Kind::Codex), 4, "each is opened once");
        assert_eq!(ids(&index.read()), [PACKED_ID], "only the whole record is a chat");
        assert_eq!(counted_update(&mut index, &home, Kind::Codex), 0, "the others are remembered as no chat until they change");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_home_is_read_through_its_registry_slot_and_a_second_read_sees_the_change() {
        let home = scratch("slot");
        claude_record(&home, "p", "cl-a", "/work/a", "first", 1_000);
        assert_eq!(ids(&claude_home(&home)), ["cl-a"]);
        claude_record(&home, "p", "cl-b", "/work/a", "second", 2_000);
        let again = claude_home(&home);
        assert_eq!(ids(&again), ["cl-b", "cl-a"]);
        assert!(!again.left_out);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn touching_a_claude_jsonl_mtime_or_appending_metadata_does_not_advance_updated_at_past_last_spoken() {
        let home = scratch("resume_touch");
        let dir = home.join("projects").join("p");
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("cl-old.jsonl");
        let newer = dir.join("cl-newer.jsonl");
        let old_ts = lico_util::time::parse_iso8601_ts("2026-10-01T10:00:00Z").unwrap();
        let newer_ts = lico_util::time::parse_iso8601_ts("2026-11-01T10:00:00Z").unwrap();
        fs::write(&old, "{\"type\":\"user\",\"cwd\":\"/work/a\",\"timestamp\":\"2026-10-01T09:59:00Z\",\"message\":{\"role\":\"user\",\"content\":\"old task\"}}\n{\"type\":\"assistant\",\"timestamp\":\"2026-10-01T10:00:00Z\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"done\"}]}}\n").unwrap();
        fs::write(&newer, "{\"type\":\"user\",\"cwd\":\"/work/a\",\"timestamp\":\"2026-11-01T10:00:00Z\",\"message\":{\"role\":\"user\",\"content\":\"newer task\"}}\n").unwrap();
        at(&old, old_ts);
        at(&newer, newer_ts);
        let mut index = Home::default();
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 2);
        assert_eq!(ids(&index.read()), ["cl-newer", "cl-old"]);
        // Simulate `claude --resume`: touch mtime and append a cost-state line with a much later timestamp.
        let mut body = fs::read_to_string(&old).unwrap();
        body.push_str("{\"type\":\"cost-state\",\"timestamp\":\"2026-12-28T05:00:00Z\",\"totalCostUSD\":0.1}\n");
        fs::write(&old, body).unwrap();
        at(&old, newer_ts + 86_400 * 50);
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1, "only touched file is re-read");
        assert_eq!(counted_update(&mut index, &home, Kind::Claude), 0, "subsequent read hits cache");
        let read = index.read();
        let old_entry = read.found.iter().find(|r| r.0 == "cl-old").unwrap();
        assert_eq!(old_entry.3, old_ts, "updated_at remains last spoken timestamp despite newer mtime");
        assert_eq!(ids(&read), ["cl-newer", "cl-old"], "old chat stays below newer spoken chat");
        fs::remove_dir_all(&home).unwrap();
    }
}
