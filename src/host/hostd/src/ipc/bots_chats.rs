//! The index of the conversations of this machine, in the host (`M25-P28c-4b`): what a search of a Bot's conversations is told by it, and the build that keeps it fresh.
//!
//! `hist_corpus` is what the index is on disk and what it can tell. This file lists the conversations the Chats list holds, stamps each by the size and the time of change of its record (the store of an agy
//! conversation together with its log), plans a search (`plan`: which conversations the index rules out, which it names, which it knows nothing of) and builds the index in the background (`start`,
//! `build_now`). The index NEVER answers: a conversation it keeps is read and judged exactly as before, so a search with the index finds what a search without it finds among the conversations it reads, and in
//! addition the older conversations the index names (a plain search reads only the newest `CHATS_READ` of them).
//!
//! A build runs on a thread of its own at the lowest priority, never inside a call, at most one for a state folder, and not twice within the spacing. It takes the conversations that are not in a unit of the
//! manifest as they are now (new ones, ones that were written since), reads each one's said text as far as `hist_corpus::READ_BYTES`, and puts them oldest first in units of `hist_corpus::UNIT_BYTES` of text: a
//! unit that is full is sealed and never changed, the rest are in the open unit, which every build makes again from its side file and the new texts. The units are written first and the manifest last, by a
//! rename: a build that does not end changes nothing a search sees, and the units an older manifest named are swept at the start of the next build (a search may be using them).
//! A record that a search refuses as too long (over `SEARCH_FILE`) is read by the build once more, as a stream cut into pieces of 32 MiB, up to `BIG_FILE` (`M25-P28e`, `bots_pieces`), and is in the table as a
//! document for each piece, each with the text said in it; one that the stream cannot read either is `Long`, as before.
//!
//! When a search starts a build (`wants_build`): there is no index; or the conversations of this machine that the index does not hold, beyond the ones a build had to leave out, are at least 32; or there are some
//! and the index is an hour old; or a unit that holds conversations of the folder could not be used. The environment can make these shorter, for tests that would otherwise wait the whole of them
//! (`LICO_HIST_INDEX_UNIT_BYTES`, `..._YOUNG_MS`, `..._SPACING_MS`, `..._MIN_NEW`, `..._AGE_SECS`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;

use lico_search::bot_find::{self, Terms};
use crate::chats::{self, ChatItem};
use crate::core::Shared;
use lico_search::hist_corpus::{self, Kind, Manifest, Packer, Stamp, Unit};
use lico_search::hist_pieces::Pieces;
use lico_records::{Found, Refusal};
use crate::session::obj;

use super::bots_pieces;

/// Of one conversation that is searched: the newest bytes of what was said, and the longest record file that is opened (counted decoded for a Codex one).
pub(super) const SEARCH_CAP: usize = 256 << 10;
pub(super) const SEARCH_FILE: u64 = 64 << 20;
/// The longest record file that is read as a stream, for the index and for the search the index names it for: the newest of what was said is kept and nothing else, so the memory is the same as for a short one and
/// the time is the pass over the whole record (`M25-P28c-5`). It is the bound of the programs' own readers.
pub(super) const BIG_FILE: u64 = lico_records::MAX_RECORD;
/// What one search may read, in all, of the records that are longer than a search opens (`Way::Huge`), counted by `bots_pieces::piece_cost`: a call stays near its time whatever the archive holds, and says how many
/// records and pieces it left (`Way::Spent`). A Codex rollout counts `CODEX_WEIGHT` times, since it is stored compressed and read decoded.
pub(super) const HUGE_BYTES: u64 = 256 << 20;
pub(super) const CODEX_WEIGHT: u64 = 2;

/// The name of a conversation for `find` to give and `session` to take: `claude:ID`, with `@ACCOUNT` when an account of Lico holds it and not the program's own home.
pub(super) fn handle_of(item: &ChatItem) -> String {
    match item.account.as_deref().filter(|a| crate::native::provider_of(a) != Some(item.provider.as_str())) {
        Some(account) => format!("{}:{}@{account}", item.provider, item.provider_session),
        None => format!("{}:{}", item.provider, item.provider_session),
    }
}

/// Whether a conversation of the Chats list is one a Bot may read: one of this machine (not one reached over ssh) that is not a deleted card.
fn readable(item: &ChatItem) -> bool {
    item.ssh_host.is_none() && !item.deleted
}

/// The conversations of this machine that the Chats list holds with a record, newest first (the Chats list is the one list of them: `find` and `session` cannot disagree with the window).
pub(super) fn listed(shared: &Shared) -> Result<Vec<ChatItem>, &'static str> {
    let request = obj(json!({"all": true, "recorded": true, "agy": true}));
    let mut items: Vec<ChatItem> = chats::collect(shared, &request, &crate::chats_port::HostAccountsPort)?.items.into_iter().filter(readable).collect();
    for item in agy_sessions(shared).into_iter().filter(|item| record_stamp(shared, item).is_some()) {
        let handle = handle_of(&item);
        if !items.iter().any(|other| handle_of(other) == handle) {
            items.insert(items.partition_point(|other| other.updated_at >= item.updated_at), item);
        }
    }
    Ok(items)
}

/// The conversations of agy that sessions of Lico hold, whatever their account. The Chats list has only those somebody typed in at agy's own prompt, for agy keeps a list of these and of no others (M33-P52).
pub(super) fn agy_sessions(shared: &Shared) -> Vec<ChatItem> {
    let sessions = shared.sessions.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let held = sessions.iter().filter_map(|session| {
        let s = session.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if s.purged || s.provider != "agy" {
            return None;
        }
        let account = s.account.clone().filter(|a| crate::native::provider_of(a).is_none());
        let title = s.settings.name.clone().or_else(|| s.auto_title.clone()).unwrap_or_else(|| "agy".into());
        Some(ChatItem {
            provider: "agy".into(), provider_session: s.codex_thread.clone()?, account, account_label: None, ssh_host: None, cwd: s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone()),
            global: s.settings.cwd.is_none(), title, updated_at: s.last_active_at, open_session: Some(s.id.clone()), open_state: Some(if s.state == crate::session::State::Running { "running" } else { "disconnected" }),
            file: None, turns: None, recorded: true, live: None, subagents: 0, deleted: false,
        })
    });
    held.collect()
}

/// The program's own record of a conversation, the newest `cap` bytes of what was said. A record over `file_max` bytes is not opened (a Codex one is counted decoded).
pub(super) fn read_chat(shared: &Shared, item: &ChatItem, cap: usize, file_max: u64) -> Result<Found, Refusal> {
    let program = lico_records::PROGRAMS.iter().find(|p| **p == item.provider).ok_or(Refusal::NotFound)?;
    let home = super::continued::home_for(shared, program, item.account.as_deref()).ok_or(Refusal::NotFound)?;
    if *program == "codex" {
        return lico_records::read_codex_bounded(&home, &item.provider_session, cap, file_max);
    }
    if item.file.as_deref().and_then(|f| std::fs::metadata(f).ok()).is_some_and(|m| m.len() > file_max) {
        return Err(Refusal::TooLarge);
    }
    lico_records::read(program, &home, &item.provider_session, cap)
}

/// How a search reads one conversation: as it always did (`Plain`: the newest `CHATS_READ` of these are read, the newest `SEARCH_CAP` bytes of each), in depth (`Deep`: the index says that every word is
/// somewhere in it, so it is read as far as the index's text goes, whatever its age), or not at all: `Skip` (the index says that it cannot hold every word) and `Long` (the index says that its record is longer
/// than a search opens, which the read that would be made would find out again; it is counted and its title is still looked at). `Huge` is the way of a record longer than a search opens that the index names pieces of
/// (`M25-P28e`): the pieces in `pieces` (bit `k` is piece `k`) are read, in depth, inside the budget of the search (`HUGE_BYTES`), and `left` more that the budget could not pay for are not; `Spent` is the same
/// record when the budget pays for none of them (it is counted and its title is still looked at).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Plain,
    Deep,
    /// The store of what was said has all of it (`said_live`, M33-P52): its record is not opened.
    Kept,
    Skip,
    Long,
    Huge { pieces: u64, left: u8 },
    Spent,
}

/// How the index stood in a search, for the answer: `none` (there is none), `building`, `fresh` (it holds every conversation of the folder), `partial` (it holds some, and the rest were read as before).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub(super) state: &'static str,
    /// Whether a manifest already exists on disk (`false`: genuinely unindexed; `true` with `state == "building"`: index exists and is updating).
    pub(super) ready: bool,
    /// Conversations of the folder that the index holds, ones it does not hold, and held ones that were not read because they cannot hold every word.
    pub(super) covered: usize,
    pub(super) uncovered: usize,
    pub(super) unread: usize,
    /// Units that could not be used (missing, cut or changed: their conversations were read as before) and units that were not reached before the deadline (the same).
    pub(super) unusable: usize,
    pub(super) late: usize,
    /// Why the last build of this machine's index ended without a manifest.
    pub(super) failed: Option<&'static str>,
}

impl Note {
    /// What a search says of the index in one line for the answer: `none (no conversation of this folder is in it)`, `fresh (120 conversations in it, 117 of them not read, 0 not in it)`; what could not be
    /// used and the way the last build ended are said after it.
    pub(super) fn words(&self) -> String {
        let mut text = if self.covered == 0 {
            format!("{} (no conversation of this folder is in it)", self.state)
        } else {
            format!("{} ({} conversations in it, {} of them not read, {} not in it)", self.state, self.covered, self.unread, self.uncovered)
        };
        if self.unusable > 0 {
            text.push_str(&format!("; {} of its parts could not be used", self.unusable));
        }
        if self.late > 0 {
            text.push_str(&format!("; {} of its parts were not reached in time", self.late));
        }
        if let Some(why) = self.failed {
            text.push_str(&format!("; the last build ended with {why}"));
        }
        text
    }
}

/// How the index is made and kept fresh. The host runs `host()`; the tests make the sizes small.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tuning {
    pub(super) unit_bytes: usize,
    /// A record written less than this long ago (nanoseconds) is left out of a build.
    pub(super) young_ns: i64,
    /// The least time between two starts of a build (milliseconds); the conversations that are new at the least to start one; how old an index may be (seconds) before a single new conversation starts one.
    pub(super) spacing_ms: u64,
    pub(super) min_new: usize,
    pub(super) age_secs: u64,
    /// The bytes of records longer than a search opens that one search may read in depth.
    pub(super) huge_bytes: u64,
}

impl Default for Tuning {
    fn default() -> Tuning {
        Tuning { unit_bytes: hist_corpus::UNIT_BYTES, young_ns: 2_000_000_000, spacing_ms: 300_000, min_new: 32, age_secs: 3_600, huge_bytes: HUGE_BYTES }
    }
}

impl Tuning {
    /// What the host runs with: the defaults, or what the environment makes shorter (read once). A value that is not a number, or is longer than the default, is not used.
    pub(super) fn host() -> Tuning {
        static TUNING: OnceLock<Tuning> = OnceLock::new();
        *TUNING.get_or_init(|| Tuning::from_env(|name| std::env::var(name).ok()))
    }

    fn from_env(get: impl Fn(&str) -> Option<String>) -> Tuning {
        let base = Tuning::default();
        let pick = |name: &str, longest: u64, least: u64| get(name).and_then(|v| v.parse::<u64>().ok()).filter(|n| (least..=longest).contains(n)).unwrap_or(longest);
        Tuning {
            unit_bytes: pick("LICO_HIST_INDEX_UNIT_BYTES", base.unit_bytes as u64, 1024) as usize,
            young_ns: pick("LICO_HIST_INDEX_YOUNG_MS", (base.young_ns / 1_000_000) as u64, 0) as i64 * 1_000_000,
            spacing_ms: pick("LICO_HIST_INDEX_SPACING_MS", base.spacing_ms, 0),
            min_new: pick("LICO_HIST_INDEX_MIN_NEW", base.min_new as u64, 1) as usize,
            age_secs: pick("LICO_HIST_INDEX_AGE_SECS", base.age_secs, 0),
            huge_bytes: pick("LICO_HIST_HUGE_BYTES", base.huge_bytes, 0),
        }
    }
}

/// A conversation as a build takes it: the stamp of its record, the time it was last written to (the order units are filled in), and what the caller needs to read it again.
pub(super) struct Candidate<T> {
    pub(super) stamp: Stamp,
    pub(super) at: u64,
    pub(super) item: T,
}

/// What reading a conversation for the index gave: its text as the index holds it, no text (`Big`: it is in the table and never ruled out), no text because the record is longer than a search opens (`Long`: it
/// is in the table, never ruled out, and no search reads it while its record is the one in the table), or nothing now (it is being written: it is left for the next build).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Read {
    Text(Vec<u8>),
    /// A record longer than a search opens, read as a stream and cut into pieces: it is in the table as a document for each piece, with its text or with none (`lico_search::hist_pieces::bound`).
    Pieces(Vec<Option<Vec<u8>>>),
    Big,
    Long,
    Retry,
}

/// The size and the time of change of a regular file (a link is not one).
fn file_pair(path: &Path) -> Option<(u64, i64)> {
    std::fs::symlink_metadata(path).ok().filter(|m| m.file_type().is_file()).map(|m| (m.len(), bot_find::changed_at(&m)))
}

/// The same for the store of an agy conversation together with its log: the sizes added and the later time, because the store may stay as it was while the log grows. A store with no log is the store alone.
fn store_pair(path: &Path) -> Option<(u64, i64)> {
    let (size, at) = file_pair(path)?;
    let mut log = path.as_os_str().to_owned();
    log.push("-wal");
    let (log_size, log_at) = file_pair(Path::new(&log)).unwrap_or((0, 0));
    Some((size.saturating_add(log_size), at.max(log_at)))
}

/// The size and the time of change of the record of a conversation: of the file of a Claude or a Codex one, and of the store of an agy one together with its log.
pub(super) fn record_stamp(shared: &Shared, item: &ChatItem) -> Option<(u64, i64)> {
    if item.provider == "agy" {
        let home = super::continued::home_for(shared, "agy", item.account.as_deref())?;
        return store_pair(&lico_agy_store::store_path(&home, &item.provider_session)?);
    }
    file_pair(item.file.as_deref()?)
}

/// The same of the record at `path`.
pub(super) fn stamp_at(program: &str, path: &Path) -> Option<(u64, i64)> {
    if program == "agy" { store_pair(path) } else { file_pair(path) }
}

/// The stamp of a conversation as it is now: none for one that is held in no folder (no Bot reads it), one with no record on this machine (those that only the store of what was said has say so), or one whose handle a manifest could not hold.
pub(super) fn stamp_of(shared: &Shared, item: &ChatItem) -> Option<Stamp> {
    item.cwd.as_ref().filter(|_| item.recorded)?;
    let (size, mtime_ns) = record_stamp(shared, item)?;
    let handle = handle_of(item);
    hist_corpus::handle_ok(&handle).then_some(Stamp { handle, size, mtime_ns })
}

/// What a read of a conversation gives the index: the text as the index holds it. A record that holds nothing said has an empty text (it can hold no word); one that the program refuses as too long is `Long`, and
/// one that is refused for another reason, or whose text is longer than a unit takes of one conversation, has no text either (`Big`); one that is being written is left for the next build.
fn index_read(result: Result<Found, Refusal>) -> Read {
    match result {
        Ok(found) => hist_corpus::doc_text(found.said.iter().map(|s| s.text.as_str())).map_or(Read::Big, Read::Text),
        Err(Refusal::Empty) => Read::Text(Vec::new()),
        Err(Refusal::Busy) => Read::Retry,
        Err(Refusal::TooLarge) => Read::Long,
        Err(_) => Read::Big,
    }
}

/// What the reading of a record that a search refuses as too long gives the index (`bots_pieces::texts_for_index`: the text of each of its pieces, a piece with nothing said having an empty one); one that is being
/// written is left for the next build; one that is refused again, or cannot be read, is `Long`, so that no search tries it (the read would be made again and fail again).
fn pieces_read(result: Result<Vec<Option<Vec<u8>>>, Refusal>) -> Read {
    match result {
        Ok(texts) => Read::Pieces(texts),
        Err(Refusal::Busy) => Read::Retry,
        Err(_) => Read::Long,
    }
}

/// The text of a conversation for the index as `read` gives it for a bound on the size of the record file (the newest `hist_corpus::READ_BYTES` of what was said): the record is first read as a search reads it
/// (`SEARCH_FILE`), and one that is refused as too long is read again by `pieces`, as a stream cut into pieces.
pub(super) fn read_in_two_stages(read: impl Fn(u64) -> Result<Found, Refusal>, pieces: impl FnOnce() -> Result<Vec<Option<Vec<u8>>>, Refusal>) -> Read {
    match read(SEARCH_FILE) {
        Err(Refusal::TooLarge) => pieces_read(pieces()),
        other => index_read(other),
    }
}

/// The text of a conversation for the index: the newest `hist_corpus::READ_BYTES` of what was said, as `read_chat` gives it, with a record over `SEARCH_FILE` read as a stream cut into pieces.
pub(super) fn read_for_index(shared: &Shared, item: &ChatItem) -> Read {
    read_in_two_stages(|file_max| read_chat(shared, item, hist_corpus::READ_BYTES, file_max), || bots_pieces::texts_for_index(shared, item))
}

static RUNNING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static WARMING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static LAST_START: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
static LAST_FAILED: Mutex<BTreeMap<String, &'static str>> = Mutex::new(BTreeMap::new());

fn locked<T>(lock: &'static Mutex<T>) -> MutexGuard<'static, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn key_of(state: &Path) -> String {
    state.to_string_lossy().into_owned()
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Whether a build of the index kept in this state folder runs now.
pub(super) fn building(state: &Path) -> bool {
    locked(&RUNNING).contains(&key_of(state))
}

/// What a search plans: how each conversation of the folder is read, how the index stood, and whether a build (and a warm-up of the units) is wanted now. The caller starts them, so that a test of the plan starts no thread.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Plan {
    pub(super) ways: Vec<Way>,
    /// Full FM-index piece masks per conversation (non-zero when `Pieces::Named(mask)` was returned by `narrow`), for dynamic early-exit piece reading in `search_in_folder`.
    pub(super) piece_masks: Vec<u64>,
    pub(super) note: Note,
    pub(super) build: bool,
    pub(super) warm: bool,
}

/// Whether a search that found these numbers starts a build. `total` conversations of this machine have a stamp and `uncovered` of them are not in the index; `unusable` units that hold conversations of the
/// folder could not be used.
pub(super) fn wants_build(manifest: Option<&Manifest>, total: usize, uncovered: usize, unusable: usize, now_secs: u64, tune: &Tuning) -> bool {
    let Some(manifest) = manifest else { return total > 0 };
    let new = uncovered.saturating_sub(manifest.left);
    unusable > 0 || new >= tune.min_new || (new > 0 && now_secs.saturating_sub(manifest.built) >= tune.age_secs)
}

/// Plan a search of the conversations at `mine` (positions in `all`, the stamps of every conversation of the list, none for one that cannot be in the index): the units that hold them are asked for the words of
/// the query, and each conversation is left out, named, or read as before. Nothing is read of a record here.
pub(super) fn plan(state: &Path, all: &[Option<Stamp>], mine: &[usize], terms: &Terms, deadline: Instant, tune: &Tuning, now_ms: u64) -> Plan {
    let (manifest, legacy) = match hist_corpus::load_any(state) {
        Some((m, l)) => (Some(m), l),
        None => (None, false),
    };
    let dense: Vec<(usize, Stamp)> = all.iter().enumerate().filter_map(|(i, s)| s.clone().map(|s| (i, s))).collect();
    let mut cover: Vec<Option<(usize, usize)>> = vec![None; all.len()];
    if let Some(manifest) = &manifest {
        let stamps: Vec<Stamp> = dense.iter().map(|(_, s)| s.clone()).collect();
        for ((i, _), at) in dense.iter().zip(hist_corpus::cover_usable(manifest, &stamps, legacy)) {
            cover[*i] = at;
        }
    }
    let uncovered_all = dense.iter().filter(|(i, _)| cover[*i].is_none()).count();
    let cover_mine: Vec<Option<(usize, usize)>> = mine.iter().map(|&i| cover[i]).collect();
    let covered = cover_mine.iter().flatten().count();
    let (mut ways, mut piece_masks, mut unread, mut unusable, mut late) = (vec![Way::Plain; mine.len()], vec![0u64; mine.len()], 0, 0, 0);
    if let Some(manifest) = &manifest {
        let narrowed = hist_corpus::narrow(state, manifest, &cover_mine, terms, deadline);
        let mut budget = tune.huge_bytes;
        for (k, way) in ways.iter_mut().enumerate() {
            *way = if !narrowed.keep[k] {
                Way::Skip
            } else if narrowed.long[k] || narrowed.pieces[k] == Pieces::Unknown {
                Way::Long // a record over the bound of a search whose pieces the index cannot tell apart is not opened by a search
            } else if let Pieces::Named(mask) = narrowed.pieces[k] {
                piece_masks[k] = mask;
                let handle = all[mine[k]].as_ref().map_or("", |s| s.handle.as_str());
                let (paid, left) = bots_pieces::afford(handle, mask, &mut budget); // newest first: the newest records have the budget first
                if paid != 0 {
                    Way::Huge { pieces: paid, left: left as u8 }
                } else {
                    Way::Spent
                }
            } else if narrowed.likely[k] {
                Way::Deep
            } else {
                Way::Plain
            };
        }
        (unread, unusable, late) = (narrowed.ruled_out, narrowed.unusable, narrowed.late);
    }
    let uncovered = mine.len() - covered;
    let state_word = match (building(state), manifest.is_some(), uncovered) {
        (true, _, _) => "building",
        (false, false, _) => "none",
        (false, true, 0) => "fresh",
        (false, true, _) => "partial",
    };
    let failed = locked(&LAST_FAILED).get(&key_of(state)).copied();
    Plan {
        ways,
        piece_masks,
        note: Note { state: state_word, ready: manifest.is_some(), covered, uncovered, unread, unusable, late, failed },
        build: legacy || wants_build(manifest.as_ref(), dense.len(), uncovered_all, unusable, now_ms / 1000, tune),
        warm: late > 0,
    }
}

/// The key of a stamp as `hist_corpus::cover` says two stamps are the same.
fn same_key(s: &Stamp) -> (&str, u64, i64) {
    (&s.handle, s.size, s.mtime_ns)
}

/// What a build puts in the unit for a conversation: its text (`None`: it has none and is never ruled out), the text of each piece of one whose record is longer than a search opens, or the mark of one that no
/// search reads.
enum Put {
    Text(Option<Vec<u8>>),
    Pieces(Vec<Option<Vec<u8>>>),
    Long,
}

/// The documents a conversation of a build already had in the open unit (carried over from its side file), each with its kind and its text: one, or a run of pieces. Or nothing.
type Known = Option<Vec<(Kind, Vec<u8>)>>;

/// What a conversation that a build carries over from the open unit is put in the new unit as: none for a run that is not one document, or one run of pieces whole (the manifest does not hold others).
/// When migrating from a legacy manifest (`legacy == true`), `Big` and `Long` entries are dropped so they are re-read under the new rules (`M33-P32`).
fn put_of(mut group: Vec<(Kind, Vec<u8>)>, legacy: bool) -> Option<Put> {
    if let Kind::Piece { of, .. } = group.first()?.0 {
        let whole = group.len() == usize::from(of) && group.iter().enumerate().all(|(k, (kind, _))| matches!(kind, Kind::Piece { k: at, of: n, .. } if usize::from(*at) == k && *n == of));
        return whole.then(|| Put::Pieces(group.into_iter().map(|(kind, text)| kind.has_text().then_some(text)).collect()));
    }
    if group.len() != 1 {
        return None;
    }
    match group.remove(0) {
        (Kind::Text, text) => Some(Put::Text(Some(text))),
        (Kind::Big, _) if !legacy => Some(Put::Text(None)),
        (Kind::Long, _) if !legacy => Some(Put::Long),
        _ => None,
    }
}

/// Make the index for the conversations of `list`, on this thread: the units, then the manifest. `now_ns` is the time the records are judged young by; `read` gives the text of a conversation and `restamp` its
/// stamp now (a conversation that was written while it was read is left for the next build); `cancelled` is asked before each conversation and before the manifest is written (`cancelled` as the error: nothing was
/// written that a search could see).
///
/// What is kept of the manifest before: the sealed units that are whole (never changed; on a legacy upgrade, sealed units containing `Big`/`Long` are rebuilt so old `b`/`l` entries are re-read), and the texts
/// of the open unit for the conversations whose record is still the one it was read from. The rest of the list (conversations that are new, written since, or held by a unit that could not be used) is read,
/// and everything is put in units oldest first. When nothing is new and nothing was lost, the units stay as they are and only the time of the index moves.
pub(super) fn build_now<T>(
    state: &Path,
    tune: &Tuning,
    now_ns: i64,
    list: Vec<Candidate<T>>,
    read: &dyn Fn(&T) -> Read,
    restamp: &dyn Fn(&T) -> Option<Stamp>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Manifest, &'static str> {
    let dir = hist_corpus::make_dir(state)?;
    let (old, legacy) = match hist_corpus::load_any(state) {
        Some((m, l)) => (Some(m), l),
        None => (None, false),
    };
    hist_corpus::sweep(&dir, old.as_ref());
    let (stamp_ns, built) = (now_ns.max(0) as u64, (now_ns.max(0) / 1_000_000_000) as u64);
    let current: HashSet<(&str, u64, i64)> = list.iter().map(|c| same_key(&c.stamp)).collect();
    let (mut sealed, mut open, mut intact) = (Vec::new(), None::<Unit>, !legacy);
    let mut carried: HashMap<(String, u64, i64), Vec<(Kind, Vec<u8>)>> = HashMap::new();
    for unit in old.iter().flat_map(|m| m.units.iter()) {
        if cancelled() {
            return Err("cancelled");
        }
        if !hist_corpus::warm(state, unit) {
            intact = false;
        } else if unit.sealed {
            if !legacy || !unit.docs.iter().any(|d| matches!(d.kind, Kind::Big | Kind::Long)) {
                sealed.push(unit.clone());
            } else {
                intact = false;
            }
        } else if let Some(texts) = hist_corpus::read_open_text(&dir, unit) {
            let mut kept = 0usize;
            for (doc, text) in unit.docs.iter().zip(texts).filter(|(doc, _)| current.contains(&same_key(&doc.stamp))) {
                carried.entry((doc.stamp.handle.clone(), doc.stamp.size, doc.stamp.mtime_ns)).or_default().push((doc.kind, text));
                kept += 1;
            }
            intact &= kept == unit.docs.len();
            open = Some(unit.clone());
        } // an open unit whose side file is lost is not carried: its conversations that are still listed have no text in `todo` and are read again
    }
    let stamps: Vec<Stamp> = list.iter().map(|c| c.stamp.clone()).collect();
    let cover = hist_corpus::cover(&Manifest { built: 0, left: 0, units: sealed.clone() }, &stamps);
    let mut todo: Vec<(Candidate<T>, Known)> = Vec::new();
    for cand in list.into_iter().zip(cover).filter(|(_, held)| held.is_none()).map(|(cand, _)| cand) {
        let text = carried.remove(&(cand.stamp.handle.clone(), cand.stamp.size, cand.stamp.mtime_ns));
        todo.push((cand, text));
    }
    if intact && todo.iter().all(|(_, text)| text.is_some()) {
        let manifest = Manifest { built, left: 0, units: sealed.into_iter().chain(open).collect() };
        hist_corpus::store(&dir, &manifest)?;
        return Ok(manifest);
    }
    todo.sort_by(|a, b| a.0.at.cmp(&b.0.at).then_with(|| a.0.stamp.handle.cmp(&b.0.stamp.handle)));
    let (mut units, mut packer, mut made, mut left) = (sealed, Packer::new(tune.unit_bytes), 0usize, 0usize);
    for (cand, text) in todo {
        if cancelled() {
            return Err("cancelled");
        }
        let put = match text.and_then(|g| put_of(g, legacy)) {
            Some(put) => put,
            None if cand.stamp.mtime_ns > now_ns - tune.young_ns => {
                left += 1; // written a moment ago: it could be written again in the same tick of the clock and keep its time
                continue;
            }
            None => {
                let got = read(&cand.item);
                let same = || restamp(&cand.item).as_ref() == Some(&cand.stamp);
                match got {
                    Read::Text(text) if same() => Put::Text(Some(text)),
                    Read::Pieces(texts) if same() => Put::Pieces(texts),
                    Read::Big if same() => Put::Text(None),
                    Read::Long if same() => Put::Long,
                    _ => {
                        left += 1; // being written, or written since it was listed
                        continue;
                    }
                }
            }
        };
        match put {
            Put::Text(text) => packer.push(cand.stamp, text),
            Put::Pieces(texts) => packer.push_pieces(cand.stamp, texts),
            Put::Long => packer.push_long(cand.stamp),
        }
        if packer.full() {
            units.push(packer.flush(&dir, stamp_ns, made, true)?);
            made += 1;
        }
    }
    if !packer.is_empty() {
        units.push(packer.flush(&dir, stamp_ns, made, false)?);
    }
    if cancelled() {
        return Err("cancelled");
    }
    let manifest = Manifest { built, left, units };
    hist_corpus::store(&dir, &manifest)?;
    Ok(manifest)
}

/// Bring every unit of `manifest` into memory and open it once, so that the searches that follow find them ready (a unit is opened and checked whole once in the life of the process, and one whose pages are
/// not in the page cache is read in order first: touched page by page, as a search touches it, a cold disk takes longer than a search may).
fn warm_units(state: &Path, manifest: &Manifest) {
    for unit in &manifest.units {
        hist_corpus::warm(state, unit);
    }
}

/// Takes a state folder out of a set of the ones that are being worked on when it goes out of scope, a panic of the thread included.
struct Working(&'static Mutex<BTreeSet<String>>, String);

impl Drop for Working {
    fn drop(&mut self) {
        locked(self.0).remove(&self.1);
    }
}

/// The right to run a build in this state folder now: none when one runs, or when the last start was within the spacing. The value gives the right back when it goes out of scope.
fn claim(key: &str, now_ms: u64, spacing_ms: u64) -> Option<Working> {
    let (mut running, mut last) = (locked(&RUNNING), locked(&LAST_START));
    if running.contains(key) || last.get(key).is_some_and(|before| now_ms.saturating_sub(*before) < spacing_ms) {
        return None;
    }
    running.insert(key.to_string());
    last.insert(key.to_string(), now_ms);
    Some(Working(&RUNNING, key.to_string()))
}

/// Start a build on a thread of its own, unless one runs for this state folder or the last start was within the spacing. True when it started.
pub(super) fn start(shared: &Arc<Shared>, state: &Path, tune: &Tuning, now_ms: u64, list: Vec<Candidate<ChatItem>>) -> bool {
    let (for_text, for_stamp) = (shared.clone(), shared.clone());
    start_with(state, tune, now_ms, list, move |item| read_for_index(&for_text, item), move |item| stamp_of(&for_stamp, item))
}

/// `start`, with the way a conversation is read and stamped given (the tests give their own).
fn start_with<T: Send + 'static>(
    state: &Path,
    tune: &Tuning,
    now_ms: u64,
    list: Vec<Candidate<T>>,
    read: impl Fn(&T) -> Read + Send + 'static,
    restamp: impl Fn(&T) -> Option<Stamp> + Send + 'static,
) -> bool {
    let key = key_of(state);
    let Some(working) = claim(&key, now_ms, tune.spacing_ms) else { return false };
    let (state, tune) = (state.to_path_buf(), *tune);
    let spawned = std::thread::Builder::new().name("bot-hist-index".into()).spawn(move || {
        let _working = working;
        lico_search::lower_priority();
        let now_ns = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i64);
        match build_now(&state, &tune, now_ns, list, &read, &restamp, &|| false) {
            Ok(manifest) => {
                locked(&LAST_FAILED).remove(&key);
                warm_units(&state, &manifest);
            }
            Err(code) => {
                locked(&LAST_FAILED).insert(key, code);
            }
        }
    });
    spawned.is_ok()
}

/// Open the units of the index on a thread of its own, unless that is being done for this state folder. True when it started.
pub(super) fn warm(state: &Path) -> bool {
    let owned: PathBuf = state.to_path_buf();
    warm_with(state, move || {
        if let Some(manifest) = hist_corpus::load(&owned) {
            warm_units(&owned, &manifest);
        }
    })
}

/// `warm`, with the work of the thread given (the tests give their own): the right to work for this state folder, the thread of its own and the least share of the processor are kept here.
fn warm_with(state: &Path, work: impl FnOnce() + Send + 'static) -> bool {
    let key = key_of(state);
    if !locked(&WARMING).insert(key.clone()) {
        return false;
    }
    let working = Working(&WARMING, key);
    std::thread::Builder::new()
        .name("bot-hist-warm".into())
        .spawn(move || {
            let _working = working;
            lico_search::lower_priority();
            work();
        })
        .is_ok()
}

/// What a search does after it has read, for the plan it made: it starts a build when the plan wants one (`list` gives the conversations to put in it, and is asked only then) and has the units opened when the
/// search could not reach every one in time. Gives back whether a build started and whether the units are being opened.
pub(super) fn follow(shared: &Arc<Shared>, state: &Path, tune: &Tuning, now_ms: u64, plan: &Plan, list: impl FnOnce() -> Vec<Candidate<ChatItem>>) -> (bool, bool) {
    let build = plan.build && start(shared, state, tune, now_ms, list());
    let units = plan.warm && warm(state);
    (build, units)
}

/// The candidates for a build among `items` (the whole list, `stamps` in the same order): the ones that have a stamp.
pub(super) fn candidates(items: &[ChatItem], stamps: &[Option<Stamp>]) -> Vec<Candidate<ChatItem>> {
    items.iter().zip(stamps).filter_map(|(item, stamp)| stamp.clone().map(|stamp| Candidate { stamp, at: item.updated_at, item: item.clone() })).collect()
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/bots_chats_tests.rs"]
mod tests;
