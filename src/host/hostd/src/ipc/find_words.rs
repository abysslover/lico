//! `find.words` (`M25-P28e`): the conversations of this machine that hold every word typed, for the search panel of the window (the sixth icon of the toolbar) and for `lico find`.
//!
//! It is the search of `bot.find` with no Bot: the list is the Chats list the window shows (every conversation of this machine that a program wrote, in or out of Lico), the judge is the same (a conversation is a hit
//! when its title holds every word, or one saying does), the index of the conversations rules out the ones that cannot hold them, and a long record is read in the pieces the index names. What differs is the place
//! of the words and the call: the folder of a conversation is part of what the title is judged on (a word of a path finds the conversations held there), the call may take a person's patience (`TIME`) and not a
//! program's, and a long list of hits is read in pages (`after`: the name of the last conversation of the page before). A record is shown to the person who owns the machine, on the person's own connection: no action
//! of the tool `bot` runs this, so a program in a Bot's place cannot ask it.

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use super::bots_chats::{self, handle_of, listed, Tuning as HistTuning};
use super::bots_read::{chats_text, history_json, search_in_folder, Ask, Chats, Wanted, FINDERS, FINDING, READERS, READING};
use super::find_contexts::{contexts_of, named};
use super::said_live;
use lico_said::{About, Sort, Sorts};
use lico_search::bot_find::{self, Terms};
use crate::chats::ChatItem;
use crate::core::{Reply, Shared};
use crate::session::{now_secs, obj, State};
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
/// the saying that holds the words (none when the title or the folder held them), of which sort it is, whether the record of the conversation is gone, the conversation that a sub-agent worked for in the end, and whether the record of that one is gone.
fn hits_json(out: &Chats) -> Vec<Value> {
    out.hits
        .iter()
        .map(|hit| {
            let mut said = json!({"handle": hit.handle, "program": hit.handle.split(':').next().unwrap_or(""), "at": hit.at, "title": hit.title, "folder": hit.folder, "account": hit.account, "session": hit.open, "said": hit.said, "sort": sort_word(hit.sort), "gone": hit.gone, "parent": hit.parent, "parent_gone": hit.parent_gone});
            if let Some(of) = &hit.context { said["context"] = of.json(); }
            said
        })
        .collect()
}

const SORTS: [(Sort, &str); 3] = [(Sort::Main, "main"), (Sort::Between, "between"), (Sort::Sub, "sub")];

fn sort_word(sort: Sort) -> &'static str {
    SORTS.iter().find(|(one, _)| *one == sort).map_or("main", |(_, word)| word)
}

/// The sorts a request names in a list of words, each once at the most; all when it names none. None: it is no such list.
pub(super) fn sorts_of(named: Option<&Value>) -> Option<Sorts> {
    let Some(named) = named else { return Some(Sorts::ALL) };
    let named: Vec<&str> = named.as_array()?.iter().map(Value::as_str).collect::<Option<_>>()?;
    let known = named.iter().all(|word| SORTS.iter().any(|(_, one)| one == word));
    let twice = named.iter().enumerate().any(|(k, word)| named[..k].contains(word));
    let has = |word| named.contains(&word);
    (known && !twice && !named.is_empty()).then(|| Sorts { main: has("main"), between: has("between"), sub: has("sub") })
}

/// How many starters a sub-agent of a sub-agent is followed through (a ring has no end).
const DEEP: usize = 16;

/// The conversations a search looks at, in the order it looks at them, and what is known of those that only the store answers for.
struct InOrder {
    items: Vec<ChatItem>,
    abouts: HashMap<String, About>,
    /// The sub-agents whose starter has no record any more.
    orphans: HashSet<String>,
}

/// The conversations a search of these sorts looks at: those of the person and of agents among each other from the newest on, then those of sub-agents from the newest on. `others` are the ones only the store
/// answers for; one that `listed` names too has lost its record, or is a sub-agent. The parent of a sub-agent is said to be the conversation at the root of it, which a person can go on with, and the folder is the one of that, where
/// it is known: it is what the window opens.
fn in_order(listed: Vec<ChatItem>, mut others: Vec<(ChatItem, About)>, sorts: Sorts) -> InOrder {
    others.sort_by_cached_key(|(item, _)| handle_of(item)); // they come in no order: a page has to find those of one second in the same one again
    let (mut ours, mut subs, mut abouts) = (listed, Vec::new(), HashMap::new());
    let places: HashMap<String, usize> = ours.iter().enumerate().map(|(k, item)| (handle_of(item), k)).collect();
    for (item, about) in others {
        let handle = handle_of(&item);
        match places.get(&handle) {
            Some(k) => ours[*k].recorded &= !about.gone,
            None => ours.push(item),
        }
        abouts.insert(handle, about);
    }
    let is_sub = |item: &ChatItem| abouts.get(&handle_of(item)).is_some_and(|about| about.sub);
    subs.extend(ours.extract_if(.., |item| is_sub(item)));
    let mut orphans = HashSet::new();
    if sorts.sub {
        let folders: HashMap<String, Option<String>> = ours.iter().map(|item| (handle_of(item), item.cwd.clone())).collect();
        let roots: Vec<Option<String>> = subs.iter().map(|sub| root_of(&handle_of(sub), &abouts)).collect(); // (all of them before the first is written down: they are found through each other)
        for (sub, root) in subs.iter_mut().zip(roots) {
            let handle = handle_of(sub);
            if let Some(root) = &root {
                if let Some(Some(folder)) = folders.get(root) {
                    sub.cwd = Some(folder.clone());
                }
                if !folders.contains_key(root) || abouts.get(root).is_some_and(|about| about.gone) {
                    orphans.insert(handle.clone());
                }
            }
            if let Some(about) = abouts.get_mut(&handle) {
                about.parent = root.unwrap_or_default();
            }
        }
    }
    if !sorts.main && !sorts.between {
        ours.clear();
    }
    if !sorts.sub {
        subs.clear();
    }
    for list in [&mut ours, &mut subs] {
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at)); // (it keeps the order of the list among those of one second)
    }
    ours.append(&mut subs);
    InOrder { items: ours, abouts, orphans }
}

/// Names the session of Lico that holds a conversation without a record, where there is one: its tab still shows what was said. The account is not asked for, since a session outlives the account it had.
fn held_by_sessions(shared: &Shared, items: &mut [ChatItem]) {
    let sessions = shared.sessions.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let mut held: HashMap<(String, String), (u8, String, &'static str)> = HashMap::new();
    let mut takes = |key: (String, String), rank: u8, id: &str, state: &'static str| {
        if held.get(&key).is_none_or(|(was, ..)| rank > *was) {
            held.insert(key, (rank, id.to_string(), state));
        }
    };
    for session in sessions {
        let s = session.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let state = match s.state {
            State::Running => "running",
            State::Disconnected => "disconnected",
            _ => continue,
        };
        if s.purged { continue; }
        // one it went on from is in its tab too, unless another session holds it now; an open session comes before one that ended on a change of program (M33-P59)
        let open = u8::from(!s.tab_closed) * 2;
        for before in &s.earlier { takes((before.provider.clone(), before.conversation.clone()), open, &s.id, state); }
        if let Some(thread) = s.codex_thread.as_deref() {
            takes((s.provider.to_string(), thread.to_string()), open + 1, &s.id, state);
        }
    }
    for item in items.iter_mut().filter(|item| !item.recorded && item.open_session.is_none()) {
        if let Some((_, session, state)) = held.get(&(item.provider.clone(), item.provider_session.clone())) {
            (item.open_session, item.open_state) = (Some(session.clone()), Some(*state));
        }
    }
}

/// The conversation a sub-agent works for in the end. None: that is not known.
fn root_of(sub: &str, abouts: &HashMap<String, About>) -> Option<String> {
    let mut at = sub;
    for _ in 0..DEEP {
        match abouts.get(at) {
            Some(about) if about.sub && about.parent.is_empty() => return None,
            Some(about) if about.sub => at = &about.parent,
            _ => return Some(at.to_string()),
        }
    }
    None
}

/// Says of each hit which context of a session it is; of a sub-agent the one it worked for.
fn say_contexts(shared: &Shared, out: &mut Chats) {
    let asked: Vec<_> = out.hits.iter().map(|hit| { let (program, number) = named(hit.parent.as_deref().unwrap_or(&hit.handle)).unwrap_or_default(); (program, number, hit.open.as_deref()) }).collect();
    let found = contexts_of(shared, &asked);
    for (hit, of) in out.hits.iter_mut().zip(found) { hit.context = of; }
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

/// `find.words`: the words of `query` in the conversations of this machine of the sorts `sorts`, `limit` hits from the page that follows `after`. The list and the search are one piece of work on a thread of its own (the first
/// listing of a host that has just started takes a minute or more), and the call answers at `TIME` and a tenth of a second with what it has.
pub(super) fn find(shared: &Arc<Shared>, query: &str, limit: Option<usize>, after: Option<&str>, sorts: Sorts) -> Reply {
    let terms = Terms::parse(query)?;
    let _searching = transfer::take(&FINDING, FINDERS).ok_or("busy")?;
    let reading = transfer::take(&READING, READERS).ok_or("busy")?;
    let deadline = Instant::now() + TIME;
    let wait = deadline.saturating_duration_since(Instant::now()) + Duration::from_millis(100);
    let (shared, words, after) = (shared.clone(), terms.clone(), after.map(str::to_string));
    let work = move || {
        let listed = listed(&shared)?;
        let others = said_live::others(&listed, deadline);
        let mut found = in_order(listed, others, sorts);
        held_by_sessions(&shared, &mut found.items);
        let begun = said_live::begun_by_agents(deadline);
        let wanted = Wanted { sorts, others: Some(&found.abouts), begun: Some(&begun), orphans: Some(&found.orphans) };
        match find_in(&shared, &found.items, &words, limit, after.as_deref(), deadline, wanted) {
            Err("record_not_found") if said_live::is_opening() => Err("busy"), // the page before ended at one that only the store knows, and the store is not open yet
            reply => reply,
        }
    };
    within(wait, reading, work, || too_late(&terms))
}

/// `find` in the list `items` (in the order of `in_order`) and until `deadline`: the part the tests reach without the machine's own homes.
fn find_in(shared: &Arc<Shared>, items: &[ChatItem], terms: &Terms, limit: Option<usize>, after: Option<&str>, deadline: Instant, wanted: Wanted) -> Reply {
    let limit = limit.unwrap_or(bot_find::DEFAULT_LIMIT).clamp(1, bot_find::MAX_LIMIT);
    let from = page_start(items, after).ok_or("record_not_found")?;
    let mut out = search_in_folder(shared, items, &Ask { from, terms, limit, deadline, wanted }, &HistTuning::host(), bots_chats::now_ms());
    say_contexts(shared, &mut out);
    answer(terms, &out, next_after(&out, items, from))
}

#[path = "find_words_there.rs"]
pub(super) mod there; // the same words in the chats kept on another computer (M30-P03)

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/find_words_tests.rs"]
mod tests;
