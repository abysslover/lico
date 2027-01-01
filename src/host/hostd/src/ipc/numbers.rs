//! `numbers.read` (`M33-P21`, the owner's words of 2026-12-27): what the Dashboard says in numbers. The tokens each program used on each day are counted from the programs' own records
//! (`lico-usage`), so what was done outside Lico is in them; how many conversations are open, ended and put away; and how much of the conversations the search index holds.
//!
//! Nothing is counted until somebody asks. The first ask starts one thread at the lowest priority; it reads each record once, and later only what was added. An ask may wait (`hold_ms`) until
//! the number `rev` it saw has moved, so a window that shows the count while it runs asks again only when there is something new.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use lico_search::hist_corpus;
use lico_usage::{day_of, day_text, Book, Used};
use serde_json::{json, Map, Value};

use super::bots_chats::{building, listed, stamp_of};
use super::session_move::state_dir;
use crate::chats::ChatItem;
use crate::core::{Reply, Shared};
use crate::session::{now_secs, obj, State};

/// The file of the sums of the records.
const FILE: &str = "usage.json";
/// The records of how many days are counted: half a year is what the months of the screen need.
const DAYS: u64 = 190;
/// The longest an ask waits, and how old a count may be before an ask starts the next one.
pub(super) const HOLD_MAX_MS: i64 = 20_000;
const FRESH: Duration = Duration::from_secs(15);
/// How often a running count is told, and how often what it has is written down.
const TELL: Duration = Duration::from_millis(400);
const KEEP: Duration = Duration::from_secs(10);

type Days = BTreeMap<i64, BTreeMap<String, Used>>;

#[derive(Default)]
struct Count {
    rev: u64,
    /// The bytes read and to read of the count that runs; none when none runs.
    running: Option<(u64, u64)>,
    ended: Option<Instant>,
    days: Days,
}

type Table = (Mutex<HashMap<PathBuf, Count>>, Condvar);

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(Default::default)
}

fn change(state: &Path, with: impl FnOnce(&mut Count)) {
    let (lock, moved) = table();
    let mut all = lock.lock().unwrap_or_else(|e| e.into_inner());
    let count = all.entry(state.to_path_buf()).or_default();
    with(count);
    count.rev += 1;
    moved.notify_all();
}

/// Counts what was added to the records of `homes` since the book of `state` was written.
fn run(state: &Path, homes: &[(&'static str, PathBuf)], now: u64) {
    let file = state.join(FILE);
    let mut book = Book::load(&file);
    let records = lico_usage::records(homes, now.saturating_sub(DAYS * 86_400));
    let left = |book: &Book, r: &lico_usage::Record| r.size.saturating_sub(book.seen.get(r.path.to_string_lossy().as_ref()).map_or(0, |s| s.read));
    let of: u64 = records.iter().map(|r| left(&book, r)).sum();
    let mut read = 0u64;
    change(state, |c| (c.days, c.running) = (with_turns(state, &book), Some((0, of))));
    let (mut told, mut kept) = (Instant::now(), Instant::now());
    for record in records.iter().filter(|r| r.size > 0) {
        lico_usage::count(&mut book, std::slice::from_ref(record), &mut |bytes| {
            read += bytes;
            if told.elapsed() >= TELL {
                told = Instant::now();
                change(state, |c| c.running = Some((read.min(of), of)));
            }
            true
        });
        if kept.elapsed() >= KEEP {
            kept = Instant::now();
            keep(&book, &file);
            change(state, |c| c.days = with_turns(state, &book));
        }
    }
    if of > 0 {
        keep(&book, &file);
    }
    change(state, |c| (c.days, c.running, c.ended) = (with_turns(state, &book), None, Some(Instant::now())));
}

/// The sums of the records together with those of the programs that write none (Agy, a model of the person's own), whose turns were added as they ended.
fn with_turns(state: &Path, book: &Book) -> Days {
    let mut days = book.days.clone();
    for (day, programs) in lico_usage::turns(state) {
        for (program, used) in programs {
            days.entry(day).or_default().entry(program).or_default().add(used);
        }
    }
    days
}

fn keep(book: &Book, file: &Path) {
    if let Err(e) = book.save(file) {
        eprintln!("lico host: {FILE} is not written: {e}"); // (the next count begins where the last one that was written ended)
    }
}

/// The homes of the programs whose records say what they used: the person's own and those of the accounts of Lico on this machine.
fn homes(shared: &Shared) -> Vec<(&'static str, PathBuf)> {
    let mut found: Vec<(&'static str, PathBuf)> = ["claude", "codex"].into_iter().filter_map(|p| Some((p, crate::native::home(shared, p)?))).collect();
    let accounts = crate::accounts::of(shared).lock().unwrap_or_else(|e| e.into_inner());
    for account in accounts.list_snapshot().iter().filter(|a| a.ssh_host.is_none()) {
        let program = ["claude", "codex"].into_iter().find(|p| *p == account.provider);
        if let (Some(program), Some(homes)) = (program, accounts.homes(&account.id)) {
            found.push((program, homes.provider_home));
        }
    }
    found.retain(|(_, home)| home.is_absolute());
    found.sort();
    found.dedup();
    found
}

/// Starts a count unless one runs or the last one is fresh. The place is taken here, so two asks at once start one.
fn start(shared: &Shared, state: &Path) {
    let wanted = {
        let mut all = table().0.lock().unwrap_or_else(|e| e.into_inner());
        let count = all.entry(state.to_path_buf()).or_default();
        let wanted = count.running.is_none() && count.ended.is_none_or(|at| at.elapsed() >= FRESH);
        if wanted {
            count.running = Some((0, 0));
            count.rev += 1;
        }
        wanted
    };
    if !wanted {
        return;
    }
    let (state, homes) = (state.to_path_buf(), homes(shared));
    let at = state.clone();
    let made = std::thread::Builder::new().name("numbers".into()).spawn(move || {
        lico_search::lower_priority();
        run(&state, &homes, now_secs());
    });
    if made.is_err() {
        change(&at, |c| (c.running, c.ended) = (None, Some(Instant::now())));
    }
}

fn days_json(days: &Days) -> Value {
    days.iter()
        .rev()
        .take(DAYS as usize)
        .map(|(day, programs)| {
            let used: Map<String, Value> = programs.iter().map(|(p, u)| (p.clone(), json!([u.fresh, u.again, u.out]))).collect();
            let cw: Map<String, Value> = programs.iter().filter(|(_, u)| u.cache_write > 0).map(|(p, u)| (p.clone(), json!(u.cache_write))).collect();
            if cw.is_empty() {
                json!({"day": day_text(*day), "used": used})
            } else {
                json!({"day": day_text(*day), "used": used, "cache_write": cw})
            }
        })
        .collect()
}

/// `numbers.read`: waits up to `hold` for a number other than `after`, then says what is known.
pub(super) fn read(shared: &Arc<Shared>, after: Option<u64>, hold: Duration) -> Reply {
    let state = state_dir(shared)?.to_path_buf();
    if after.is_none() {
        start(shared, &state);
    }
    let (lock, moved) = table();
    let (rev, running, days) = {
        let all = lock.lock().unwrap_or_else(|e| e.into_inner());
        let same = |all: &mut HashMap<PathBuf, Count>| after.is_some() && all.get(&state).map(|c| c.rev) == after;
        let (all, _) = moved.wait_timeout_while(all, hold, same).unwrap_or_else(|e| e.into_inner());
        let count = all.get(&state);
        (count.map_or(0, |c| c.rev), count.and_then(|c| c.running), count.map_or(Value::Null, |c| days_json(&c.days)))
    };
    if after == Some(rev) {
        return Ok(obj(json!({"unchanged": true, "rev": rev})));
    }
    let mut reply = obj(json!({
        "rev": rev, "today": day_text(day_of(now_secs())), "days": days,
        "counting": running.map(|(read, of)| json!({"read": read, "of": of})),
    }));
    if after.is_none() {
        let (sessions, index) = conversations(shared, &state, &listed(shared)?);
        reply.insert("sessions".into(), sessions);
        reply.insert("index".into(), index);
    }
    Ok(reply)
}

/// How many conversations are open (and at work), ended and put away, and how many of them the search index holds.
fn conversations(shared: &Shared, state: &Path, chats: &[ChatItem]) -> (Value, Value) {
    let (mut open, mut working) = (0, 0);
    for session in shared.sessions.read().unwrap().iter() {
        let s = session.lock().unwrap();
        if !s.purged && s.state == State::Running && s.provider != "synthetic" {
            open += 1;
            working += usize::from(s.busy);
        }
    }
    let archived = chats.iter().filter(|c| crate::chats::archived::is(&c.provider, &c.provider_session)).count();
    let ended = chats.iter().filter(|c| c.open_state != Some("running") && !crate::chats::archived::is(&c.provider, &c.provider_session)).count();
    let index = match super::said_live::held() {
        Some((held, all, filling)) => json!({"building": filling, "held": held, "of": all, "built": now_secs()}), // the store follows the conversations: it is as new as this answer
        None => {
            let (manifest, legacy) = match hist_corpus::load_any(state) {
                Some((m, l)) => (Some(m), l),
                None => (None, false),
            };
            let stamps: Vec<_> = chats.iter().filter_map(|c| stamp_of(shared, c)).collect();
            let held = manifest.as_ref().map_or(0, |m| hist_corpus::cover_usable(m, &stamps, legacy).iter().flatten().count());
            json!({"building": building(state), "held": held, "of": stamps.len(), "built": manifest.map_or(0, |m| m.built)})
        }
    };
    (json!({"open": open, "working": working, "ended": ended, "archived": archived}), index)
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/numbers_tests.rs"]
mod tests;
