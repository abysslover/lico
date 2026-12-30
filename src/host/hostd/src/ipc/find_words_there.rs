//! `find.words` with `ssh_host` (M30-P03, M30-P09): the words in the conversations kept in the home of another computer.
//!
//! A chat held on another computer has its record there: a Local LLM chat in the folder Lico keeps (M30-P01), a conversation of Claude Code or Codex where
//! that program wrote it, under the account of this host on that computer. None of them has a record on this computer, so the search of this machine cannot
//! find a word of them. The search runs where the records are (`ssh_kept_find` of the ssh component): the far end names the conversations
//! whose title and folder, or one saying, hold every word, and of those only come back what a list would show and the sayings that hold the words.
//!
//! What comes back is judged again here, with the judge of this machine. First what a program wrote on the side of the person is taken away with the rule of
//! `lico-sayings` (the output of a command, a notice, the instructions Codex reads: the far end sends them as it finds them). Then the values of secrets are
//! hidden (`bot_find::redact`), and a conversation whose words were only in what is taken away or hidden is no hit, as on this computer. A saying longer than
//! the part that came back cannot be judged whole here; the far end's judgement stands for it.
//!
//! The answer has the shape of the search of this machine, each hit with the computer it is kept on and, for a conversation of a program, its account, so that
//! the window opens a hit as it opens the card of such a chat. There is no index there: the records are read at each search, within the bounds of
//! `ssh_kept_find`, and a record too long for one call is gone on with by the page that follows (`next` then names a place inside it).

use serde_json::{json, Value};
use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use lico_chats::AccountsPort;
use lico_sayings::injected;
use lico_search::bot_find::{self, Terms};
use lico_ssh::ssh_kept_find::{self, Ask, Found, Said, Search, Source, Theirs};

use super::super::find_contexts::{contexts_of, named, tag};
use super::super::bots_read::{when, FINDERS, FINDING};
use super::{too_late, within, TIME};
use crate::chats::kept::{self, KIND};
use crate::chats::{clean_title, ChatItem};
use crate::contexts::Of;
use crate::core::{Reply, Shared};
use crate::session::{now_secs, obj};
use crate::transfer;

/// What a saying keeps on its line (the line of a hit of this machine keeps as much).
const SAID_CHARS: usize = 200;

/// One hit as the answer names it.
struct Hit {
    handle: String,
    program: String,
    account: Option<String>,
    at: u64,
    title: String,
    folder: String,
    open: Option<String>,
    said: Option<String>,
    context: Option<Of>,
}

/// What a saying that came back says here, none when the person did not say it: in a record of Claude Code or Codex the side of the person also holds what a
/// program wrote. The rule is the one of the lists of this machine; of a part that does not begin where the saying does, the beginning that came with it is asked.
fn said_here<'a>(program: &str, said: &'a Said) -> Option<Cow<'a, str>> {
    let begin = if said.cut_before { &said.start } else { &said.text };
    match program {
        "claude" if said.user && said.cut_before => (!injected::written_by_a_program(begin)).then_some(Cow::Borrowed(said.text.as_str())),
        "claude" if said.user => injected::person_text(&said.text).map(Cow::Owned),
        "codex" if said.user => (!lico_sayings::is_codex_system_text(begin)).then_some(Cow::Borrowed(said.text.as_str())),
        _ => Some(Cow::Borrowed(said.text.as_str())),
    }
}

/// The newest saying that came back and holds every word once what a program wrote is taken away and the secrets in it are hidden, as one line; a part of a
/// longer saying is taken on the far end's word.
fn said_line(program: &str, found: &Found, terms: &Terms) -> Option<String> {
    found.said.iter().find_map(|said| {
        let here = said_here(program, said)?;
        let text = bot_find::redact(&here);
        (terms.in_all(&text) || !said.whole).then(|| {
            let line = bot_find::snippet(&text, terms, SAID_CHARS);
            let before = if said.cut_before && !line.starts_with("...") { "..." } else { "" };
            format!("{}: {before}{line}", if said.user { "person" } else { "agent" })
        })
    })
}

/// The hit a conversation is, from the title and the folder a list would show for it; none when the words are only in what cannot be shown.
fn judged(found: &Found, program: &str, title: &str, folder: &str, terms: &Terms) -> Option<(String, String, Option<String>)> {
    let (title, folder) = (bot_find::redact(title), bot_find::redact(folder));
    let said = if terms.in_all(&format!("{title}\n{folder}")) { None } else { Some(said_line(program, found, terms)?) };
    Some((bot_find::clean(&title, 80).replace('"', "'"), bot_find::clean(&folder, 200), said))
}

/// The hit a record Lico keeps there is, with the item the list of its folder would show for it.
fn kept_hit(found: &Found, item: ChatItem, terms: &Terms) -> Option<Hit> {
    let (title, folder, said) = judged(found, KIND, &item.title, item.cwd.as_deref().unwrap_or("~"), terms)?;
    Some(Hit { handle: found.key.clone(), program: KIND.into(), account: None, at: item.updated_at, title, folder, open: item.open_session, said, context: None })
}

/// The session of this host that holds the conversation `theirs`, or else the one that went on from it (M33-P34), and the title a person or its first words gave that session.
fn open_of(shared: &Shared, theirs: &Theirs) -> Option<(String, Option<String>)> {
    let sessions = shared.sessions.read().unwrap();
    let named = |holds: &dyn Fn(&crate::session::Session) -> bool| {
        sessions.iter().find_map(|held| {
            let s = held.lock().unwrap();
            (!s.purged && holds(&s)).then(|| (s.id.clone(), s.settings.name.clone().or_else(|| s.auto_title.clone())))
        })
    };
    let now = |s: &crate::session::Session| {
        let number = s.codex_thread.as_deref().filter(|id| lico_util::shape::valid_provider_session(id)).unwrap_or(&s.id);
        s.provider == theirs.program && s.account.as_deref() == Some(theirs.account.as_str()) && number == theirs.session
    };
    let before = |s: &crate::session::Session| s.earlier.iter().any(|e| e.provider == theirs.program && e.account.as_deref() == Some(theirs.account.as_str()) && e.conversation == theirs.session);
    named(&now).or_else(|| named(&before))
}

/// The hit a conversation of Claude Code or Codex is: the card the list of its folder there would show (the title of the tab that holds it, or else its
/// first words; the folder its record names, or the home there).
fn theirs_hit(shared: &Shared, found: &Found, theirs: &Theirs, terms: &Terms) -> Option<Hit> {
    let open = open_of(shared, theirs);
    let raw = open.as_ref().and_then(|o| o.1.clone()).unwrap_or_else(|| theirs.first.clone());
    let (title, folder, said) = judged(found, &theirs.program, &clean_title(&raw, &theirs.program, &theirs.session), theirs.cwd.as_deref().unwrap_or("~"), terms)?;
    // the name of the conversation is the id the program gave it, which the card is opened by; `found.key` names its place in the list of the far end
    let handle = format!("{}:{}@{}", theirs.program, theirs.session, theirs.account);
    Some(Hit { handle, program: theirs.program.clone(), account: Some(theirs.account.clone()), at: theirs.changed_at, title, folder, open: open.map(|o| o.0), said, context: None })
}

/// The answer of the call, from what the far end found. `unasked`: how many accounts of this host on that computer were more than one call names.
fn answer(shared: &Shared, host: &str, terms: &Terms, search: Search, unasked: usize) -> Reply {
    let kept: Vec<_> = search.found.iter().filter_map(|f| if let Source::Kept(kept) = &f.source { Some(kept.clone()) } else { None }).collect();
    let mut items = kept::found(shared, host, kept).into_iter();
    let mut hits: Vec<Hit> = search
        .found
        .iter()
        .filter_map(|found| match &found.source {
            Source::Kept(_) => kept_hit(found, items.next()?, terms),
            Source::Theirs(theirs) => theirs_hit(shared, found, theirs, terms),
        })
        .collect();
    let asked: Vec<_> = hits.iter().map(|hit| (hit.program.as_str(), named(&hit.handle).unwrap_or_default().1, hit.open.as_deref())).collect();
    let contexts = contexts_of(shared, &asked);
    hits.iter_mut().zip(contexts).for_each(|(hit, of)| hit.context = of);
    let matched = search.matched.saturating_sub(search.found.len() - hits.len());
    // more hold the words than came back in full: the page that follows starts after the last one that did; else, when the far end stopped early, where it stopped
    let next = if search.matched > search.found.len() { search.found.last().map(|f| f.key.clone()) } else { search.last.clone().filter(|_| search.cut.is_some() && search.more) };
    let offset = lico_util::time::utc_offset(now_secs() as i64);
    let mut text = format!("find: {} in the chats kept on {host}\nchats: {} of {matched} that hold every word ({} looked at)\n", terms.words().join(" "), hits.len(), search.looked);
    for hit in &hits {
        let said = hit.said.as_ref().map(|s| format!(" - {s}")).unwrap_or_default();
        let context = tag(hit.context.as_ref());
        text.push_str(&format!("  {} {}{context} \"{}\" ({}){said}\n", hit.handle, when(hit.at as i64, offset), hit.title, hit.folder));
    }
    if matched == 0 {
        text.push_str(&if search.cut.is_some() { "no evidence yet: the search ended before the end of the list\n".to_string() } else { format!("no evidence: no chat kept on {host} holds every word\n") });
    }
    let mut cut: Vec<String> = search.cut.map(|why| format!("chats: {why}")).into_iter().collect();
    if search.capped {
        cut.push(format!("chats: more than {} names there, some were not looked at", ssh_kept_find::NAMES_MAX));
    }
    if unasked > 0 {
        cut.push(format!("accounts: {unasked} more than the {} one search names", ssh_kept_find::ACCOUNTS_MAX));
    }
    if !cut.is_empty() {
        text.push_str(&format!("limits: {}\n", cut.join("; ")));
    }
    super::next_line(&mut text, next.as_deref());
    let hits: Vec<Value> = hits
        .iter()
        .map(|hit| {
            let mut said = json!({"handle": hit.handle, "program": hit.program, "at": hit.at, "title": hit.title, "folder": hit.folder, "account": hit.account, "session": hit.open, "said": hit.said, "ssh_host": host});
            if let Some(of) = &hit.context { said["context"] = of.json(); }
            said
        })
        .collect();
    Ok(obj(json!({"words": terms.words(), "cut": cut, "text": text, "hits": hits, "matched": matched, "looked": search.looked, "unreadable": 0, "next": next, "history": Value::Null, "ssh_host": host})))
}

/// The accounts of this host on the computer `host` whose program keeps conversations the far end reads: the name of each and its program.
fn accounts_there(shared: &Shared, host: &str) -> Vec<(String, String)> {
    let all = crate::chats_port::HostAccountsPort.snapshot(shared);
    all.into_iter().filter(|a| a.ssh_host.as_deref() == Some(host) && ssh_kept_find::searched(&a.id, &a.provider)).map(|a| (a.id, a.provider)).collect()
}

/// The search itself: the words of `query` in the conversations kept on `host`, `limit` hits from the page that starts at `after` (the place the answer before
/// gave as `next`).
fn sought(shared: &Shared, host: &str, query: &str, limit: Option<usize>, after: Option<&str>) -> Reply {
    let terms = Terms::parse(query)?;
    if after.is_some_and(|place| !ssh_kept_find::valid_place(KIND, place)) {
        return Err("bad_request");
    }
    let limit = limit.unwrap_or(bot_find::DEFAULT_LIMIT).clamp(1, bot_find::MAX_LIMIT.min(ssh_kept_find::HITS_MAX));
    let mut accounts = accounts_there(shared, host);
    let unasked = accounts.len().saturating_sub(ssh_kept_find::ACCOUNTS_MAX);
    accounts.truncate(ssh_kept_find::ACCOUNTS_MAX);
    answer(shared, host, &terms, ssh_kept_find::find(shared, host, KIND, &Ask { words: terms.words(), accounts: &accounts, limit, after })?, unasked)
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
#[path = "../../../../../tests/host/hostd/unit/ipc/find_words_there_tests.rs"]
mod tests;
