//! The contexts that sessions had before they were counted (M33-P59) get their number once. The look back only reads: the record of the session gives their order and their times (its lines of a new context),
//! the records of the programs give the conversation and the models of each. What cannot be told surely stays unknown: a context without a conversation has its number and is found by nothing. A session whose
//! record does not reach back to its beginning, is only a part of the record it went on from, or is kept on another computer, stays uncounted, unless a line names a number.
//!
//! A session that was counted is known by its entry in the registry, so a build of before, which leaves that out, costs no more than another look.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use crate::chats::Record;
use crate::contexts::{begun_by, Context, MOST};
use crate::core::Shared;
use crate::session::{LogView, Session};
use lico_util::shape::valid_provider_session;

/// How many seconds the first words of a conversation may stand before the line of its context: the program and the host each took the time by themselves.
const APART: u64 = 3;
/// Words of a hand-over that stand so near before a line, and nearer to it than to the one before, may be of either context.
const UNSURE: u64 = 60;
/// How much of the record of a session goes over into the one that goes on in another program, its newest part (`ipc/continued.rs` reads no more).
pub(crate) const RAW_CAP: usize = 24 << 20;
/// How much smaller than the bound of a copy a record may be that was cut there: a copy leaves out some short lines.
const LEFT_OUT: usize = 1 << 20;
/// How often the record of a session that writes on is read on.
const ROUNDS: usize = 20;

/// A context as the record of the session tells it.
#[derive(Clone, Debug, Default)]
struct Seen {
    number: u64,
    /// A line named its number, or the one of a context before it.
    named: bool,
    /// The record it begins with.
    seq: i64,
    /// What stands above it can be the whole record of another session: something was said there, and it is smaller than what a copy holds.
    whole: bool,
    /// It began with another account, and not with a hand-over.
    moved: bool,
    /// It began without a hand-over (another account, or emptied in its program).
    emptied: bool,
    /// The account was changed in it before anything was answered.
    rebound: bool,
    /// The program that the hand-over says the one before ran in.
    before: Option<&'static str>,
    /// The conversations that were brought back in it.
    back: Vec<String>,
    /// The models that ended a turn in it, and whether the program said the model as it began.
    models: Vec<(String, bool)>,
}

/// Reads the record of a session from its beginning on.
#[derive(Clone, Default)]
struct Reader {
    all: Vec<Seen>,
    last: i64,
    /// Lines are let go: what was copied from another session may lack its beginning.
    lets_go: bool,
    /// How much was read, and whether anything was said in it.
    above: usize,
    said: bool,
    /// The programs that the work ran in before a change.
    ran: HashSet<&'static str>,
    /// The model the program said it is on, whether it said so as it began, and whether nothing was said or answered since.
    model: Option<(String, bool)>,
    fresh: bool,
    /// Something was answered since the context began; the line before was `[account changed]`; the line before was the head of a hand-over.
    answered: bool,
    just_moved: bool,
    head: bool,
}

impl Reader {
    /// `whole`: the record reaches back to the beginning of the session. `lets_go`: the host keeps only the newest lines of a session.
    fn new(whole: bool, lets_go: bool) -> Reader {
        Reader { all: if whole { vec![Seen::default()] } else { Vec::new() }, last: -1, lets_go, ..Reader::default() }
    }

    fn takes(&mut self, seq: i64, line: &[u8]) {
        self.last = seq;
        let (moved, head) = (std::mem::take(&mut self.just_moved), std::mem::take(&mut self.head));
        if let Some(number) = begun_by(line) {
            if moved { self.all.pop(); } // (one step, two lines)
            let other = moved || line.ends_with(b"The account was changed: an empty conversation begins here, and nothing was handed over.");
            let emptied = other || line.ends_with(b"The conversation was emptied: nothing of it was handed over.");
            self.begins(seq, number, other, emptied);
        } else {
            self.reads(seq, &String::from_utf8_lossy(line), head);
        }
        self.above += line.len();
    }

    fn reads(&mut self, seq: i64, line: &str, mut head: bool) {
        if line.starts_with("[log recovered: ") && !line.contains(" and 0 segment(s)") {
            self.all.clear(); // (a part of the record is gone, and with it the order)
            return;
        }
        if line == "[account changed]" {
            if self.answered {
                self.begins(seq, None, true, true);
                self.just_moved = !self.all.is_empty();
            } else if let Some(now) = self.all.last_mut() {
                now.rebound = true;
            }
            return;
        }
        if let Some(model) = line.strip_prefix("[session started] model=") {
            (self.model, self.fresh) = (Some((model.trim().to_string(), true)), true);
        } else if let Some(model) = line.strip_prefix("[model: ").and_then(|m| m.strip_suffix(']')) {
            self.model = Some((model.to_string(), false));
        } else if let Some(conversation) = line.strip_prefix("[provider reconnected] resumed ").map(str::trim).filter(|c| valid_provider_session(c)) {
            if let Some(now) = self.all.last_mut() { now.back.push(conversation.to_string()); }
        } else if line.starts_with("[turn ") && line != "[turn started]" {
            (self.answered, self.said, self.fresh) = (true, true, false);
            if let (Some(model), Some(now)) = (self.model.clone().filter(|_| line == "[turn completed]"), self.all.last_mut()) {
                if !now.models.contains(&model) { now.models.push(model); }
            }
        }
        for said in line.lines().filter_map(|line| line.strip_prefix(">> ")) {
            (self.said, self.fresh) = (true, false);
            if let Some(program) = ran_in(said).filter(|_| head) { self.ran_before(program); }
            head = said.starts_with("[from lico | ") && said.trim_end().ends_with("| new context]");
            self.head = head;
        }
    }

    fn begins(&mut self, seq: i64, number: Option<u64>, moved: bool, emptied: bool) {
        let next = self.all.last().map(|before| before.number + 1);
        let named = number.is_some() || self.all.last().is_some_and(|before| before.named);
        self.answered = false;
        if !self.fresh { self.model = None; } // (agy says its model as it begins, and that line stands before the one of the context)
        let Some(number) = number.max(next) else { return }; // (nothing says which one it is)
        let whole = self.said && !self.lets_go && self.above + LEFT_OUT < RAW_CAP;
        self.all.push(Seen { number, named, seq, whole, moved, emptied, ..Seen::default() });
    }

    /// The session goes on from one of another program, whose record was copied above the line. A copy holds only the newest part of a long one, and nothing of one that could not be read: then the order of the
    /// contexts is not known, but for those that a line numbered.
    fn ran_before(&mut self, program: &'static str) {
        self.ran.insert(program);
        let Some(now) = self.all.last_mut() else { return };
        now.before = now.before.or(Some(program));
        if !now.whole { self.all.retain(|one| one.named); }
    }
}

/// The program that the first line of a hand-over names as the one before, when the work went on in another one.
fn ran_in(said: &str) -> Option<&'static str> {
    let rest = said.strip_prefix("The work of \"")?.split_once("It ran in ")?.1;
    let name = rest.split_once(" until now")?.0;
    [("Claude", "claude"), ("Codex", "codex"), ("agy", "agy"), ("a local model", "local")].into_iter().find(|(said, _)| *said == name).map(|(_, kind)| kind)
}

/// What is known of a session when its record was read.
struct Holder {
    provider: String,
    account: Option<String>,
    held: Option<String>,
}

/// The contexts from what was read. `at` gives the recorded time of a line. A conversation is one of a context when it was brought back in it, or when its first words were said in the time of it, and Lico
/// wrote them where the context began with a hand-over; and only when no other one is.
fn made(seen: &[Seen], holder: &Holder, records: &[Record], at: &dyn Fn(i64) -> Option<u64>) -> Vec<Context> {
    let mut programs = vec![""; seen.len()];
    let mut program = holder.provider.as_str();
    for (k, one) in seen.iter().enumerate().rev() {
        programs[k] = program;
        program = one.before.unwrap_or(program);
    }
    let began: Vec<Option<u64>> = seen.iter().map(|one| at(one.seq)).collect();
    let mut all: Vec<Context> = Vec::new();
    for (k, one) in seen.iter().enumerate() {
        let next = began.get(k + 1).copied().flatten();
        let goes_on = k + 1 == seen.len();
        let within = |r: &&Record| {
            let begins = began[k].is_some_and(|from| r.began + APART >= from) && (goes_on || next.is_some_and(|until| r.began + APART < until));
            let of_next = began[k].zip(next).is_some_and(|(from, until)| just_before(r, from, until));
            r.provider == programs[k] && r.handed_over == (one.number > 0 && !one.emptied) && begins && !of_next
        };
        let back: HashSet<&String> = one.back.iter().collect();
        let found = if back.is_empty() { one_of(records.iter().filter(within)) } else { one_of(records.iter().filter(|r| r.provider == programs[k] && back.contains(&r.conversation))) };
        let brought = one_of(back.into_iter()).cloned();
        let stays = programs[k..].iter().all(|of| *of == holder.provider) && !seen[k + 1..].iter().any(|one| one.moved || one.rebound); // (the account of now was its account)
        all.push(Context {
            number: one.number,
            provider: programs[k].to_string(),
            account: found.map_or_else(|| holder.account.clone().filter(|_| stays), |r| r.account.clone()),
            conversation: found.map(|r| r.conversation.clone()).or(brought),
            began: began[k].unwrap_or(0),
            ended: if goes_on { None } else { Some(next.unwrap_or(0)) },
            models: Vec::new(),
        });
        let says_it = matches!(programs[k], "claude" | "agy"); // (what the program of a later context said as it began can stand above the lines of one that never says it)
        let own = one.models.iter().filter(|(_, as_it_began)| says_it || !as_it_began).map(|(model, _)| model);
        let models: Vec<&String> = found.map(|r| r.models.iter().collect()).filter(|m: &Vec<_>| !m.is_empty()).unwrap_or_else(|| own.collect());
        for model in models { all[k].takes_model(model); }
    }
    // one conversation that two contexts would have is of neither, unless it was brought back in the second
    let twice: Vec<String> = all.iter().enumerate().filter_map(|(k, c)| c.conversation.clone().filter(|one| seen[k].back.is_empty() && all.iter().filter(|other| other.conversation.as_ref() == Some(one)).count() > 1)).collect();
    for (k, c) in all.iter_mut().enumerate() {
        if seen[k].back.is_empty() && c.conversation.as_ref().is_some_and(|one| twice.contains(one)) { c.conversation = None; }
    }
    all.drain(..all.len().saturating_sub(MOST));
    let Some((last, before)) = all.split_last_mut().filter(|(last, _)| last.conversation.is_none()) else { return all };
    let Some(held) = holder.held.clone().filter(|held| !before.iter().any(|c| c.conversation.as_ref() == Some(held))) else { return all };
    let Some(one) = before.last_mut() else { last.conversation = Some(held); return all };
    let its = records.iter().find(|r| r.conversation == held && r.began + APART < last.began);
    if its.is_some_and(|r| just_before(r, one.began, last.began)) { return all; } // (it can be of either)
    if its.is_some() { one.conversation.get_or_insert(held); } else { last.conversation = Some(held); } // (the session stands on the one before until the program names the new one)
    all
}

/// The words of a hand-over that stand at the end of the context `from..until` can be those of the next one: a busy computer wrote its line late.
fn just_before(r: &Record, from: u64, until: u64) -> bool {
    r.handed_over && r.began + UNSURE > until && until.saturating_sub(r.began) < r.began.saturating_sub(from)
}

fn one_of<T>(mut all: impl Iterator<Item = T>) -> Option<T> {
    all.next().filter(|_| all.next().is_none())
}

/// Counts the contexts of every session that does not know them, until none is left (another program may go on for one meanwhile, and take what was not counted with it). How many sessions were counted.
pub(crate) fn count(shared: &Arc<Shared>) -> usize {
    let (mut tried, mut counted) = (HashSet::new(), 0);
    loop {
        let sessions = shared.sessions.read().unwrap().clone();
        let left: Vec<_> = sessions.into_iter().filter(|one| { let s = one.lock().unwrap(); !s.purged && !s.provider.is_empty() && s.is_uncounted() && !s.keeps_lines_in_memory() && !tried.contains(&s.id) }).collect();
        if left.is_empty() { return counted; }
        for session in left {
            let (id, view, mut reader, wanted) = {
                let s = session.lock().unwrap();
                let wanted: HashSet<(String, String)> = s.earlier.iter().map(|e| (e.provider.clone(), e.conversation.clone())).chain(s.codex_thread.clone().map(|held| (s.provider.to_string(), held))).collect();
                (s.id.clone(), s.log_view(), Reader::new(s.oldest() == 0, shared.cfg.retain != 0), wanted)
            };
            tried.insert(id);
            read_on(&mut reader, &view);
            let records = crate::chats::records_of(shared, &crate::chats_port::HostAccountsPort, &wanted);
            counted += usize::from(fixed(&session, reader, &records));
        }
    }
}

/// Reads what was written since; the files of the lines that were read are not opened again.
fn read_on(reader: &mut Reader, view: &LogView) {
    if reader.last < 0 {
        let _ = view.scan_each(|seq, line| { reader.takes(seq, line); true });
    } else {
        for (seq, line) in view.read(reader.last + 1, i64::MAX, usize::MAX).unwrap_or_default() { reader.takes(seq, &line); }
    }
}

/// What was said while the records were read is read too: a line without a number may be among it. With the session held only the lines that are in memory are read, and no file: its input, its output and
/// every list wait for it.
fn fixed(session: &Mutex<Session>, mut reader: Reader, records: &[Record]) -> bool {
    let mut times: HashMap<i64, Option<u64>> = HashMap::new();
    for _ in 0..ROUNDS {
        for one in &reader.all {
            times.entry(one.seq).or_insert_with(|| time_of(&session.lock().unwrap(), one.seq));
        }
        let view = {
            let mut s = session.lock().unwrap();
            if s.mem_start() <= reader.last + 1 {
                for (seq, line) in s.window_after(reader.last) { reader.takes(seq, &line); }
                return counts(&mut s, &reader, records, &times);
            }
            s.log_view()
        };
        read_on(&mut reader, &view);
    }
    false
}

fn time_of(s: &Session, seq: i64) -> Option<u64> { s.stamps(seq, seq + 1).runs.last().map(|run| run.1) }

fn counts(s: &mut Session, reader: &Reader, records: &[Record], times: &HashMap<i64, Option<u64>>) -> bool {
    if s.earlier.iter().any(|e| e.provider != s.provider && !reader.ran.contains(e.provider.as_str())) {
        return false; // (it went on from another program, and its record does not say where)
    }
    let held = s.codex_thread.clone().filter(|_| !s.going_on && !s.begins_anew);
    let holder = Holder { provider: s.provider.to_string(), account: s.account.clone(), held };
    let found = made(&reader.all, &holder, records, &|seq| times.get(&seq).copied().unwrap_or_else(|| time_of(s, seq)));
    s.counted_from(found);
    !s.is_uncounted()
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/contexts_before_tests.rs"]
mod tests;
