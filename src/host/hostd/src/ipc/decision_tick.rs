//! The telling of the person's answers to the sessions that asked (M27-P02), called about once a second by the host. The rules are `decision_tell` (pure); this file looks at the sessions, sends the notices as
//! notices of the host (`Origin::Host`, like the other notices) and writes into the board what happened: told (once, and that counts as read), waiting, a change told. A part of the `ipc` module, as `bots_refresh` is, so that the cycle of the hubs does
//! not grow.
//!
//! What the host never does here: it never ends or resumes a session, never types into a session that waits for the person's answer to a request of its program, never wakes or compacts a session over the
//! person's limit, and never wakes a session to tell a change (one that corrects an automatic decision does, M33-P48). Whatever it cannot do now it writes down as `waiting` and does when it can.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::bots_ops::state_dir;
use lico_board::answer::Delivery;
use crate::core::{self, Shared};
use lico_board::auto;
use lico_board::decision_tell::{self as tell, Compaction, Stand, Step};
use crate::session::{Origin, State};

/// The programs that take `/compact` as a command of the host and compact (M27-P02 S0). Measured for the card OD-212 on 2026-12-10 (the answer there was to measure, not to turn it on): Claude takes `/compact` as
/// its command and is idle again in about 10 s (a small conversation gains nothing: the next call was larger); Codex takes it as chat text and runs a long turn. The list stays empty until the person says that idle
/// sessions may be compacted before they are told (a setting, and a size below which it is not worth it): a program not in the list is told without it.
const COMPACTING_PROGRAMS: &[&str] = &[];
/// A session is compacted at most once in this time (a session that was just compacted has nothing to gain).
const COMPACT_SPACING_MS: i64 = 600_000;

/// `/compact` was sent to a session and the notice waits for it: (when it was sent, whether the session was seen at work since).
static COMPACTING: Mutex<Option<HashMap<String, (i64, bool)>>> = Mutex::new(None);
/// When each session was last compacted by the host.
static COMPACTED: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);

/// The open cards of each project, read again when its board changed (M31-P07m).
static OPEN: Mutex<Vec<(String, u64, Vec<serde_json::Value>)>> = Mutex::new(Vec::new());
/// The most open cards the list of the sessions names.
const MAX_OPEN: usize = 50;

/// The open cards of all projects, the oldest first in each: the window brings them up.
pub(crate) fn open_questions() -> serde_json::Value {
    OPEN.lock().unwrap().iter().flat_map(|(_, _, cards)| cards.iter().cloned()).take(MAX_OPEN).collect()
}

/// Reads the open cards of a project when its board changed; a new one is told on the desktop when no window shows the session that asks (the first read after a start tells nothing).
fn look(shared: &Shared, boards: &lico_board::Boards, project: &lico_board::project::Project) {
    let rev = boards.rev(&project.id);
    let before = OPEN.lock().unwrap().iter().find(|o| o.0 == project.id).cloned();
    if before.as_ref().is_some_and(|b| b.1 == rev) {
        return;
    }
    let Ok(cards) = boards.with(&project.id, |b| b.cards_of(None, Some("open"), 200)) else { return };
    let last = before.as_ref().map(|b| b.2.iter().filter_map(|c| c["card"].as_i64()).max().unwrap_or(0));
    for card in cards.iter().filter(|c| last.is_some_and(|last| c.id > last)) {
        if let Some(found) = core::find(shared, &super::decisions::session_of(&card.asker)) {
            let (id, name, cwd) = { let s = found.lock().unwrap(); (s.id.clone(), s.settings.name.clone(), s.settings.cwd.clone()) };
            crate::notify::on_question(shared, &id, name.as_deref(), cwd.as_deref());
        }
    }
    let rows = cards.iter().map(|c| serde_json::json!({"dir": project.dir, "card": c.id, "title": c.title, "asker": c.asker})).collect();
    let mut open = OPEN.lock().unwrap();
    open.retain(|o| o.0 != project.id);
    open.push((project.id.clone(), rev, rows));
}

/// The automatic decisions nobody has looked at, by project: (id, revision of the board it was counted at, folder, how many). Counted again when the board changed (M33-P48).
static LEFT: Mutex<Vec<(String, u64, String, i64)>> = Mutex::new(Vec::new());
/// Cached automatic decisions made since `since_ms`, by project: (id, rev, since_ms, count).
static SINCE_COUNT: Mutex<Vec<(String, u64, i64, u64)>> = Mutex::new(Vec::new());

fn count_decided_since(state: &std::path::Path, since_ms: i64) -> u64 {
    let Ok(projects) = lico_board::project::load(state) else { return 0 };
    let boards = lico_board::boards_for(state);
    let mut total = 0u64;
    let mut cache = SINCE_COUNT.lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|entry| entry.2 == since_ms);
    for project in projects {
        if !boards.path(&project.id).exists() {
            continue;
        }
        let rev = boards.rev(&project.id);
        if let Some(hit) = cache.iter().find(|e| e.0 == project.id && e.1 == rev && e.2 == since_ms) {
            total = total.saturating_add(hit.3);
            continue;
        }
        let count = boards.with(&project.id, |b| b.auto_count_since(since_ms)).unwrap_or(0);
        cache.retain(|e| e.0 != project.id);
        cache.push((project.id, rev, since_ms, count));
        total = total.saturating_add(count);
    }
    total
}

/// Whether automatic decisions are on, since when, how many automatic decisions occurred since it was turned on (0 when off), and unreviewed automatic cards by project.
pub(crate) fn automatic_json(shared: &Shared) -> serde_json::Value {
    let state = state_dir(shared).ok();
    let since = state.and_then(|s| auto::since(s));
    let on = since.is_some();
    let decided_since = match (state, since) {
        (Some(s), Some(since_ms)) => count_decided_since(s, since_ms),
        _ => 0,
    };
    let left: Vec<_> = LEFT.lock().unwrap().iter().filter(|l| l.3 > 0).map(|l| serde_json::json!({"dir": l.2, "cards": l.3})).collect();
    serde_json::json!({"on": on, "since": since, "decided_since": decided_since, "left": left})
}

/// While the person is away every open card is answered with what its asker recommends (`lico_board::auto`). It goes before the look at the open cards, so that none of them calls the person first.
fn decide(shared: &Arc<Shared>, boards: &lico_board::Boards, project: &str) {
    match boards.with(project, |b| b.decide_open()) {
        Ok(decided) => {
            for (card, option) in decided {
                super::real_card::answered(shared, project, card, &option);
            }
        }
        Err(e) => eprintln!("lico-host: automatic decisions failed project={project} cause={}", e.code()),
    }
}

fn count_left(boards: &lico_board::Boards, project: &lico_board::project::Project) {
    let rev = boards.rev(&project.id);
    if LEFT.lock().unwrap().iter().any(|l| l.0 == project.id && l.1 == rev && l.2 == project.dir) {
        return;
    }
    let Ok(cards) = boards.with(&project.id, |b| b.automatic_left()) else { return };
    let mut left = LEFT.lock().unwrap();
    left.retain(|l| l.0 != project.id);
    left.push((project.id.clone(), rev, project.dir.clone(), cards));
}

/// What the host sees of the session of a delivery.
fn stand_of(shared: &Shared, state: &std::path::Path, session: &str, now: i64) -> Stand {
    let Some(found) = core::find(shared, session) else { return Stand::Gone };
    let (st, busy, blocked, provider) = {
        let s = found.lock().unwrap();
        (s.stands(), s.busy, !s.approvals.is_empty(), s.provider)
    };
    match st {
        State::Exited => return Stand::Gone,
        State::Disconnected => return Stand::Blocked,
        State::Running => {}
    }
    if blocked {
        return Stand::Blocked;
    }
    if busy {
        return Stand::Busy;
    }
    let over_limit = crate::guard::over_limit(state, session); // the person's limit is of the conversation (M31-P07v)
    let spaced = COMPACTED.lock().unwrap().as_ref().and_then(|m| m.get(session)).is_none_or(|at| now - at >= COMPACT_SPACING_MS);
    let can_compact = !over_limit && spaced && COMPACTING_PROGRAMS.contains(&provider) && lico_bots::bots::of_session(state, session).is_none();
    Stand::Idle { over_limit, can_compact }
}

fn send(shared: &Shared, session: &str, request: &str, text: &str) -> bool {
    match crate::input::send(shared, session, None, request, text, Origin::Host, None) {
        Ok(_) => true,
        Err(code) => {
            eprintln!("lico-host: decision notice not sent session={session} cause={code}");
            false
        }
    }
}

/// One tick: every delivery of every project that has a board, in the order the cards were answered.
pub(super) fn tick(shared: &Arc<Shared>) {
    let Ok(state) = state_dir(shared) else { return };
    let Ok(projects) = lico_board::project::load(state) else { return };
    let boards = lico_board::boards_for(state);
    let now = lico_board::now_ms();
    let decides = auto::decides(state, now);
    for project in projects {
        if !boards.path(&project.id).exists() {
            continue; // a project that never had a card has no board: none is made for the telling
        }
        if decides {
            decide(shared, &boards, &project.id);
        }
        look(shared, &boards, &project);
        count_left(&boards, &project);
        let Ok(live) = boards.with(&project.id, |b| b.deliveries_live()) else { continue };
        for d in live {
            work(shared, state, &project.id, &d, now);
        }
    }
}

fn work(shared: &Arc<Shared>, state: &std::path::Path, project: &str, d: &Delivery, now: i64) {
    let boards = lico_board::boards_for(state);
    let note = |f: &dyn Fn(&mut lico_board::Board) -> Result<Delivery, lico_board::Error>| {
        if let Err(e) = boards.with(project, |b| f(b)) {
            eprintln!("lico-host: decision delivery not written card={} cause={}", d.card, e.code());
        }
    };
    let session = super::decisions::session_of(&d.lineage);
    // a compaction the host asked for decides first: the session that works on it is not told, and the one that finished is told with the mark. A change is a line for a turn that runs: it waits
    if d.told > 0 && COMPACTING.lock().unwrap().as_ref().is_some_and(|m| m.contains_key(&session)) {
        return;
    }
    let waiting = COMPACTING.lock().unwrap().as_ref().and_then(|m| m.get(&session).copied());
    if let Some((since, seen_busy)) = waiting {
        let busy = core::find(shared, &session).is_some_and(|f| f.lock().unwrap().busy);
        match tell::compaction(now, since, seen_busy, busy) {
            Compaction::Running => {
                if busy && !seen_busy {
                    COMPACTING.lock().unwrap().get_or_insert_with(HashMap::new).insert(session.clone(), (since, true));
                }
                return;
            }
            over => {
                COMPACTING.lock().unwrap().get_or_insert_with(HashMap::new).remove(&session);
                told(shared, project, d, &session, now, over == Compaction::Over, state);
                return;
            }
        }
    }
    let stand = stand_of(shared, state, &session, now);
    let corrects = d.change_due && boards.with(project, |b| b.corrects_automatic(d.card)).unwrap_or(false);
    match tell::plan(d, stand, corrects) {
        Step::Nothing => {}
        Step::Wait => note(&|b| b.delivery_wait(d.card, now)),
        Step::Compact => {
            if send(shared, &session, &format!("dec-compact-{}", d.card), "/compact") {
                COMPACTING.lock().unwrap().get_or_insert_with(HashMap::new).insert(session.clone(), (now, false));
                COMPACTED.lock().unwrap().get_or_insert_with(HashMap::new).insert(session.clone(), now);
            }
        }
        Step::Tell => told(shared, project, d, &session, now, false, state),
        Step::Change => told_change(shared, project, d, &session, now, state),
    }
}

/// Send the notice and write that it was sent. A notice that could not be sent is tried again at the next tick.
fn told(shared: &Arc<Shared>, project: &str, d: &Delivery, session: &str, now: i64, compacted: bool, state: &std::path::Path) {
    let boards = lico_board::boards_for(state);
    let Ok((card, answer)) = boards.with(project, |b| Ok((b.card_get(d.card)?, b.answer_get(d.card)?))) else { return };
    let text = tell::told_text(&crate::transfer::hhmm_now(), &card, &answer);
    let started_turn = !core::find(shared, session).is_some_and(|f| f.lock().unwrap().busy);
    if send(shared, session, &format!("dec-{}-1", d.card), &text) {
        if let Err(e) = boards.with(project, |b| b.delivery_told(d.card, now, compacted, started_turn)) {
            eprintln!("lico-host: decision delivery not written card={} cause={}", d.card, e.code());
        }
    }
}

/// Tell the change of an answer as one line, into the turn that runs (the plan asks for this while the session is at work, or to correct an automatic decision). A line that could not be sent is tried again at the next tick.
fn told_change(shared: &Arc<Shared>, project: &str, d: &Delivery, session: &str, now: i64, state: &std::path::Path) {
    let boards = lico_board::boards_for(state);
    let Ok((answer, corrects)) = boards.with(project, |b| Ok((b.answer_get(d.card)?, b.corrects_automatic(d.card)?))) else { return }; // an amended card has no answer until it is answered again
    let text = tell::change_text(&crate::transfer::hhmm_now(), d.card, &d.told_option, &answer, corrects);
    if send(shared, session, &format!("dec-{}-c{}", d.card, answer.rev), &text) {
        if let Err(e) = boards.with(project, |b| b.delivery_change_told(d.card, now)) {
            eprintln!("lico-host: decision change not written card={} cause={}", d.card, e.code());
        }
    }
}
