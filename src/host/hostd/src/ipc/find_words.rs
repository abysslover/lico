//! `find.words` (`M25-P28e`): the conversations of this machine that hold every word typed, for the search panel of the window (the sixth icon of the toolbar) and for `lico find`.
//!
//! It is the search of `bot.find` with no Bot: the list is the Chats list the window shows (every conversation of this machine that a program wrote, in or out of Lico), the judge is the same (a conversation is a hit
//! when its title holds every word, or one saying does), the index of the conversations rules out the ones that cannot hold them, and a long record is read in the pieces the index names. What differs is the place
//! of the words and the call: the folder of a conversation is part of what the title is judged on (a word of a path finds the conversations held there), the call may take a person's patience (`TIME`) and not a
//! program's, and a long list of hits is read in pages (`after`: the name of the last conversation of the page before). A record is shown to the person who owns the machine, on the person's own connection: no action
//! of the tool `bot` runs this, so a program in a Bot's place cannot ask it.

use serde_json::{json, Value};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use super::bots_chats::{self, handle_of, listed, Tuning as HistTuning};
use super::bots_read::{chats_text, history_json, search_in_folder, Ask, Chats, FINDERS, FINDING, READERS, READING};
use lico_search::bot_find::{self, Terms};
use crate::chats::ChatItem;
use crate::core::{Reply, Shared};
use crate::session::{now_secs, obj};
use crate::transfer;

/// How long a call may take: a person waits at the window for it (a program that asks `bot.find` waits `bot_find::TIME`), and the first search after the disk went cold reads the index back.
pub(super) const TIME: Duration = Duration::from_secs(8);

/// Where the page after this one starts: after the last hit when there are more hits than were kept, else after the last conversation looked at when the time ended the search before the end of the list.
/// `from` is the place of the first conversation of this page in `items`.
pub(super) fn next_after(out: &Chats, items: &[ChatItem], from: usize) -> Option<String> {
    if out.matched > out.hits.len() {
        return out.hits.last().map(|hit| hit.handle.clone());
    }
    (out.cut.is_some() && out.looked > 0 && from + out.looked < items.len()).then(|| handle_of(&items[from + out.looked - 1]))
}

/// The place in `items` of the first conversation of the page that follows `after` (the whole list when none is named); `None` when that conversation is not in the list any more.
fn page_start(items: &[ChatItem], after: Option<&str>) -> Option<usize> {
    match after {
        None => Some(0),
        Some(handle) => items.iter().position(|item| handle_of(item) == handle).map(|at| at + 1),
    }
}

/// The hits as the window and the command read them: the name of the conversation, its program, the time it was last written, the title, the folder, the account and the session of Lico that holds it,
/// and the saying that holds the words (none when the title or the folder held them).
fn hits_json(out: &Chats) -> Vec<Value> {
    out.hits
        .iter()
        .map(|hit| {
            json!({"handle": hit.handle, "program": hit.handle.split(':').next().unwrap_or(""), "at": hit.at, "title": hit.title, "folder": hit.folder, "account": hit.account, "session": hit.open, "said": hit.said})
        })
        .collect()
}

/// The last line of the text when a page follows: what to add to the command to ask it (`lico find` prints the text, and a person at a terminal has no other
/// way to learn the place when the page ended at the time with no hit).
pub(super) fn next_line(text: &mut String, next: Option<&str>) {
    if let Some(place) = next {
        text.push_str(&format!("next page: --after {place}\n"));
    }
}

/// The answer of the call, from what a search found (`out`) and the name of the page that follows (`next`).
fn answer(terms: &Terms, out: &Chats, next: Option<String>) -> Reply {
    let (mut text, mut cut) = (format!("find: {}\n", terms.words().join(" ")), Vec::new());
    chats_text(out, lico_util::time::utc_offset(now_secs() as i64), &mut text, &mut cut);
    if out.matched == 0 {
        text.push_str(if out.cut.is_some() { "no evidence yet: the search ended before the end of the list\n" } else { "no evidence: no conversation of this machine holds every word\n" });
    }
    if !cut.is_empty() {
        text.push_str(&format!("limits: {}\n", cut.join("; ")));
    }
    next_line(&mut text, next.as_deref());
    Ok(obj(json!({
        "words": terms.words(), "cut": cut, "text": text, "hits": hits_json(out), "matched": out.matched, "looked": out.looked, "unreadable": out.passed, "next": next, "history": history_json(out.history.as_ref()),
    })))
}

/// What the call answers when the search was not back in time: nothing found, nothing looked at, no page to go on from (the search is still reading and the next ask may find the disk warm).
fn too_late(terms: &Terms) -> Reply {
    let mut out = Chats::default();
    out.cut = Some("time");
    answer(terms, &out, None)
}

/// Runs `work` on a thread of its own and waits for its reply at most `wait`. A read that waits for the disk cannot be called back at a deadline (the first search after the disk went cold waited 45 s for 8
/// records on this machine, in the uninterruptible wait for a page), so the call answers with `late` when the thread is not back and leaves the thread to end by itself, holding `keep` (its place among the
/// readers) until it does: the person's window is told at its time, whatever the disk does, as a Bot's search is (`bots_read::chats_apart`).
fn within<K: Send + 'static>(wait: Duration, keep: K, work: impl FnOnce() -> Reply + Send + 'static, late: impl FnOnce() -> Reply) -> Reply {
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new().name("find-words".into()).spawn(move || {
        let reply = work();
        drop(keep); // before the reply goes out: whoever has it may search again at once, and must not find this place still taken
        let _ = sender.send(reply);
    });
    if spawned.is_err() {
        return Err("busy");
    }
    receiver.recv_timeout(wait).unwrap_or_else(|_| late())
}

/// `find.words`: the words of `query` in the conversations of this machine, `limit` hits from the page that follows `after`. The list and the search are one piece of work on a thread of its own (the first
/// listing of a host that has just started takes a minute or more), and the call answers at `TIME` and a tenth of a second with what it has.
pub(super) fn find(shared: &Arc<Shared>, query: &str, limit: Option<usize>, after: Option<&str>) -> Reply {
    let terms = Terms::parse(query)?;
    let _searching = transfer::take(&FINDING, FINDERS).ok_or("busy")?;
    let reading = transfer::take(&READING, READERS).ok_or("busy")?;
    let deadline = Instant::now() + TIME;
    let wait = deadline.saturating_duration_since(Instant::now()) + Duration::from_millis(100);
    let (shared, words, after) = (shared.clone(), terms.clone(), after.map(str::to_string));
    within(wait, reading, move || find_in(&shared, &listed(&shared)?, &words, limit, after.as_deref(), deadline), || too_late(&terms))
}

/// `find` in the list `items` (the Chats list, newest first) and until `deadline`: the part the tests reach without the machine's own homes.
fn find_in(shared: &Arc<Shared>, items: &[ChatItem], terms: &Terms, limit: Option<usize>, after: Option<&str>, deadline: Instant) -> Reply {
    let limit = limit.unwrap_or(bot_find::DEFAULT_LIMIT).clamp(1, bot_find::MAX_LIMIT);
    let from = page_start(items, after).ok_or("record_not_found")?;
    let out = search_in_folder(shared, items, &Ask { dir: None, former: &[], from, terms, limit, deadline }, &HistTuning::host(), bots_chats::now_ms());
    answer(terms, &out, next_after(&out, items, from))
}

#[path = "find_words_there.rs"]
pub(super) mod there; // the same words in the chats kept on another computer (M30-P03)

#[cfg(test)]
#[path = "find_words_tests.rs"]
mod tests;
