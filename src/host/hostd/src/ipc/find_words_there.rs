//! `find.words` with `ssh_host` (M30-P03): the words in the Local LLM chats kept in the home of another computer.
//!
//! Such a chat has no record on this computer (M30-P01), so the search of this machine cannot find a word of it. The search runs where the records are
//! (`ssh_kept_find` of the ssh component, through `ssh_port`): the far end names the chats whose title and folder, or one saying, hold every word, and of those only come back the note and the
//! sayings that hold the words. What comes back is judged again here, with the judge of this machine: the values of secrets are hidden first (`bot_find::redact`),
//! and a chat whose words were only in what is hidden is no hit, as on this computer. A saying longer than the part that came back cannot be judged whole here; the
//! far end's judgement stands for it.
//!
//! The answer has the shape of the search of this machine, each hit with the computer it is kept on, so that the window opens a hit as it opens the card of such
//! a chat (M30-P02). There is no index there: the records are read at each search, within the bounds of `ssh_kept_find`.

use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

use lico_search::bot_find::{self, Terms};

use super::super::bots_read::{when, FINDERS, FINDING};
use super::{too_late, within, TIME};
use crate::chats::kept::{self, KIND};
use crate::chats::ChatItem;
use crate::core::{Reply, Shared};
use crate::session::{now_secs, obj};
use crate::ssh_port::ssh_kept_find::{self, Found, Search};
use crate::ssh_port::valid_record_name;
use crate::transfer;

/// What a saying keeps on its line (the line of a hit of this machine keeps as much).
const SAID_CHARS: usize = 200;

/// One hit as the answer names it.
struct Hit {
    handle: String,
    at: u64,
    title: String,
    folder: String,
    open: Option<String>,
    said: Option<String>,
}

/// The newest saying that came back and holds every word once the secrets in it are hidden, as one line; a part of a longer saying is taken on the far end's word.
fn said_line(found: &Found, terms: &Terms) -> Option<String> {
    found.said.iter().find_map(|said| {
        let text = bot_find::redact(&said.text);
        (terms.in_all(&text) || !said.whole).then(|| {
            let line = bot_find::snippet(&text, terms, SAID_CHARS);
            let before = if said.cut_before && !line.starts_with("...") { "..." } else { "" };
            format!("{}: {before}{line}", if said.user { "person" } else { "agent" })
        })
    })
}

/// The hit `found` is, with the item the list of its folder would show for it; none when the words are only in what cannot be shown.
fn judged(found: &Found, item: ChatItem, terms: &Terms) -> Option<Hit> {
    let title = bot_find::redact(&item.title);
    let folder = bot_find::redact(item.cwd.as_deref().unwrap_or("~"));
    let said = if terms.in_all(&format!("{title}\n{folder}")) { None } else { Some(said_line(found, terms)?) };
    Some(Hit { handle: format!("{KIND}:{}", item.provider_session), at: item.updated_at, title: bot_find::clean(&title, 80).replace('"', "'"), folder: bot_find::clean(&folder, 200), open: item.open_session, said })
}

/// The answer of the call, from what the far end found.
fn answer(shared: &Shared, host: &str, terms: &Terms, search: Search) -> Reply {
    let items = kept::found(shared, host, search.found.iter().map(|f| f.kept.clone()).collect());
    let hits: Vec<Hit> = search.found.iter().zip(items).filter_map(|(found, item)| judged(found, item, terms)).collect();
    let matched = search.matched.saturating_sub(search.found.len() - hits.len());
    // more hold the words than came back in full: the page that follows starts after the last one that did; else, when the far end stopped early, after the last one it looked at
    let next = if search.matched > search.found.len() {
        search.found.last().map(|f| f.kept.name.clone())
    } else {
        search.last.clone().filter(|_| search.cut.is_some() && search.more)
    }
    .map(|name| format!("{KIND}:{name}"));
    let offset = lico_util::time::utc_offset(now_secs() as i64);
    let mut text = format!("find: {} in the chats kept on {host}\nchats: {} of {matched} that hold every word ({} looked at)\n", terms.words().join(" "), hits.len(), search.looked);
    for hit in &hits {
        let said = hit.said.as_ref().map(|s| format!(" - {s}")).unwrap_or_default();
        text.push_str(&format!("  {} {} \"{}\" ({}){said}\n", hit.handle, when(hit.at as i64, offset), hit.title, hit.folder));
    }
    if matched == 0 {
        text.push_str(&if search.cut.is_some() { "no evidence yet: the search ended before the end of the list\n".to_string() } else { format!("no evidence: no chat kept on {host} holds every word\n") });
    }
    let cut: Vec<String> = search.cut.map(|why| format!("chats: {why}")).into_iter().collect();
    if !cut.is_empty() {
        text.push_str(&format!("limits: {}\n", cut.join("; ")));
    }
    let hits: Vec<Value> = hits
        .iter()
        .map(|hit| json!({"handle": hit.handle, "program": KIND, "at": hit.at, "title": hit.title, "folder": hit.folder, "account": Value::Null, "session": hit.open, "said": hit.said, "ssh_host": host}))
        .collect();
    Ok(obj(json!({"words": terms.words(), "cut": cut, "text": text, "hits": hits, "matched": matched, "looked": search.looked, "next": next, "history": Value::Null, "ssh_host": host})))
}

/// The search itself: the words of `query` in the Local LLM chats kept on `host`, `limit` hits from the page that follows `after` (the name the answer before gave).
fn sought(shared: &Shared, host: &str, query: &str, limit: Option<usize>, after: Option<&str>) -> Reply {
    let terms = Terms::parse(query)?;
    let after = match after {
        Some(handle) => Some(handle.strip_prefix(KIND).and_then(|rest| rest.strip_prefix(':')).filter(|name| valid_record_name(name)).ok_or("bad_request")?),
        None => None,
    };
    let limit = limit.unwrap_or(bot_find::DEFAULT_LIMIT).clamp(1, bot_find::MAX_LIMIT.min(ssh_kept_find::HITS_MAX));
    answer(shared, host, &terms, ssh_kept_find::find(shared, host, KIND, terms.words(), limit, after)?)
}

/// `find.words` for the computer `host`. A query that is no search is refused before anything is asked; the call to that computer is one piece of work on a
/// thread of its own, at most `FINDERS` of them at once with the searches of this machine, and the caller is answered at `TIME` whatever that computer does.
pub(in crate::ipc) fn find(shared: &Arc<Shared>, host: &str, query: &str, limit: Option<usize>, after: Option<&str>) -> Reply {
    let terms = Terms::parse(query)?;
    let searching = transfer::take(&FINDING, FINDERS).ok_or("busy")?;
    let (shared, host, query, after) = (shared.clone(), host.to_string(), query.to_string(), after.map(str::to_string));
    within(TIME + Duration::from_millis(100), searching, move || sought(&shared, &host, &query, limit, after.as_deref()), || too_late(&terms))
}

#[cfg(test)]
#[path = "find_words_there_tests.rs"]
mod tests;
