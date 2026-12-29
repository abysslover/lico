//! Full-pagination chat discovery (`session.chats`, zero top-N truncation) and
//! resumed-transcript seeding (`resume_id` on `session.create`) across `claude` and `codex`
//! for both local and `[ssh: <host>]` accounts (`M07-P03`).

mod agy;
pub mod archived;
pub mod agy_history;
pub mod follow;
mod held;
pub mod helpers;
mod index;
pub mod kept;
mod kin;
mod last_said;
mod latest;
mod live;
mod model;
pub use model::Last;
mod others;
mod seed;
mod swarm;
mod turns;
mod went_on;

/// What a scan of one transcript file finds: provider session id, directory, title, when it was last spoken in, the file itself, and what it says of sub-agents (`kin.rs`).
type Scanned = (String, String, String, u64, PathBuf, kin::Kin);

pub use index::{count_of, list_size, prewarm};
pub use latest::latest_chat;
pub use swarm::{swarm_of, Swarm, Worker};
pub use went_on::{begun_by_lico, records_of, went_on_in, Begun, Record, WentOn};
pub use others::{others, sentence};
pub use seed::{seed_resumed_transcript, show_turns, show_whole};

use std::collections::HashMap;
use lico_os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{json, Map, Value};

use crate::port::AccountsPort;
use lico_core::core::{Reply, Shared};
use lico_host_fs::folder_check::check_folder;
use lico_core::wire::{derive_auto_title, MAX_NAME};
use lico_util::shape::refused_char;
use lico_util::flags::{O_NOFOLLOW, O_NONBLOCK};
use lico_util::shape::valid_provider_session;
use lico_core::session::{obj, State};

pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_LIMIT: usize = 100;
/// The most records of one home the index keeps (the newest) and a listing walks (`M25-P35`, the owner's word of 2026-12-01: almost no bound if the speed allows). An entry is about half a KiB and
/// the first listing reads each head once, in the background; a later listing only looks at the files. A host can be started with a smaller bound (`--chats-scan-max`), as the tests of the bound do.
pub(super) const MAX_SCAN_FILES: usize = 100_000;
static SCAN_MAX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(MAX_SCAN_FILES);

/// The bound in force: `MAX_SCAN_FILES`, or the smaller one the host was started with.
pub(super) fn scan_max() -> usize {
    SCAN_MAX.load(std::sync::atomic::Ordering::Relaxed)
}

/// A bound that was asked for, kept between one record and `MAX_SCAN_FILES`.
fn bounded(n: usize) -> usize {
    n.clamp(1, MAX_SCAN_FILES)
}

/// Keep fewer records than `MAX_SCAN_FILES` (never more, never none): `lico host --chats-scan-max N`.
pub fn set_scan_max(n: usize) {
    SCAN_MAX.store(bounded(n), std::sync::atomic::Ordering::Relaxed);
}
const MAX_SCAN_LINES: usize = 60;
const MAX_HEAD_BYTES: u64 = 64 * 1024;
/// A Codex record opens with the program's instructions and its tool list, lines of tens of kilobytes each: the first question stands at 33 to 226 KiB on this machine (median 91), after the 64 KiB
/// that was read before (`M25-P27` step 1: 52 of 54 ordinary cards had the title `codex (id8)`), so its head is read further. It still stops at the first question.
const MAX_CODEX_HEAD_BYTES: u64 = 512 * 1024;
pub(super) const MAX_SEED_BYTES: u64 = 256 * 1024;
pub(super) const MAX_SEED_TURNS: usize = 24;
pub(super) const MAX_LINES_PER_TURN: usize = 2000; // the bytes of the end that is read bound it first; 16 lines hid most of a long saying (`M31-P07q`)

#[derive(Clone, Debug)]
pub struct ChatItem {
    pub provider: String,
    pub provider_session: String,
    pub account: Option<String>,
    pub account_label: Option<String>,
    pub ssh_host: Option<String>,
    pub cwd: Option<String>,
    pub global: bool,
    pub title: String,
    pub updated_at: u64,
    pub open_session: Option<String>,
    pub open_state: Option<&'static str>,
    pub file: Option<PathBuf>, // the transcript on this machine (none for a remote chat or a tab without one)
    pub turns: Option<u32>,    // visible user and assistant messages; filled for the items of a returned page only
    pub recorded: bool,        // the provider has a saved transcript of it (an open tab that has said nothing yet has none)
    pub live: Option<&'static str>, // why another program is thought to be writing it right now (`live.rs`); filled for the items of a returned page and the candidate of a creation
    pub subagents: u32, // how many sub-agents the conversation had (`kin.rs`); 0 where none or not told
    pub deleted: bool,  // the sub-agents of a conversation whose record is gone, as one card with nothing to open (`kin.rs`)
}

pub fn valid_query(value: &Value) -> bool {
    matches!(value, Value::String(s) if s.chars().count() <= 256 && !s.chars().any(refused_char))
}

/// Whether the (lower-cased) `query` is in the title, the provider session, the provider or the account's label of `it`; an empty query is in everything.
fn matches_query(it: &ChatItem, query: &str) -> bool {
    query.is_empty()
        || it.title.to_lowercase().contains(query)
        || it.provider_session.to_lowercase().contains(query)
        || it.provider.to_lowercase().contains(query)
        || it.account_label.as_deref().is_some_and(|l| l.to_lowercase().contains(query))
        || (query == "archived" && archived::is(&it.provider, &it.provider_session)) // the word a card of one says: all that are archived
}

/// When a chat was last written: by its record or, when later, by the session of Lico that has it. An archived one is only looked at there, which does not make it new (`M31-P07o`).
fn later(it: &ChatItem, by_session: u64) -> u64 {
    if archived::is(&it.provider, &it.provider_session) { it.updated_at } else { it.updated_at.max(by_session) }
}

/// A remembered page as an item of the list: the provider `browser`, the address as its session, the title (the address when the page had none), the time it was last shown.
fn page_item(page: lico_pages::Page) -> ChatItem {
    let title = if page.title.is_empty() { page.address.chars().take(lico_pages::MAX_TITLE).collect() } else { page.title };
    ChatItem { provider: "browser".into(), provider_session: page.address, account: None, account_label: None, ssh_host: None, cwd: None, global: false, title, updated_at: page.time, open_session: None, open_state: None, file: None, turns: None, recorded: true, live: None, subagents: 0, deleted: false }
}

pub fn norm_path(p: &str) -> &str {
    let trimmed = p.trim_end_matches('/');
    if trimmed.is_empty() && lico_os::rooted(p) {
        "/"
    } else {
        trimmed
    }
}

fn paths_eq(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && norm_path(a) == norm_path(b)
}

fn state_word(st: State) -> &'static str {
    match st {
        State::Running => "running",
        State::Disconnected => "disconnected",
        State::Exited => "exited",
    }
}

fn state_rank(st: &'static str) -> u8 {
    match st {
        "running" => 3,
        "disconnected" => 2,
        _ => 1,
    }
}

pub(super) fn real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

pub(super) fn open_regular_nofollow(path: &Path) -> Option<(std::fs::File, u64, u64)> {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) {
        return None;
    }
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Some((file, meta.len(), mtime))
}

pub fn clean_title(raw: &str, provider: &str, prov_sid: &str) -> String {
    if let Some(t) = derive_auto_title(raw) {
        return t;
    }
    let short = &prov_sid[..prov_sid.len().min(8)];
    let fallback = format!("{provider} ({short})");
    fallback.chars().take(MAX_NAME).collect()
}

fn codex_stem_id(stem: &str) -> Option<String> {
    if let Some(rest) = stem.strip_prefix("rollout-") {
        if rest.len() > 36 {
            let tail = &rest[rest.len() - 36..];
            if tail.as_bytes().get(8) == Some(&b'-') && valid_provider_session(tail) {
                return Some(tail.to_string());
            }
        }
    }
    valid_provider_session(stem).then(|| stem.to_string())
}

/// Which chats a request asks for: those of one folder, those of the host's workspace root (Home), or every one of them (`all`, `M22-P01`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    Folder,
    Global,
    All,
}

/// Everything `session.chats` found for a request, sorted newest first and not yet cut to a page.
pub struct Collected {
    pub items: Vec<ChatItem>,
    /// Which of them a session went on from: a search finds them, a list leaves them out (`went_on.rs`).
    pub went_on: WentOn,
    pub scope: Scope,
    pub truncated: bool, // `all` only: older records of a home were left out of its index (`index.rs`)
    pub canon_cwd: Option<String>,
    pub ssh_host: Option<String>,
    pub offset: usize,
    pub limit: usize,
}

/// The one list of chats of a request (`cwd` or `global`, local or `[ssh: <host>]`, optional `account` and `query`), newest first.
/// `session.chats`, `lico chat latest` and the creation with `resume_latest` all read it, so they cannot disagree.
pub fn collect(shared: &Shared, request: &Map<String, Value>, port: &dyn AccountsPort) -> Result<Collected, &'static str> {
    let cwd_raw = request.get("cwd").and_then(Value::as_str).filter(|s| !s.is_empty());
    let global_flag = request.get("global").and_then(Value::as_bool).unwrap_or(false);
    let all_flag = request.get("all").and_then(Value::as_bool).unwrap_or(false);
    let ssh_host_opt = request.get("ssh_host").and_then(Value::as_str).filter(|s| !s.is_empty());
    if (cwd_raw.is_some() && global_flag) || (all_flag && (cwd_raw.is_some() || global_flag || ssh_host_opt.is_some())) {
        return Err("bad_request"); // one scope at a time; `all` is this machine's (a remote home is listed per host)
    }
    let scope = if all_flag { Scope::All } else if cwd_raw.is_some() { Scope::Folder } else { Scope::Global };
    let account_filter = request.get("account").and_then(Value::as_str).filter(|s| !s.is_empty());
    let query_norm = request
        .get("query")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();
    let offset = request.get("offset").and_then(Value::as_i64).unwrap_or(0).max(0) as usize;
    let limit = request
        .get("limit")
        .and_then(Value::as_i64)
        .unwrap_or(DEFAULT_LIMIT as i64)
        .clamp(1, MAX_LIMIT as i64) as usize;

    // the provider's own default home (`Native`) is one more account of the same rule: named by its reserved id, or listed with the others once it is open
    let native_filter = account_filter.and_then(crate::native::provider_of);
    let all_native = request.get("_all_native") == Some(&Value::Bool(true)); // internal (the hint counts the default homes before they are chosen); the wire refuses the field
    if native_filter.is_some_and(|provider| !crate::native::enabled(shared, provider)) {
        return Err("native_off");
    }
    let all_accounts = port.snapshot(shared);
    if let Some(aid) = account_filter {
        if native_filter.is_none() && !port.account_exists(shared, aid) {
            return Err("unknown_account");
        }
    }
    let homes_map: HashMap<String, PathBuf> = all_accounts
        .iter()
        .filter(|a| a.ssh_host.is_none())
        .filter_map(|a| a.provider_home.clone().map(|h| (a.id.clone(), h)))
        .collect();
    let acc_lookup: HashMap<String, (String, String, Option<String>)> = all_accounts
        .iter()
        .map(|a| (a.id.clone(), (a.provider.clone(), a.label.clone(), a.ssh_host.clone())))
        .collect();

    let mut open_by_prov: HashMap<(String, String, String), (String, &'static str, Option<String>, u64, u64)> = HashMap::new();
    let sessions_list = shared.sessions.read().unwrap().clone();
    let (mut host_candidates, mut went_on): (Vec<ChatItem>, WentOn) = Default::default();
    let mut named: HashMap<String, String> = HashMap::new(); // the names the person gave, by session
    for arc_s in &sessions_list {
        let s = arc_s.lock().unwrap();
        went_on.takes(&s);
        if s.purged || !matches!(s.provider, "claude" | "codex" | "agy") { // (`agy`, M25-P05: a session of Lico's is listed like the others, with no account)
            continue;
        }
        let st = state_word(s.state);
        let acc_key = s.account.clone().or_else(|| crate::native::id_of(s.provider).map(str::to_string)).unwrap_or_default();
        let prov_sid = s
            .codex_thread
            .clone()
            .filter(|id| valid_provider_session(id))
            .unwrap_or_else(|| s.id.clone());
        let explicit_or_auto = s.settings.name.clone().or_else(|| s.auto_title.clone());
        if let Some(name) = s.settings.name.as_deref().and_then(derive_auto_title) {
            named.insert(s.id.clone(), name);
        }
        let updated = s.last_active_at;
        let at_work = if s.busy { s.last_event_at.max(s.busy_since) } else { 0 }; // what its record cannot say yet
        let map_key = (s.provider.to_string(), acc_key.clone(), prov_sid.clone());
        let replace = match open_by_prov.get(&map_key) {
            None => true,
            Some((_, prev_st, _, prev_u, _)) => (state_rank(st), updated) > (state_rank(prev_st), *prev_u),
        };
        if replace {
            open_by_prov.insert(map_key, (s.id.clone(), st, explicit_or_auto.clone(), updated, at_work));
        }
        let (acc_label, acc_ssh) = match s.account.as_deref().and_then(|id| acc_lookup.get(id)) {
            Some((_, lbl, sh)) => (Some(lbl.clone()), sh.clone()),
            None if s.provider == "agy" => (None, None), // the program has no account of Lico's and no home of its own to name
            None => (Some(crate::native::label(shared, s.provider)), None), // no account: it runs in the provider's own default home
        };
        if account_filter.is_some_and(|af| acc_key != af) || acc_ssh.as_deref() != ssh_host_opt {
            continue;
        }
        let eff_cwd = s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone());
        host_candidates.push(ChatItem {
            provider: s.provider.to_string(),
            provider_session: prov_sid.clone(),
            account: Some(acc_key.clone()).filter(|_| s.provider != "agy"),
            account_label: acc_label,
            ssh_host: acc_ssh,
            cwd: eff_cwd,
            global: s.settings.cwd.is_none(),
            title: clean_title(explicit_or_auto.as_deref().unwrap_or(""), s.provider, &prov_sid),
            updated_at: updated,
            open_session: Some(s.id.clone()),
            open_state: Some(st),
            file: None,
            turns: None,
            recorded: false,
            live: None,
            subagents: 0,
            deleted: false,
        });
    }

    let mut merged: HashMap<(String, String, String), ChatItem> = HashMap::new();
    let canon_cwd: Option<String>;
    let mut truncated = false;

    if let Some(host) = ssh_host_opt {
        let remote_accts: Vec<(String, String, String)> = all_accounts
            .iter()
            .filter(|a| a.ssh_host.as_deref() == Some(host) && account_filter.map_or(true, |af| a.id == af))
            .map(|a| (a.id.clone(), a.provider.clone(), a.label.clone()))
            .collect();
        let (remote_canon, remote_items) = seed::scan_ssh_chats(shared, host, cwd_raw, &remote_accts)?;
        canon_cwd = remote_canon;
        for item in remote_items {
            let key = (item.provider.clone(), item.account.clone().unwrap_or_default(), item.provider_session.clone());
            merged.insert(key, item);
        }
        if let (Some(folder), None) = (canon_cwd.as_deref(), account_filter) {
            // the Local LLM chats kept in the home of that computer (`kept.rs`, M30-P02): of a folder only, and of no account
            let (kept_items, more) = kept::items(shared, host, folder, &sessions_list)?;
            truncated |= more;
            merged.extend(kept_items.into_iter().map(|it| ((it.provider.clone(), String::new(), it.provider_session.clone()), it)));
        }
    } else {
        canon_cwd = match cwd_raw {
            Some(raw) => Some(norm_path(&check_folder(shared, raw)?).to_string()),
            None => None,
        };
        let ws_root = lico_os::real_path(&shared.cfg.workspace_root).unwrap_or_else(|_| shared.cfg.workspace_root.clone());
        let ws_prefix = norm_path(&ws_root.to_string_lossy()).to_string();
        let in_workspace = |c: &str| -> bool {
            let nc = norm_path(c);
            nc == ws_prefix || nc.starts_with(&format!("{ws_prefix}/"))
        };
        // where a record belongs: its folder, or Home (no folder) when it was made in the workspace root; a folder scope has its folder, the Home scope none
        let place = |rec_cwd: String| -> (Option<String>, bool) {
            match scope {
                Scope::Global => (None, true),
                Scope::Folder => (Some(rec_cwd), false),
                Scope::All if in_workspace(&rec_cwd) => (None, true),
                Scope::All => (Some(rec_cwd), false),
            }
        };
        let match_cwd = |c: &str| -> bool {
            if let Some(ref target) = canon_cwd {
                norm_path(c) == target
            } else {
                in_workspace(c)
            }
        };
        // one home, read through the index (`index.rs`): the incremental pass, then the records of the scope
        // the sub-agents are tallied over every record of the home, whatever the scope: a helper may have worked in another folder than the conversation that started it (`kin.rs`)
        let mut read_home = |provider: &str, home: &Path| -> (Vec<Scanned>, kin::Tally) {
            let read = if provider == "claude" { index::claude_home(home) } else { index::codex_home(home) };
            truncated |= read.left_out;
            let mut tally = kin::tally(&read.found, !read.left_out);
            tally.orphans.retain(|o| scope == Scope::All || match_cwd(&o.cwd));
            (read.found.into_iter().filter(|rec| !rec.5.sub && (scope == Scope::All || match_cwd(&rec.1))).collect(), tally)
        };

        for acc in &all_accounts {
            if acc.ssh_host.is_some() || account_filter.is_some_and(|af| acc.id != af) {
                continue;
            }
            let Some(phome) = homes_map.get(&acc.id) else { continue };
            let (recs, tally) = read_home(&acc.provider, phome);
            for o in tally.orphans {
                let (item_cwd, item_global) = place(o.cwd.clone());
                let key = (acc.provider.clone(), acc.id.clone(), o.id.clone());
                merged.entry(key).or_insert_with(|| kin::deleted_card(&acc.provider, (&acc.id, &acc.label), o, item_cwd, item_global));
            }
            for (sid, rec_cwd, title, mtime, file, _) in recs {
                let (item_cwd, item_global) = place(rec_cwd);
                let subagents = tally.counts.get(&sid).copied().unwrap_or(0);
                let key = (acc.provider.clone(), acc.id.clone(), sid.clone());
                merged.insert(
                    key,
                    ChatItem {
                        provider: acc.provider.clone(),
                        provider_session: sid,
                        account: Some(acc.id.clone()),
                        account_label: Some(acc.label.clone()),
                        ssh_host: None,
                        cwd: item_cwd,
                        global: item_global,
                        title,
                        updated_at: mtime,
                        open_session: None,
                        open_state: None,
                        file: Some(file),
                        turns: None,
                        recorded: true,
                        live: None,
                        subagents,
                        deleted: false,
                    },
                );
            }
        }

        for provider in ["claude", "codex"] {
            if !(native_filter == Some(provider) || (account_filter.is_none() && (all_native || crate::native::enabled(shared, provider)))) {
                continue;
            }
            let (Some(nhome), Some(nid)) = (crate::native::home(shared, provider), crate::native::id_of(provider)) else { continue };
            let nlabel = crate::native::label(shared, provider);
            let (found, tally) = read_home(provider, &nhome);
            for o in tally.orphans {
                let (item_cwd, item_global) = place(o.cwd.clone());
                let key = (provider.to_string(), nid.to_string(), o.id.clone());
                merged.entry(key).or_insert_with(|| kin::deleted_card(provider, (nid, &nlabel), o, item_cwd, item_global));
            }
            for (sid, rec_cwd, title, mtime, file, _) in found {
                let (item_cwd, item_global) = place(rec_cwd);
                let subagents = tally.counts.get(&sid).copied().unwrap_or(0);
                let key = (provider.to_string(), nid.to_string(), sid.clone());
                merged.entry(key).or_insert(ChatItem {
                    provider: provider.into(),
                    provider_session: sid,
                    account: Some(nid.to_string()),
                    account_label: Some(nlabel.clone()),
                    ssh_host: None,
                    cwd: item_cwd,
                    global: item_global,
                    title,
                    updated_at: mtime,
                    open_session: None,
                    open_state: None,
                    file: Some(file),
                    turns: None,
                    recorded: true,
                    live: None,
                    subagents,
                    deleted: false,
                });
            }
        }
    }

    for cand in host_candidates {
        let scope_ok = match scope {
            Scope::All => true,
            Scope::Global => cand.global,
            Scope::Folder => matches!((&canon_cwd, &cand.cwd), (Some(want), Some(got)) if paths_eq(want, got)),
        };
        if !scope_ok {
            continue;
        }
        let key = (
            cand.provider.clone(),
            cand.account.clone().unwrap_or_default(),
            cand.provider_session.clone(),
        );
        merged
            .entry(key)
            .and_modify(|existing| {
                existing.open_session = cand.open_session.clone();
                existing.open_state = cand.open_state;
            })
            .or_insert(ChatItem {
                cwd: match scope {
                    Scope::Global => None,
                    Scope::Folder => canon_cwd.clone().or(cand.cwd),
                    Scope::All => cand.cwd, // an open session keeps its own folder (none for Home)
                },
                ..cand
            });
    }

    for (key, item) in merged.iter_mut() {
        if let Some((sid, st, custom_title, upd, at_work)) = open_by_prov.get(key) {
            item.open_session = Some(sid.clone());
            item.open_state = Some(st);
            item.deleted = false; // a tab of Lico holds it: there is something to open
            item.updated_at = later(item, if item.recorded { *at_work } else { *upd }); // to open and to close a chat is not to speak in it: the time of a record is that of its last word (M33-P34)
            if let Some(t) = custom_title.as_deref().and_then(derive_auto_title) {
                item.title = t;
            }
        }
    }

    let mut all_items: Vec<ChatItem> = merged
        .into_values()
        .filter(|it| matches_query(it, &query_norm))
        .collect();

    if request.get("recorded").and_then(Value::as_bool).unwrap_or(false) {
        all_items.retain(|it| it.recorded);
    }
    // the remembered pages of the browser (M22-P05c) join the list of this machine when the window asks; the other callers do not say `pages` and see what they saw
    if request.get("pages").and_then(Value::as_bool).unwrap_or(false) && scope == Scope::All && account_filter.is_none() {
        let dir = shared.cfg.registry_dir.parent();
        all_items.extend(dir.map(lico_pages::load).unwrap_or_default().into_iter().map(page_item).filter(|it| matches_query(it, &query_norm)));
    }
    // the conversations of `agy` (M23-P04b) join it the same way: the window asks, for this machine's list and no account; the file is read at each ask
    if request.get("agy").and_then(Value::as_bool).unwrap_or(false) && scope == Scope::All && account_filter.is_none() {
        for mut it in agy::home().map(|home| agy::load(&home)).unwrap_or_default().into_iter().map(agy::item) {
            // a conversation that a session of Lico's holds is one card, with that session on it (`M25-P05`) and the name the person gave it (M31-P07i): the file gives the rest
            let held = open_by_prov.iter().find(|(key, _)| key.0 == "agy" && key.2 == it.provider_session).map(|(_, held)| held);
            if let Some((sid, st, _, updated, _)) = held {
                (it.open_session, it.open_state, it.updated_at) = (Some(sid.clone()), Some(*st), later(&it, *updated));
                it.title = named.get(sid).cloned().unwrap_or(it.title);
            }
            if matches_query(&it, &query_norm) {
                all_items.retain(|x| x.provider != "agy" || x.provider_session != it.provider_session);
                all_items.push(it);
            }
        }
    }
    for it in &mut all_items {
        if let Some((session, state)) = went_on.session_of(it) {
            (it.open_session, it.open_state, it.deleted) = (Some(session.clone()), Some(*state), false); // it is read, and gone on with, in the session that went on from it
        }
        let spoken = || it.file.as_deref().and_then(model::spoken).unwrap_or(it.updated_at).min(it.updated_at);
        if let Some(at) = archived::settled(&it.provider, &it.provider_session, &spoken) {
            it.updated_at = at; // an archived one keeps the time it was last spoken in (`M31-P07w`)
        }
    }
    all_items.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.provider_session.cmp(&b.provider_session))
            .then_with(|| a.account.cmp(&b.account))
    });

    Ok(Collected { items: all_items, went_on, scope, truncated, canon_cwd, ssh_host: ssh_host_opt.map(str::to_string), offset, limit })
}

/// `session.chats`: enumerate all `claude` and `codex` conversations matching `cwd` or `global`
/// across local or `[ssh: <host>]` accounts with full `offset` / `limit` / `total` pagination.
pub fn session_chats(shared: &Shared, request: &Map<String, Value>, port: &dyn AccountsPort) -> Reply {
    let Collected { mut items, went_on, scope, truncated, canon_cwd, ssh_host, offset, limit } = collect(shared, request, port)?;
    let said_of = request.get("said_of").and_then(Value::as_str); // one conversation, with what was said last in it (`last_said.rs`)
    items.retain(|it| !went_on.is_earlier(it) && said_of.is_none_or(|one| it.provider_session == one));
    let total = items.len();
    let end = offset.saturating_add(limit).min(total);
    let page = if offset < total { &mut items[offset..end] } else { &mut [] };
    for it in page.iter_mut() {
        it.turns = it.file.as_deref().and_then(|f| turns::count(&it.provider, f));
    }
    live::mark(page);
    let mut items_json: Vec<Value> = page.iter().map(item_json).collect();
    if said_of.is_some() {
        for (item, it) in items_json.iter_mut().zip(page.iter()) {
            item["said"] = last_said::of(shared, it);
        }
    }
    let hint = match (total, request.get("others") == Some(&Value::Bool(true)), canon_cwd.as_deref(), request.get("account").and_then(Value::as_str)) {
        (0, true, Some(folder), Some(chosen)) => Some(others(shared, folder, ssh_host.as_deref(), Some(chosen), port)?), // an empty list: where the other chats of the folder are
        _ => None,
    };
    let mut reply = obj(json!({
        "scope": match scope { Scope::Global => "global", Scope::Folder => "folder", Scope::All => "all" },
        "cwd": canon_cwd,
        "ssh_host": ssh_host,
        "total": total,
        "offset": offset,
        "limit": limit,
        "has_more": end < total,
        "items": items_json,
    }));
    if let Some(hint) = hint {
        reply.insert("others".into(), hint);
    }
    if scope == Scope::All {
        reply.insert("truncated".into(), json!(truncated)); // older records of a home were left unread: a short list is not the whole
    }
    Ok(reply)
}

/// Why the chat `session` of `provider` is thought to be written by another program right now, if it is (`live.rs`): looked up in the same list the other operations read.
pub fn live_reason_of(shared: &Shared, account: Option<&str>, cwd: &str, ssh_host: Option<&str>, session: &str, port: &dyn AccountsPort) -> Result<Option<&'static str>, &'static str> {
    let mut request = Map::new();
    request.insert("cwd".into(), json!(cwd));
    if let Some(account) = account {
        request.insert("account".into(), json!(account));
    }
    if let Some(host) = ssh_host {
        request.insert("ssh_host".into(), json!(host));
    }
    let mut found: Vec<ChatItem> = collect(shared, &request, port)?.items.into_iter().filter(|i| i.provider_session == session).take(1).collect();
    live::mark(&mut found);
    Ok(found.first().and_then(|i| i.live))
}

/// Why the conversation `session` of agy is thought to be written by another program right now, if it is (`M31-P02f`): judged as its card in the list is (`live.rs`). One the
/// file of the home does not list is judged in the folder `cwd` by the processes alone.
pub fn agy_live_reason_of(cwd: Option<&str>, session: &str) -> Option<&'static str> {
    let listed = agy::home().map(|home| agy::load(&home)).unwrap_or_default().into_iter().find(|c| c.id == session);
    let unlisted = || agy::Conversation { id: session.to_string(), title: String::new(), cwd: cwd.map(str::to_string), updated: 0 };
    let mut found = [agy::item(listed.unwrap_or_else(unlisted))];
    live::mark(&mut found);
    found[0].live
}

/// The accounts whose home on this machine keeps the conversation `session` of `provider` for the folder `cwd` (`M31-P02`): a creation that names a conversation and no
/// account continues it in the home that keeps it. The home of the provider itself answers with its reserved id.
pub fn homes_of(shared: &Shared, provider: &str, cwd: &str, session: &str, port: &dyn AccountsPort) -> Vec<String> {
    let mut request = Map::new();
    request.insert("cwd".into(), json!(cwd));
    let Ok(found) = collect(shared, &request, port) else { return Vec::new() };
    let kept = |i: &ChatItem| i.provider == provider && i.provider_session == session && i.recorded && i.ssh_host.is_none();
    let mut homes: Vec<String> = found.items.into_iter().filter(kept).filter_map(|i| i.account).collect();
    homes.sort();
    homes.dedup();
    homes
}

/// What the end of the record of the Claude Code conversation `session` says, on this machine in the home of `account`: the model it last ran on (`M31-P03`) and how much it held then
/// (`M31-P07f`); none for another provider and a record that is not here or cannot be read.
pub fn last_of(shared: &Shared, provider: &str, account: Option<&str>, cwd: &str, session: &str, port: &dyn AccountsPort) -> Option<Last> {
    let mut request = Map::new();
    request.insert("cwd".into(), json!(cwd));
    let found = if provider == "claude" { collect(shared, &request, port).ok()? } else { return None };
    let kept = |i: &ChatItem| i.provider == provider && i.provider_session == session && i.account.as_deref() == account && i.ssh_host.is_none();
    model::last(&found.items.into_iter().find(kept)?.file?)
}

pub(super) fn item_json(it: &ChatItem) -> Value {
    json!({
        "provider": it.provider,
        "provider_session": it.provider_session,
        "account": it.account,
        "account_label": it.account_label,
        "ssh_host": it.ssh_host,
        "cwd": it.cwd,
        "global": it.global,
        "title": it.title,
        "updated_at": it.updated_at,
        "open_session": it.open_session,
        "open_state": it.open_state,
        "turns": it.turns,
        "running_elsewhere": it.live.is_some(),
        "live_reason": it.live,
        "subagents": it.subagents,
        "deleted": it.deleted,
        "archived": archived::is(&it.provider, &it.provider_session),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remembered_page_is_an_item_of_the_browser_with_its_title_or_else_its_cut_address_and_the_query_matches_it() {
        use lico_pages::{Page, MAX_TITLE};
        let long = format!("https://long.test/{}", "x".repeat(500));
        let bare = page_item(Page { address: long.clone(), title: String::new(), time: 7 });
        assert_eq!((bare.provider.as_str(), bare.provider_session.as_str(), bare.updated_at, bare.global), ("browser", long.as_str(), 7, false));
        assert!(bare.title.starts_with("https://long.test/") && bare.title.chars().count() == MAX_TITLE, "no title: the address, cut to a title's length");
        let titled = page_item(Page { address: "https://a.test/Docs".into(), title: "Guide".into(), time: 1 });
        assert_eq!(titled.title, "Guide");
        for hit in ["", "guide", "a.test/docs", "browser"] {
            assert!(matches_query(&titled, hit), "{hit:?}");
        }
        assert!(!matches_query(&titled, "other"));
    }

    #[test]
    fn codex_stem_filters_handle_real_shapes() {
        let uuid = "019a7654-1234-7000-8000-abcdef123456";
        assert_eq!(
            codex_stem_id(&format!("rollout-2026-11-12T10-00-00-{uuid}")).as_deref(),
            Some(uuid)
        );
        assert_eq!(codex_stem_id("th-alpha-1").as_deref(), Some("th-alpha-1"));
        assert_eq!(codex_stem_id("-bad"), None);
    }

    const COMMAND: &str = "<command-name>/model</command-name>\n            <command-message>model</command-message>\n            <command-args></command-args>";
    const WAKE_UP: &str = "You have 1 orchestration message. Run `orca orchestration check --terminal term_1`.";

    #[test]
    fn markup_and_orcas_wake_up_are_no_line_that_can_title_a_chat() {
        for line in [COMMAND, WAKE_UP, "<local-command-stdout>Kept model</local-command-stdout>", "<task-notification>x</task-notification>", "<teammate-message id=\"y\">x</teammate-message>"] {
            assert_eq!(derive_auto_title(line), None, "{line}");
        }
        assert_eq!(derive_auto_title(&format!("{COMMAND}\nthe real question")).as_deref(), Some("the real question"), "the lines of markup are passed over as a slash line is");
        assert_eq!(derive_auto_title("You have 3 apples").as_deref(), Some("You have 3 apples"));
        assert_eq!(clean_title(WAKE_UP, "agy", "11111111-aaaa"), "agy (11111111)", "a chat of nothing else has the provider and the id for a title");
    }

    #[test]
    fn closing_or_reconnecting_an_old_claude_session_never_moves_it_above_a_more_recently_spoken_chat() {
        use lico_core::core::{Config, Shared};
        use lico_core::session::Session;
        use std::sync::{atomic::AtomicUsize, Arc, Mutex, RwLock};
        struct DummyPort(PathBuf);
        impl crate::port::AccountsPort for DummyPort {
            fn snapshot(&self, _: &Shared) -> Vec<crate::port::AccountInfo> {
                vec![crate::port::AccountInfo { id: "a1".into(), provider: "claude".into(), label: "Work".into(), ssh_host: None, provider_home: Some(self.0.clone()) }]
            }
            fn account_exists(&self, _: &Shared, id: &str) -> bool { id == "a1" }
            fn ssh_host(&self, _: &Shared, _: &str) -> Option<String> { None }
            fn provider_home(&self, _: &Shared, id: &str) -> Option<PathBuf> { (id == "a1").then(|| self.0.clone()) }
        }
        let dir = std::env::temp_dir().join(format!("lico_chats_sort_{}", lico_util::random::random_hex(6)));
        let home = dir.join("claude_home");
        let proj = dir.join("proj");
        std::fs::create_dir_all(home.join("projects").join("p")).unwrap();
        std::fs::create_dir_all(&proj).unwrap();
        let old_ts = lico_util::time::parse_iso8601_ts("2026-10-01T10:00:00Z").unwrap();
        let new_ts = lico_util::time::parse_iso8601_ts("2026-11-01T10:00:00Z").unwrap();
        let p_old = home.join("projects").join("p").join("cl-old.jsonl");
        let p_new = home.join("projects").join("p").join("cl-new.jsonl");
        std::fs::write(&p_old, format!("{{\"type\":\"user\",\"cwd\":\"{}\",\"timestamp\":\"2026-10-01T10:00:00Z\",\"message\":{{\"role\":\"user\",\"content\":\"old\"}}}}\n", proj.display())).unwrap();
        std::fs::write(&p_new, format!("{{\"type\":\"user\",\"cwd\":\"{}\",\"timestamp\":\"2026-11-01T10:00:00Z\",\"message\":{{\"role\":\"user\",\"content\":\"new\"}}}}\n", proj.display())).unwrap();
        let cfg = Config {
            login_bin: None, login_args: vec![], login_timeout: 1, log_dir: dir.join("log"), agent: PathBuf::new(), retain: 0, window: 64, queue_bytes: 65536, payload: 1024, max_sessions: 16,
            codex: PathBuf::new(), codex_args: vec![], claude: PathBuf::new(), claude_args: vec![], cred_bin: PathBuf::new(), cred_args: vec![], cred_dir: dir.join("cred"), job_bin: PathBuf::new(),
            workspace_root: dir.join("ws"), handoff_dir: dir.join("ho"), accounts_dir: dir.join("acc"), registry_dir: dir.join("reg"), ssh_bin: PathBuf::new(), ssh_config: None, text: false, realistic_text: false,
        };
        let mut s_old = Session::new("s0000000000000001".into(), false, &cfg.log_dir, 0, 64);
        s_old.provider = "claude";
        s_old.account = Some("a1".into());
        s_old.codex_thread = Some("cl-old".into());
        s_old.settings.cwd = Some(proj.to_string_lossy().into_owned());
        s_old.last_active_at = old_ts;
        // Close and reconnect with zero new messages -> state_at becomes now, last_active_at stays old_ts.
        s_old.set_state(State::Disconnected);
        s_old.set_state(State::Running);
        s_old.set_state(State::Disconnected);
        assert_eq!(s_old.last_active_at, old_ts);
        let shared = Shared {
            cfg, sessions: RwLock::new(vec![Arc::new(Mutex::new(s_old))]), views: Mutex::new(HashMap::new()), started: std::time::Instant::now(), pending_creates: AtomicUsize::new(0),
            accounts: Default::default(), logins: Default::default(), clip: Default::default(), calls: Default::default(), panes: Default::default(),
        };
        let req = obj(json!({"all": true}));
        let collected = collect(&shared, &req, &DummyPort(home)).unwrap();
        let order: Vec<(&str, u64)> = collected.items.iter().map(|i| (i.provider_session.as_str(), i.updated_at)).collect();
        assert_eq!(order, [("cl-new", new_ts), ("cl-old", old_ts)], "closing/reconnecting old session must not jump it above cl-new");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
