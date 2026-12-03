//! `find.words` (`M25-P28e`): the conversations of this machine that hold every word typed, for the search panel of the window (the sixth icon of the toolbar) and for `lico find`.
//!
//! It is the search of `bot.find` with no Bot: the list is the Chats list the window shows (every conversation of this machine that a program wrote, in or out of Lico), the judge is the same (a conversation is a hit
//! when its title holds every word, or one saying does), the index of the conversations rules out the ones that cannot hold them, and a long record is read in the pieces the index names. What differs is the place
//! of the words and the call: the folder of a conversation is part of what the title is judged on (a word of a path finds the conversations held there), the call may take a person's patience (`TIME`) and not a
//! program's, and a long list of hits is read in pages (`after`: the name of the last conversation of the page before). A record is shown to the person who owns the machine, on the person's own connection: no action
//! of the tool `bot` runs this, so a program in a Bot's place cannot ask it.

use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::bots_chats::{self, handle_of, listed, Tuning as HistTuning};
use super::bots_read::{chats_text, history_json, search_in_folder, Ask, Chats, FINDERS, FINDING, READERS, READING};
use crate::bot_find::{self, Terms};
use crate::chats::ChatItem;
use crate::core::{Reply, Shared};
use crate::session::{now_secs, obj};
use crate::transfer;

/// How long a call may take: a person waits at the window for it (a program that asks `bot.find` waits `bot_find::TIME`), and the first search after the disk went cold reads the index back.
pub(super) const TIME: Duration = Duration::from_secs(8);

/// Where the page after this one starts: after the last hit when there are more hits than were kept, else after the last conversation looked at when the time ended the search before the end of the list.
/// `from` is the place of the first conversation of this page in `items`.
fn next_after(out: &Chats, items: &[ChatItem], from: usize) -> Option<String> {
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

/// `find.words`: the words of `query` in the conversations of this machine, `limit` hits from the page that follows `after`.
pub(super) fn find(shared: &Arc<Shared>, query: &str, limit: Option<usize>, after: Option<&str>) -> Reply {
    let terms = Terms::parse(query)?;
    let _searching = transfer::take(&FINDING, FINDERS).ok_or("busy")?;
    let _reading = transfer::take(&READING, READERS).ok_or("busy")?;
    let deadline = Instant::now() + TIME;
    find_in(shared, &listed(shared)?, &terms, limit, after, deadline)
}

/// `find` in the list `items` (the Chats list, newest first) and until `deadline`: the part the tests reach without the machine's own homes.
fn find_in(shared: &Arc<Shared>, items: &[ChatItem], terms: &Terms, limit: Option<usize>, after: Option<&str>, deadline: Instant) -> Reply {
    let limit = limit.unwrap_or(bot_find::DEFAULT_LIMIT).clamp(1, bot_find::MAX_LIMIT);
    let from = page_start(items, after).ok_or("record_not_found")?;
    let out = search_in_folder(shared, items, &Ask { dir: None, from, terms, limit, deadline }, &HistTuning::host(), bots_chats::now_ms());
    let (mut text, mut cut) = (format!("find: {}\n", terms.words().join(" ")), Vec::new());
    chats_text(&out, transfer::utc_offset(now_secs() as i64), &mut text, &mut cut);
    if out.matched == 0 {
        text.push_str("no evidence: no conversation of this machine holds every word\n");
    }
    if !cut.is_empty() {
        text.push_str(&format!("limits: {}\n", cut.join("; ")));
    }
    Ok(obj(json!({
        "words": terms.words(), "cut": cut, "text": text, "hits": hits_json(&out), "matched": out.matched, "looked": out.looked,
        "next": next_after(&out, items, from), "history": history_json(out.history.as_ref()),
    })))
}

#[cfg(test)]
#[path = "find_words_tests.rs"]
mod tests;
