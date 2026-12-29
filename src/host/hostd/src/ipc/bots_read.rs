//! `bot.find` and `bot.session` (M25-P28c): what a pinned Bot reads of its own folder.
//!
//! The Bot only reads (the owner's answer to OD-174): the files and the commits of the folder it is pinned into (`bot_find`, a leaf that knows no other module), and the conversations that were held in that
//! folder or below it. Those are found among the ones the Chats list knows (`chats::collect`: this machine, every account, the programs' own default homes) and are read from the program's own record
//! (`records`: what was said, nothing else). A conversation is named by a handle, `provider:id` (`provider:id@account` when an account of Lico holds it), which `find` gives and `session` takes back; one that
//! was held in no folder of the Bot is `not_in_folder`. Everything shown has gone through `bot_find::redact`, and the text of a conversation says in its header that it is data, never instructions.
//!
//! The search of the conversations runs on a thread of its own and is waited for until the deadline of the call: when the list of the machine is slow (the first listing is) or a record is long, the answer
//! says `time` and goes on without them. At most `READERS` of those threads (and of the reads of `session`) exist at once. This is a part of the `ipc` module, as `bots_ops` is, so that the cycle of the hubs
//! does not grow.
//!
//! The conversations are searched with the help of the index of the host (`bots_chats`, `hist_corpus`): it tells which of them cannot hold every word (they are not read) and which are likely to (they are read
//! as far as the index's text goes, whatever their age); the others are read as before, the newest `CHATS_READ` of them. The index never answers: whatever it keeps is read and judged here as ever.

use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use super::bots_chats::{self, handle_of, listed, read_chat, Note as HistNote, Tuning as HistTuning, Way, BIG_FILE, SEARCH_CAP, SEARCH_FILE};
use super::bots_pieces;
use super::bots_ops::state_dir;
use super::said_live::{self, Kept};
use lico_said::{About, Sort, Sorts};
use lico_search::bot_find::{self, Commit, Files, Terms};
use lico_search::bot_index::{self, Note, Place};
use lico_bots::bots::{self, Bot};
use crate::chats::{norm_path, ChatItem};
use crate::continuation::{self, Head, Times};
use crate::contexts::Of;
use crate::core::{Reply, Shared};
use crate::records;
use lico_records::{Found, Refusal};
use crate::session::{now_secs, obj};
use crate::transfer;

/// Searches at once, and reads of conversations at once (the threads of a search of conversations count too).
pub(super) const FINDERS: usize = 2;
pub(super) const READERS: usize = 2;
pub(super) static FINDING: AtomicUsize = AtomicUsize::new(0);
pub(super) static READING: AtomicUsize = AtomicUsize::new(0);

/// The conversations whose words are read in one search when the index does not tell them apart (the newest of the folder); the others are looked at by their title only.
const CHATS_READ: usize = 40;
/// Of one conversation that is read for `session`: the newest bytes of what was said that are kept, and the longest record file.
const READ_CAP: usize = 4 << 20;
/// A page of a conversation: the text of the default one, of the longest one and of the shortest one (the head of the text takes `continuation::HEAD_RESERVE` of it, so the shortest leaves 2 KiB for
/// what was said).
pub(super) const PAGE: usize = 24 << 10;
pub(super) const PAGE_MAX: usize = 48 << 10;
pub(super) const PAGE_MIN: usize = continuation::HEAD_RESERVE + 2048;
/// The longest text of an answer to `find`.
const TEXT_MAX: usize = 48 << 10;
/// The longest saying line a hit shows.
const SAID_CHARS: usize = 200;

/// Which of the three places a search looks in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Kinds {
    pub(super) files: bool,
    pub(super) commits: bool,
    pub(super) chats: bool,
}

impl Kinds {
    /// `files`, `commits`, `chats`, or all three (none or `all`); `None` for any other word.
    pub(super) fn parse(kind: Option<&str>) -> Option<Kinds> {
        let (files, commits, chats) = match kind {
            None | Some("all") => (true, true, true),
            Some("files") => (true, false, false),
            Some("commits") => (false, true, false),
            Some("chats") => (false, false, true),
            _ => return None,
        };
        Some(Kinds { files, commits, chats })
    }
}

/// The Bot a request names, by its address or its bare id: `bad_request` for anything else, `unknown_bot` for one that is not pinned.
pub(super) fn bot_of(shared: &Shared, address: &str) -> Result<Bot, &'static str> {
    if !bots::valid_text(address) {
        return Err("bad_request");
    }
    let state = shared.cfg.registry_dir.parent().ok_or("settings_failed")?;
    let all = bots::load(state).map_err(|_| "settings_failed")?;
    bots::find(&all, address).cloned().ok_or("unknown_bot")
}

/// Whether `folder` is `dir` or inside it (a folder is inside it by whole names: `/a/bc` is not inside `/a/b`).
pub(super) fn within(dir: &str, folder: &str) -> bool {
    let (dir, folder) = (norm_path(dir), norm_path(folder));
    folder == dir || (folder.starts_with(dir) && (dir == "/" || folder.as_bytes().get(dir.len()) == Some(&b'/')))
}

/// The program, the id and the account a handle names; none for a handle of another shape.
fn parse_handle(text: &str) -> Option<(&str, &str, Option<&str>)> {
    let (provider, rest) = text.split_once(':')?;
    let (id, account) = match rest.split_once('@') {
        Some((id, account)) => (id, Some(account)),
        None => (rest, None),
    };
    let plain = |id: &str| lico_util::shape::valid_provider_session(id);
    (lico_records::PROGRAMS.contains(&provider) && plain(id) && account.is_none_or(plain)).then_some((provider, id, account))
}

/// Whether `item` is the conversation of a handle's account: none means the program's own home.
fn held_by(item: &ChatItem, account: Option<&str>) -> bool {
    match account {
        Some(account) => item.account.as_deref() == Some(account),
        None => item.account.as_deref().is_none_or(|a| crate::native::provider_of(a) == Some(item.provider.as_str())),
    }
}

/// Whether a conversation held in `folder` is a Bot's: held in its folder `dir` or below it, or (M25-P28d) in a folder it worked for before the person moved it (`former`) or below one.
fn held_in(dir: &str, former: &[String], folder: &str) -> bool {
    within(dir, folder) || former.iter().any(|f| within(f, folder))
}

/// The former folders of a Bot that are still its own: a folder that another Bot holds now is that Bot's, so a Bot that gave one up does not read the conversations of the project that came there after it.
pub(super) fn former_of(shared: &Shared, bot: &Bot) -> Vec<String> {
    let others: Vec<String> = state_dir(shared).ok().and_then(|state| bots::load(state).ok()).map(|all| all.into_iter().filter(|b| b.id != bot.id).map(|b| b.dir).collect()).unwrap_or_default();
    bot.former.iter().filter(|f| !others.contains(f)).cloned().collect()
}

/// The places in `items` of those held in `dir` (or a former folder) or below it.
fn indices_below(items: &[ChatItem], dir: &str, former: &[String]) -> Vec<usize> {
    (0..items.len()).filter(|&k| items[k].cwd.as_deref().is_some_and(|c| held_in(dir, former, c))).collect()
}

/// Of `items`, those held in `dir` (or a former folder) or below it.
fn below(items: Vec<ChatItem>, dir: &str, former: &[String]) -> Vec<ChatItem> {
    items.into_iter().filter(|it| it.cwd.as_deref().is_some_and(|c| held_in(dir, former, c))).collect()
}

pub(super) struct ChatHit {
    pub(super) handle: String,
    pub(super) at: u64,
    pub(super) title: String,
    /// The folder the conversation was held in, as the search of the whole machine shows it (a Bot's search does not: every conversation it finds is in the Bot's folder); the words may be in it.
    pub(super) folder: Option<String>,
    /// The account of Lico (or the program's own home) that holds the conversation, and the session of Lico that has it open, as the Chats list says them (the window opens a hit as it opens a card).
    pub(super) account: Option<String>,
    pub(super) open: Option<String>,
    /// The newest saying that holds every word (who, and the line around the first word); none when the title (or the folder) held them.
    pub(super) said: Option<String>,
    /// Who speaks with whom in it (M33-P52), whether its record is gone, so that only the store has what was said, and for one of a sub-agent the conversation that started it.
    pub(super) sort: Sort,
    pub(super) gone: bool,
    pub(super) parent: Option<String>,
    pub(super) parent_gone: bool,
    /// Which context of a session it is, or for a sub-agent the one that started it (M33-P59); the search of the whole machine says it.
    pub(super) context: Option<Of>,
}

/// Which sorts of sayings a search looks in, and what the conversations are that no list has beside the store (M33-P52), by their name.
#[derive(Clone, Copy)]
pub(super) struct Wanted<'a> {
    pub(super) sorts: Sorts,
    pub(super) others: Option<&'a HashMap<String, About>>,
    /// The conversations another agent began: their titles are what that one said.
    pub(super) begun: Option<&'a HashSet<String>>,
    /// The sub-agents of `others` whose starter is gone too: the window has nothing to open for them.
    pub(super) orphans: Option<&'a HashSet<String>>,
}

impl Wanted<'_> {
    pub(super) const ALL: Wanted<'static> = Wanted { sorts: Sorts::ALL, others: None, begun: None, orphans: None };

    fn about(&self, item: &ChatItem) -> Option<&About> {
        self.others?.get(&handle_of(item))
    }

    /// Of which sort a title is: that of the conversation, by who began it.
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
    /// Conversations the index ruled out (they were not read), ones whose record the index knows to be longer than a search opens (they were not tried), and ones that only their title was looked at (the index
    /// told nothing of them and the newest `CHATS_READ` had been read).
    pub(super) ruled_out: usize,
    too_long: usize,
    titles_only: usize,
    /// Records longer than a search opens that the index named and the search read in depth (they are in `read` too), ones it named and left, the budget of the call being used up, and the pieces of the ones it
    /// read that it left for the same reason.
    huge: usize,
    spent: usize,
    pieces_left: usize,
    pub(super) cut: Option<&'static str>,
    /// How the index of the conversations stood (none when the host keeps none).
    pub(super) history: Option<HistNote>,
}

/// The newest saying of a conversation that holds every word and is of one of the sorts, as one line. `of` is the sort of all of them when that is known; else each is judged by what began its turn, and what is
/// said before the first beginning in `found` counts as said to the person.
fn said_with(found: &Found, terms: &Terms, sorts: Sorts, of: Option<Sort>) -> Option<(String, Sort)> {
    let mut turn = false;
    let judge = |said: &lico_records::Said| if said_live::is_between(said.user, &said.text, &mut turn) { Sort::Between } else { Sort::Main };
    let judged: Vec<Sort> = found.said.iter().map(judge).collect();
    found.said.iter().zip(judged).rev().map(|(said, sort)| (said, of.unwrap_or(sort))).filter(|(_, sort)| sorts.has(*sort)).find_map(|(said, sort)| {
        let text = bot_find::redact(&said.text);
        terms.in_all(&text).then(|| (format!("{}: {}", if said.user { "person" } else { "agent" }, bot_find::snippet(&text, terms, SAID_CHARS)), sort))
    })
}

/// The search of a Bot's conversations as the tests ask it (no folder in the judge); the host's calls go through `search_in_folder`, which names the place.
#[cfg(test)]
fn search_chats(items: &[ChatItem], terms: &Terms, limit: usize, deadline: Instant, ways: &[Way], read: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal>) -> Chats {
    search_chats_in(items, terms, limit, deadline, ways, read, false)
}

/// Optional dynamic piece-reading source for `search_chats_in_with`: reads FM-index-named pieces newest-first against `budget`, stopping as soon as one piece yields a matching saying (`M33-P32`).
pub(super) struct PieceSource<'a> {
    masks: &'a [u64],
    budget: u64,
    read_piece: &'a dyn Fn(&ChatItem, u64) -> Result<Found, Refusal>,
}

/// Search `items` (newest first) as `search_chats_in_with` without dynamic piece reading (used by unit tests with explicit `ways` and by hosts without a state folder).
#[cfg(test)]
fn search_chats_in(items: &[ChatItem], terms: &Terms, limit: usize, deadline: Instant, ways: &[Way], read: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal>, whole: bool) -> Chats {
    search_sorts_in(items, terms, limit, deadline, ways, read, whole, None, Wanted::ALL, None)
}

#[cfg(test)]
fn search_chats_in_with(items: &[ChatItem], terms: &Terms, limit: usize, deadline: Instant, ways: &[Way], read: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal>, whole: bool, pieces: Option<PieceSource<'_>>) -> Chats {
    search_sorts_in(items, terms, limit, deadline, ways, read, whole, pieces, Wanted::ALL, None)
}

/// The conversations of `items` (newest first) whose title, or one saying, holds every word. `ways` says how each is read (a shorter list leaves the rest `Plain`): the ones the index rules out are not read, the
/// ones it knows to be too long to open are not tried (counted apart, and they take none of the newest `CHATS_READ`), the ones it names are read in depth (`read` is told, and reads as far as the index's text
/// goes), and of the others the newest `CHATS_READ` readable ones are read, each as the plain search always read it. A record that cannot be read is counted and passed over without consuming `CHATS_READ`; the time ends it.
///
/// With `whole` the search is the one of the whole machine (`M25-P28e`), which has two rules a Bot's search does not. The folder of a conversation is part of what the title is judged on (it finds a conversation
/// by a word of its path; the title and the folder are one line, so a word of each may be typed together), where a Bot's search does not ask for it: every conversation it looks at is in the Bot's folder, and its path
/// would hold any word of the Bot's address. And it is read in pages: the page ends before the first long record that the budget of the call could not pay for in full (`cut` says `budget`, once something has been
/// found or read from the budget on this page), so that the page that follows starts at that record with a budget of its own and no record is passed over for good (a Bot's search has no page to go on from: it leaves
/// such a record, counted, and goes on).
///
/// `wanted` says which sorts of sayings are looked for. The title speaks for the conversation of the person, or for that of a sub-agent: a search that asks for neither does not judge it. `kept` is what the store
/// found, which knows the sort of each saying it gives.
#[allow(clippy::too_many_arguments)] // the parts of one search, which the tests give one by one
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
        // the page ends here, once this page already has hits or spent huge budget, when the budget could not pay in full for a long record that its title does not find: the page that follows starts at it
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
            // it costs nothing, so a full page still counts how many there are
            match read(item, way) {
                Ok(found) => said_with(&found, terms, wanted.sorts, kept.and_then(|kept| kept.sort(item)).or(of)).map(Some),
                Err(_) if kept.is_some_and(Kept::is_cut) => {
                    undecided = true; // only the store has it, and the time was up before it was looked through: the answer says so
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
            out.too_long += 1; // the read would fail as it did when the index was made; it takes none of the newest `CHATS_READ` either
            None
        } else if way == Way::Spent {
            out.spent += 1; // named by the index, and the budget of bytes of long records is used up: its title was judged, and the answer says that it was left
            None
        } else if way == Way::Plain && plain >= CHATS_READ {
            out.titles_only += 1;
            None
        } else {
            if whole && out.hits.len() >= limit && out.matched > out.hits.len() {
                out.looked -= 1;
                break;
            }
            // a record is read as a stream, and the call does not wait for the end of it: whatever the way, the read stops at the deadline of the call
            let result = {
                let _until = lico_records::until(deadline);
                read(item, way)
            };
            match result {
                // the call's time came while a record was being read (the reader stops at the deadline of its thread): a long record is left unread, as one that the budget could not pay for is; any other is not counted
                // as looked at, and the call ends here, with what it has, in time to answer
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

/// What a search of conversations is asked: the folder and the folders it was before a move (none: every conversation of this machine, from the place `from` of the list on, `M25-P28e`), the words, how many hits to keep, and when to stop.
pub(super) struct Ask<'a> {
    pub(super) dir: Option<&'a str>,
    pub(super) former: &'a [String],
    pub(super) from: usize,
    pub(super) terms: &'a Terms,
    pub(super) limit: usize,
    pub(super) deadline: Instant,
    pub(super) wanted: Wanted<'a>,
}

/// When the narrowing by the index must stop, for a call that ends at `deadline`: halfway. A word that has thousands of places in each unit costs a walk of them in every unit (some 0.2 s a unit, measured
/// on the real archive), and the reads that follow need time too; the units not reached by then keep their conversations in, as when the deadline comes.
fn narrowing_time(now: Instant, deadline: Instant) -> Instant {
    now + deadline.saturating_duration_since(now) / 2
}

/// The conversations of the Bot's folder among `items` (the whole list, newest first), searched with what the index tells of them when this host keeps one (it has a state folder): the index is asked for the
/// words of the query, a search that finds it missing or old starts a build in the background, and one that could not reach every unit in time has them opened for the next. `now_ms` is the time for the rules of a build.
pub(super) fn search_in_folder(shared: &Arc<Shared>, items: &[ChatItem], ask: &Ask, tune: &HistTuning, now_ms: u64) -> Chats {
    let Ask { dir, former, from, terms, limit, deadline, wanted } = *ask;
    let whole = dir.is_none();
    let from = from.min(items.len());
    let kept = said_live::ask(terms, wanted.sorts, narrowing_time(Instant::now(), deadline));
    let read = |item: &ChatItem, way: Way| match way {
        Way::Kept => kept.as_ref().map_or(Err(Refusal::Empty), |kept| kept.read(item)),
        Way::Huge { pieces, .. } => bots_pieces::read(shared, item, pieces),
        _ => read_chat(shared, item, if way == Way::Deep { lico_search::hist_corpus::READ_BYTES } else { SEARCH_CAP }, SEARCH_FILE),
    };
    let Ok(state) = state_dir(shared) else {
        let kept = match dir {
            Some(dir) => below(items.to_vec(), dir, former),
            None => items[from..].to_vec(),
        };
        return search_sorts_in(&kept, terms, limit, deadline, &[], &read, whole, None, wanted, None);
    };
    let stamps: Vec<_> = items.iter().map(|item| bots_chats::stamp_of(shared, item)).collect();
    let mine = match dir {
        Some(dir) => indices_below(items, dir, former),
        None => (from..items.len()).collect(),
    };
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
    let mut out = search_sorts_in(&mine_items, terms, limit, deadline, &plan.ways, &read, whole, Some(pieces), wanted, kept.as_ref());
    // with a store the index of the records is made no more: it only helps while the store is filled for the first time
    let build_started = !said_live::is_here() && bots_chats::follow(shared, state, tune, now_ms, &plan, || bots_chats::candidates(items, &stamps)).0;
    let mut note = plan.note;
    if build_started {
        note.state = "building";
    }
    out.history = Some(note);
    out
}

/// The search of the conversations of a Bot's folder, on a thread of its own: the receiver gets its answer, or nothing when the thread could not be made.
fn chats_apart(shared: &Arc<Shared>, bot: &Bot, terms: &Terms, limit: usize, deadline: Instant) -> mpsc::Receiver<Chats> {
    let (sender, receiver) = mpsc::channel();
    let Some(reading) = transfer::take(&READING, READERS) else {
        let _ = sender.send(Chats { cut: Some("busy"), ..Chats::default() });
        return receiver;
    };
    let (shared, dir, terms) = (shared.clone(), bot.dir.clone(), terms.clone());
    let former = former_of(&shared, bot);
    let spawned = std::thread::Builder::new().name("bot-find-chats".into()).spawn(move || {
        let answer = match listed(&shared) {
            Ok(items) => search_in_folder(&shared, &items, &Ask { dir: Some(&dir), former: &former, from: 0, terms: &terms, limit, deadline, wanted: Wanted::ALL }, &HistTuning::host(), bots_chats::now_ms()),
            Err(_) => Chats { cut: Some("list"), ..Chats::default() },
        };
        drop(reading); // before the answer goes out: the next search may come at once (`find_words::within`)
        let _ = sender.send(answer);
    });
    if let Err(error) = spawned {
        eprintln!("lico-host: bot.find: no thread for the conversations ({:?})", error.kind());
    }
    receiver
}

/// The time as `2026-12-02 14:03`, in the host's own zone.
pub(super) fn when(secs: i64, offset: i64) -> String {
    let c = lico_util::time::civil(secs, offset);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute)
}

/// What a search of conversations found, as the lines of an answer: how many held every word and what was looked at, the state of the index, each hit (with its folder when the search of the whole machine gave one),
/// and what cut the search short.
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

/// What a search found, as one text for a program to read, and the things that cut it short. A search that found nothing says so in words.
fn render(bot: &Bot, terms: &Terms, files: Option<(&Files, Option<&Note>)>, commits: Option<&Option<Vec<Commit>>>, chats: Option<&Chats>, offset: i64) -> (String, Vec<String>) {
    let mut text = format!("find: {} in {} ({})\n", terms.words().join(" "), bot.address(), bot_find::clean(&bot.dir, 200));
    let (mut cut, mut found) = (Vec::new(), 0usize);
    if let Some((files, index)) = files {
        found += files.hits.len();
        text.push_str(&format!("files: {} of {} that hold every word ({} read, {} passed over)\n", files.hits.len(), files.matched, files.searched, files.skipped));
        if let Some(index) = index {
            text.push_str(&format!("index: {}\n", index.words()));
        }
        for hit in &files.hits {
            if hit.lines.is_empty() {
                text.push_str(&format!("  {} (in the path)\n", hit.path));
            }
            for line in &hit.lines {
                text.push_str(&format!("  {}:{}: {}\n", hit.path, line.n, line.text));
            }
        }
        cut.extend(files.cut.map(|why| format!("files: {why}")));
    }
    match commits {
        Some(Some(list)) => {
            found += list.len();
            text.push_str(&format!("commits: {}\n", list.len()));
            for commit in list {
                text.push_str(&format!("  {} {} {}\n", commit.hash, when(commit.time, offset), commit.subject));
            }
        }
        Some(None) => text.push_str("commits: not looked at (this folder is no git repository, or git could not be run)\n"),
        None => {}
    }
    if let Some(chats) = chats {
        found += chats.hits.len();
        chats_text(chats, offset, &mut text, &mut cut);
    }
    if found == 0 {
        text.push_str("no evidence: nothing in the places looked at holds every word of the query\n");
    }
    if !cut.is_empty() {
        text.push_str(&format!("limits: {}\n", cut.join("; ")));
    }
    if text.len() > TEXT_MAX {
        let end = (0..=TEXT_MAX).rev().find(|n| text.is_char_boundary(*n)).unwrap_or(0);
        text.truncate(end);
        text.push_str("\n(cut: the answer is longer than it may be)\n");
    }
    (text, cut)
}

/// How the index of the conversations stood, as the reply says it in numbers (null when the conversations were not searched, or the host keeps no index).
pub(super) fn history_json(note: Option<&HistNote>) -> Value {
    note.map_or(Value::Null, |n| json!({"state": n.state, "ready": n.ready, "covered": n.covered, "uncovered": n.uncovered, "unread": n.unread, "unusable": n.unusable, "late": n.late, "failed": n.failed}))
}

/// The files of the Bot's folder that hold every word, read through the index of the Bot (`bot_index`: it spares the reading of the files that cannot hold them, and is made in the background); a host with no
/// state folder to keep an index in reads them all, as the plain search does.
fn files_of(shared: &Shared, bot: &Bot, terms: &Terms, limit: usize, deadline: Instant) -> (Files, Option<Note>) {
    let root = Path::new(&bot.dir);
    match state_dir(shared) {
        Ok(state) => {
            let (files, note) = bot_index::files(Place { state, id: &bot.id, root }, terms, limit, deadline);
            (files, Some(note))
        }
        Err(_) => (bot_find::files(root, terms, limit, deadline), None),
    }
}

/// `bot.find`: the files, the commits and the conversations of the Bot's folder that hold every word of `query`, each with the place it is written in. The files and the commits are searched on this thread,
/// the conversations on a thread of their own, all with the one deadline of the call.
pub(super) fn find(shared: &Arc<Shared>, bot: &Bot, query: &str, kind: Option<&str>, limit: Option<usize>) -> Reply {
    let (terms, kinds) = (Terms::parse(query)?, Kinds::parse(kind).ok_or("bad_request")?);
    let limit = limit.unwrap_or(bot_find::DEFAULT_LIMIT).clamp(1, bot_find::MAX_LIMIT);
    let root = Path::new(&bot.dir);
    match lico_reach::is_dir(root, lico_reach::PATIENCE) {
        None => return Err(lico_reach::SILENT),
        Some(false) => return Err("folder_missing"),
        Some(true) => {}
    }
    let _searching = transfer::take(&FINDING, FINDERS).ok_or("busy")?;
    let deadline = Instant::now() + bot_find::TIME;
    let apart = kinds.chats.then(|| chats_apart(shared, bot, &terms, limit, deadline));
    let (files, commits) = std::thread::scope(|scope| {
        let commits = kinds.commits.then(|| scope.spawn(|| bot_find::commits(root, &terms, limit)));
        let files = kinds.files.then(|| files_of(shared, bot, &terms, limit, deadline));
        (files, commits.map(|c| c.join().unwrap_or(None)))
    });
    let wait = deadline.saturating_duration_since(Instant::now()) + Duration::from_millis(100);
    let chats = apart.map(|receiver| receiver.recv_timeout(wait).unwrap_or(Chats { cut: Some("time"), ..Chats::default() }));
    let (text, cut) = render(bot, &terms, files.as_ref().map(|(f, index)| (f, index.as_ref())), commits.as_ref(), chats.as_ref(), lico_util::time::utc_offset(now_secs() as i64));
    let count = |n: Option<usize>| n.map_or(Value::Null, |n| json!(n));
    let index = files.as_ref().and_then(|(_, index)| index.as_ref()).map_or(Value::Null, |n| {
        json!({"state": n.state, "covered": n.covered, "uncovered": n.uncovered, "unread": n.unread, "unusable": n.unusable, "failed": n.failed})
    });
    let history = history_json(chats.as_ref().and_then(|c| c.history.as_ref()));
    Ok(obj(json!({
        "bot": bot.id, "dir": bot.dir, "words": terms.words(), "cut": cut, "text": text, "index": index, "history": history,
        "files": count(files.as_ref().map(|(f, _)| f.hits.len())),
        "commits": count(commits.as_ref().map(|c| c.as_ref().map_or(0, Vec::len))),
        "chats": count(chats.as_ref().map(|c| c.hits.len())),
    })))
}

/// The record as it is, or its beginning of at most `limit` bytes (cut at a character) with a note that the rest is left out.
fn clip_record(data: &[u8], limit: usize) -> Vec<u8> {
    if data.len() <= limit {
        return data.to_vec();
    }
    let text = String::from_utf8_lossy(data);
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{} ... (the rest of this record is left out: it is longer than a page)", &text[..end]).into_bytes()
}

/// One page of a conversation as the text a program reads: the newest part within `bytes`, or the part older than record `before` (the `before` of the answer before). `found` is the program's own record.
fn page(bot: &Bot, handle: &str, item: &ChatItem, found: &Found, before: Option<i64>, bytes: usize, offset: i64) -> Reply {
    let (mut records, runs) = lico_records::to_records(found);
    if let Some(before) = before {
        records.retain(|record| record.0 < before);
    }
    let name = records::name_of(found);
    let head = Head {
        id: &found.id,
        label: &name,
        provider: found.program,
        folder: item.cwd.as_deref(),
        oldest: i64::try_from(found.left_out).unwrap_or(i64::MAX),
        code: "",
        offset,
        outside: true,
    };
    let times = Times { runs: &runs, approx: &[] };
    let mut built = continuation::build(&head, &records, &times, bytes);
    // A record longer than the room of a page would leave the page empty, and a conversation with such a record unreadable, for `before` could not go past it: then every record is cut to the room
    // of the page, and to half of it again, until the newest one fits (a record that was cut says so).
    let mut limit = bytes.saturating_sub(continuation::HEAD_RESERVE);
    for _ in 0..8 {
        if built.shown > 0 || records.is_empty() || limit < 64 {
            break;
        }
        let cut: Vec<(i64, Vec<u8>)> = records.iter().map(|(seq, data)| (*seq, clip_record(data, limit))).collect();
        built = continuation::build(&head, &cut, &times, bytes);
        limit /= 2;
    }
    if built.shown == 0 {
        return Err("no_conversation_yet");
    }
    let mut text = bot_find::redact(&built.text).into_owned();
    let older = built.first_seq.filter(|_| built.left_out > 0);
    if let Some(first) = older {
        text.push_str(&format!("(older records are left out: ask again with before {first})\n"));
    }
    Ok(obj(json!({"bot": bot.id, "chat": handle, "records": built.shown, "left_out": built.left_out, "before": older, "text": text})))
}

/// `bot.session`: the record of one conversation that was held in the Bot's folder or below it, as the Chats list names it, newest page first; `before` (the number the answer gave) asks for the page older than it.
pub(super) fn session(shared: &Arc<Shared>, bot: &Bot, chat: &str, before: Option<i64>, bytes: Option<usize>) -> Reply {
    let (provider, id, account) = parse_handle(chat).ok_or("bad_request")?;
    let bytes = bytes.unwrap_or(PAGE).clamp(PAGE_MIN, PAGE_MAX);
    let _reading = transfer::take(&READING, READERS).ok_or("busy")?;
    let items = listed(shared)?;
    let item = items.iter().find(|it| it.provider == provider && it.provider_session == id && held_by(it, account)).ok_or("record_not_found")?;
    let former = former_of(shared, bot);
    if !item.cwd.as_deref().is_some_and(|c| held_in(&bot.dir, &former, c)) {
        return Err("not_in_folder");
    }
    let found = read_chat(shared, item, READ_CAP, BIG_FILE).map_err(|refusal| {
        eprintln!("lico-host: bot.session: the conversation of {provider} was not read: {}", refusal.words());
        refusal.code()
    })?;
    page(bot, chat, item, &found, before, bytes, lico_util::time::utc_offset(now_secs() as i64))
}

#[cfg(test)]
#[path = "bots_read_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "bots_read_time_tests.rs"]
mod time_tests;
#[cfg(test)]
#[path = "bots_read_pieces_tests.rs"]
mod pieces_tests;
#[cfg(test)]
#[path = "bots_read_folder_tests.rs"]
mod folder_tests;
#[cfg(test)]
#[path = "bots_read_former_tests.rs"]
mod former_tests;
#[cfg(test)]
#[path = "bots_spec_tests.rs"]
mod spec_tests;
