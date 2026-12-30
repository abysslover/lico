//! Conversation word-search engine backing `find.words`: walks Chats records using the `lico-said` live store and `hist_corpus` FM-index,
//! reads large records in pieces (`bots_pieces`), redacts secrets (`bot_find::redact`), and formats summary text.

use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::Instant;

use super::bots_chats::{self, handle_of, read_chat, Note as HistNote, Tuning as HistTuning, Way, SEARCH_CAP, SEARCH_FILE};
use super::bots_pieces;
use super::said_live::{self, Kept};
use super::session_move::state_dir;
use crate::chats::ChatItem;
use crate::contexts::Of;
use crate::core::Shared;
use lico_records::{Found, Refusal};
use lico_said::{About, Sort, Sorts};
use lico_search::bot_find::{self, Terms};

/// Concurrent searches and conversation reads permitted at once.
pub(super) const FINDERS: usize = 2;
pub(super) const READERS: usize = 2;
pub(super) static FINDING: AtomicUsize = AtomicUsize::new(0);
pub(super) static READING: AtomicUsize = AtomicUsize::new(0);

/// Conversations whose words are read in one search when the index does not tell them apart (newest first); older ones are judged by title only.
const CHATS_READ: usize = 40;
/// Longest saying snippet shown per hit.
const SAID_CHARS: usize = 200;

pub(super) struct ChatHit {
    pub(super) handle: String,
    pub(super) at: u64,
    pub(super) title: String,
    pub(super) folder: Option<String>,
    pub(super) account: Option<String>,
    pub(super) open: Option<String>,
    pub(super) said: Option<String>,
    pub(super) sort: Sort,
    pub(super) gone: bool,
    pub(super) parent: Option<String>,
    pub(super) parent_gone: bool,
    pub(super) context: Option<Of>,
}

/// Which sorts of sayings a search looks in, and metadata for conversations known only via the live `lico-said` store.
#[derive(Clone, Copy)]
pub(super) struct Wanted<'a> {
    pub(super) sorts: Sorts,
    pub(super) others: Option<&'a HashMap<String, About>>,
    pub(super) begun: Option<&'a HashSet<String>>,
    pub(super) orphans: Option<&'a HashSet<String>>,
}

impl Wanted<'_> {
    #[cfg(test)]
    pub(super) const ALL: Wanted<'static> = Wanted { sorts: Sorts::ALL, others: None, begun: None, orphans: None };

    fn about(&self, item: &ChatItem) -> Option<&About> {
        self.others?.get(&handle_of(item))
    }

    fn of_title(&self, item: &ChatItem) -> Sort {
        match self.about(item) {
            Some(about) if about.sub => Sort::Sub,
            _ if self.begun.is_some_and(|begun| begun.contains(&handle_of(item))) => Sort::Between,
            _ => Sort::Main,
        }
    }
}

#[derive(Default)]
pub(super) struct Chats {
    pub(super) hits: Vec<ChatHit>,
    pub(super) matched: usize,
    pub(super) looked: usize,
    read: usize,
    pub(super) passed: usize,
    pub(super) ruled_out: usize,
    too_long: usize,
    titles_only: usize,
    huge: usize,
    spent: usize,
    pieces_left: usize,
    pub(super) cut: Option<&'static str>,
    pub(super) history: Option<HistNote>,
}

fn said_with(found: &Found, terms: &Terms, sorts: Sorts, of: Option<Sort>) -> Option<(String, Sort)> {
    let mut turn = false;
    let judge = |said: &lico_records::Said| if said_live::is_between(said.user, &said.text, &mut turn) { Sort::Between } else { Sort::Main };
    let judged: Vec<Sort> = found.said.iter().map(judge).collect();
    found.said.iter().zip(judged).rev().map(|(said, sort)| (said, of.unwrap_or(sort))).filter(|(_, sort)| sorts.has(*sort)).find_map(|(said, sort)| {
        let text = bot_find::redact(&said.text);
        terms.in_all(&text).then(|| (format!("{}: {}", if said.user { "person" } else { "agent" }, bot_find::snippet(&text, terms, SAID_CHARS)), sort))
    })
}

#[cfg(test)]
fn search_chats(items: &[ChatItem], terms: &Terms, limit: usize, deadline: Instant, ways: &[Way], read: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal>) -> Chats {
    search_chats_in(items, terms, limit, deadline, ways, read, false)
}

/// Optional dynamic piece-reading source for `search_sorts_in`: reads FM-index-named pieces newest-first against `budget`, stopping as soon as one piece yields a matching saying.
pub(super) struct PieceSource<'a> {
    masks: &'a [u64],
    budget: u64,
    read_piece: &'a dyn Fn(&ChatItem, u64) -> Result<Found, Refusal>,
}

#[cfg(test)]
fn search_chats_in(items: &[ChatItem], terms: &Terms, limit: usize, deadline: Instant, ways: &[Way], read: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal>, whole: bool) -> Chats {
    search_sorts_in(items, terms, limit, deadline, ways, read, whole, None, Wanted::ALL, None)
}

#[cfg(test)]
fn search_chats_in_with(items: &[ChatItem], terms: &Terms, limit: usize, deadline: Instant, ways: &[Way], read: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal>, whole: bool, pieces: Option<PieceSource<'_>>) -> Chats {
    search_sorts_in(items, terms, limit, deadline, ways, read, whole, pieces, Wanted::ALL, None)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn search_sorts_in(items: &[ChatItem], terms: &Terms, limit: usize, deadline: Instant, ways: &[Way], read: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal>, whole: bool, mut pieces: Option<PieceSource<'_>>, wanted: Wanted, kept: Option<&Kept>) -> Chats {
    let mut out = Chats::default();
    let (mut plain, mut undecided) = (0usize, false);
    'items: for (k, item) in items.iter().enumerate() {
        if Instant::now() >= deadline {
            out.cut = Some("time");
            break;
        }
        out.looked += 1;
        let title = bot_find::redact(&item.title);
        let way = ways.get(k).copied().unwrap_or(Way::Plain);
        let folder = item.cwd.as_deref().filter(|_| whole).map(|f| bot_find::redact(f));
        let head = match &folder {
            Some(f) => Cow::Owned(format!("{title}\n{f}")),
            None => title.clone(),
        };
        let about = wanted.about(item);
        let of = about.is_some_and(|about| about.sub).then_some(Sort::Sub);
        let of_title = wanted.of_title(item);
        let by_title = wanted.sorts.has(of_title) && terms.in_all(&head);
        let dynamic_mask = pieces.as_ref().and_then(|ps| ps.masks.get(k).copied()).unwrap_or(0);
        if dynamic_mask == 0 && whole && out.looked > 1 && (out.huge > 0 || !out.hits.is_empty()) && !by_title && matches!(way, Way::Spent | Way::Huge { left: 1.., .. }) {
            out.looked -= 1;
            out.cut = Some("budget");
            break;
        }
        let said = if by_title {
            Some(None)
        } else if dynamic_mask != 0 {
            if whole && out.hits.len() >= limit && out.matched > out.hits.len() {
                out.looked -= 1;
                break;
            }
            let ps = pieces.as_mut().unwrap();
            let handle = handle_of(item);
            let piece_ids: Vec<u64> = (0..lico_search::hist_pieces::MAX_PIECES as u64).rev().filter(|p| dynamic_mask >> p & 1 == 1).collect();
            let (mut read_any, mut failed, mut left_pieces, mut found_said) = (false, false, 0usize, None);
            for (idx, &p) in piece_ids.iter().enumerate() {
                let cost = bots_pieces::piece_cost(&handle, p);
                if cost > ps.budget {
                    if whole && out.looked > 1 && (out.huge > 0 || !out.hits.is_empty()) {
                        out.looked -= 1;
                        out.cut = Some("budget");
                        break 'items;
                    }
                    left_pieces += 1;
                    continue;
                }
                ps.budget -= cost;
                let res = {
                    let _until = lico_records::until(deadline);
                    (ps.read_piece)(item, p)
                };
                match res {
                    Err(_) if Instant::now() >= deadline => {
                        if out.looked > 1 {
                            out.looked -= 1;
                        } else {
                            out.spent += 1;
                            out.pieces_left += left_pieces + piece_ids.len().saturating_sub(idx);
                        }
                        out.cut = Some("time");
                        break 'items;
                    }
                    Ok(found) => {
                        read_any = true;
                        if let Some(line) = said_with(&found, terms, wanted.sorts, of) {
                            found_said = Some(line);
                            break;
                        }
                    }
                    Err(Refusal::Empty) => read_any = true,
                    Err(_) => {
                        read_any = true;
                        failed = true;
                        break;
                    }
                }
            }
            if read_any {
                out.read += 1;
                out.huge += 1;
                out.pieces_left += left_pieces;
                if failed {
                    out.passed += 1;
                }
            } else {
                out.spent += 1;
            }
            found_said.map(Some)
        } else if way == Way::Kept {
            match read(item, way) {
                Ok(found) => said_with(&found, terms, wanted.sorts, kept.and_then(|kept| kept.sort(item)).or(of)).map(Some),
                Err(_) if kept.is_some_and(Kept::is_cut) => {
                    undecided = true;
                    None
                }
                Err(_) => {
                    out.ruled_out += 1;
                    None
                }
            }
        } else if way == Way::Skip {
            out.ruled_out += 1;
            None
        } else if way == Way::Long {
            out.too_long += 1;
            None
        } else if way == Way::Spent {
            out.spent += 1;
            None
        } else if way == Way::Plain && plain >= CHATS_READ {
            out.titles_only += 1;
            None
        } else {
            if whole && out.hits.len() >= limit && out.matched > out.hits.len() {
                out.looked -= 1;
                break;
            }
            let result = {
                let _until = lico_records::until(deadline);
                read(item, way)
            };
            match result {
                Err(_) if Instant::now() >= deadline => {
                    if !matches!(way, Way::Huge { .. }) {
                        if out.looked > 1 {
                            out.looked -= 1;
                        } else {
                            out.spent += 1;
                        }
                        out.cut = Some("time");
                        break;
                    }
                    out.spent += 1;
                    None
                }
                result => {
                    out.read += 1;
                    if let Way::Huge { left, .. } = way {
                        out.huge += 1;
                        out.pieces_left += usize::from(left);
                    }
                    match result {
                        Ok(found) => {
                            plain += usize::from(way == Way::Plain);
                            said_with(&found, terms, wanted.sorts, of).map(Some)
                        }
                        Err(_) => {
                            out.passed += 1;
                            None
                        }
                    }
                }
            }
        };
        if let Some(said) = said {
            out.matched += 1;
            if out.hits.len() < limit {
                let (said, sort) = said.map_or((None, of_title), |(line, sort)| (Some(line), sort));
                let parent = about.map(|about| about.parent.clone()).filter(|parent| !parent.is_empty());
                out.hits.push(ChatHit {
                    handle: handle_of(item), at: item.updated_at, title: bot_find::clean(&title, 80).replace('"', "'"), folder: folder.as_deref().map(|f| bot_find::clean(f, 200)), account: item.account.clone(),
                    open: item.open_session.clone(), said, sort, gone: about.is_some_and(|about| about.gone), parent,
                    parent_gone: wanted.orphans.is_some_and(|orphans| orphans.contains(&handle_of(item))),
                    context: None,
                });
            }
        }
    }
    if undecided {
        out.cut.get_or_insert("time");
    }
    out
}

/// Parameters for searching conversations of this machine starting at `from`.
pub(super) struct Ask<'a> {
    pub(super) from: usize,
    pub(super) terms: &'a Terms,
    pub(super) limit: usize,
    pub(super) deadline: Instant,
    pub(super) wanted: Wanted<'a>,
}

fn narrowing_time(now: Instant, deadline: Instant) -> Instant {
    now + deadline.saturating_duration_since(now) / 2
}

/// Search conversations in `items` (newest first) using `said_live` and the `hist_corpus` FM-index when a state folder exists.
pub(super) fn search_in_folder(shared: &Arc<Shared>, items: &[ChatItem], ask: &Ask, tune: &HistTuning, now_ms: u64) -> Chats {
    let Ask { from, terms, limit, deadline, wanted } = *ask;
    let from = from.min(items.len());
    let kept = said_live::ask(terms, wanted.sorts, narrowing_time(Instant::now(), deadline));
    let read = |item: &ChatItem, way: Way| match way {
        Way::Kept => kept.as_ref().map_or(Err(Refusal::Empty), |kept| kept.read(item)),
        Way::Huge { pieces, .. } => bots_pieces::read(shared, item, pieces),
        _ => read_chat(shared, item, if way == Way::Deep { lico_search::hist_corpus::READ_BYTES } else { SEARCH_CAP }, SEARCH_FILE),
    };
    let Ok(state) = state_dir(shared) else {
        return search_sorts_in(&items[from..], terms, limit, deadline, &[], &read, true, None, wanted, None);
    };
    let stamps: Vec<_> = items.iter().map(|item| bots_chats::stamp_of(shared, item)).collect();
    let mine: Vec<usize> = (from..items.len()).collect();
    let mine_items: Vec<ChatItem> = mine.iter().map(|&k| items[k].clone()).collect();
    let stamp = |k: usize| stamps[k].as_ref().map(|s| (s.size, s.mtime_ns)).or_else(|| bots_chats::record_stamp(shared, &items[k]));
    let known: Vec<bool> = mine.iter().map(|&k| kept.as_ref().is_some_and(|kept| kept.knows(&items[k], || stamp(k)))).collect();
    let unknown: Vec<usize> = mine.iter().zip(&known).filter(|(_, known)| !**known).map(|(k, _)| *k).collect();
    let mut plan = bots_chats::plan(state, &stamps, &unknown, terms, narrowing_time(Instant::now(), deadline), tune, now_ms);
    if let Some(kept) = &kept {
        kept.join(&mut plan, &mine_items, &known);
    }
    let read_piece = |item: &ChatItem, k: u64| bots_pieces::read_piece(shared, item, k);
    let pieces = PieceSource { masks: &plan.piece_masks, budget: tune.huge_bytes, read_piece: &read_piece };
    let mut out = search_sorts_in(&mine_items, terms, limit, deadline, &plan.ways, &read, true, Some(pieces), wanted, kept.as_ref());
    let build_started = !said_live::is_here() && bots_chats::follow(shared, state, tune, now_ms, &plan, || bots_chats::candidates(items, &stamps)).0;
    let mut note = plan.note;
    if build_started {
        note.state = "building";
    }
    out.history = Some(note);
    out
}

/// Format unix seconds as `YYYY-MM-DD HH:MM` in the given UTC offset.
pub(super) fn when(secs: i64, offset: i64) -> String {
    let c = lico_util::time::civil(secs, offset);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute)
}

/// Render conversation search hits and limit notes for `find.words` text output.
pub(super) fn chats_text(chats: &Chats, offset: i64, text: &mut String, cut: &mut Vec<String>) {
    let ruled = if chats.ruled_out > 0 { format!(", {} ruled out by the index", chats.ruled_out) } else { String::new() };
    let long = if chats.too_long > 0 { format!(", {} too long to read", chats.too_long) } else { String::new() };
    let huge = if chats.huge > 0 { format!(", {} of them long records read in depth", chats.huge) } else { String::new() };
    let spent = if chats.spent > 0 { format!(", {} long records left unread", chats.spent) } else { String::new() };
    let spent = if chats.pieces_left > 0 { format!("{spent}, {} pieces of long records left unread", chats.pieces_left) } else { spent };
    text.push_str(&format!("chats: {} of {} that hold every word ({} looked at, {} read, {} could not be read{ruled}{long}{huge}{spent})\n", chats.hits.len(), chats.matched, chats.looked, chats.read, chats.passed));
    if let Some(history) = &chats.history {
        text.push_str(&format!("history: {}\n", history.words()));
    }
    for hit in &chats.hits {
        let said = hit.said.as_ref().map(|s| format!(" - {s}")).unwrap_or_default();
        let folder = hit.folder.as_ref().map(|f| format!(" ({f})")).unwrap_or_default();
        let sort = match hit.sort { Sort::Main => "", Sort::Between => " [between agents]", Sort::Sub => " [sub-agent]" };
        let context = super::find_contexts::tag(hit.context.as_ref());
        let gone = if hit.gone { " [its record is gone]" } else { "" };
        text.push_str(&format!("  {} {}{sort}{context}{gone} \"{}\"{folder}{said}\n", hit.handle, when(hit.at as i64, offset), hit.title));
    }
    cut.extend(chats.cut.map(|why| format!("chats: {why}")));
    if chats.spent > 0 {
        cut.push(format!("chats: {} long records that the index names were left unread, the budget or the time of this call for such records was used up", chats.spent));
    }
    if chats.pieces_left > 0 {
        cut.push(format!("chats: {} pieces of long records that the index names were left unread, the budget of this call for such records was used up", chats.pieces_left));
    }
    if chats.cut.is_none() && chats.titles_only > 0 {
        cut.push(format!("chats: the newest {CHATS_READ} were read, the older ones by title only"));
    }
}

/// JSON summary of the conversation FM-index state (`null` when absent).
pub(super) fn history_json(note: Option<&HistNote>) -> Value {
    note.map_or(Value::Null, |n| json!({"state": n.state, "ready": n.ready, "covered": n.covered, "uncovered": n.uncovered, "unread": n.unread, "unusable": n.unusable, "late": n.late, "failed": n.failed}))
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/bots_read_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/bots_read_time_tests.rs"]
mod time_tests;
#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/bots_read_pieces_tests.rs"]
mod pieces_tests;
