//! What is said in the conversations of this machine goes into the store of `lico-said` while it is said (M33-P52), so that a search opens no record. The source is the record each program keeps of its own
//! conversation (Claude, Codex, agy), for a conversation of a session of Lico and for one held anywhere else alike, for one of the person and for one of a sub-agent: what the person typed, what another
//! session sent and what the program answered are all in it. The store says of each which of these it is, and nothing leaves it because a program deleted its record (`said_sources` says where they are).
//!
//! Four threads. `said-live` looks at the size and the time of the records that are in use twice a second and reads on from where it was. `said-list` asks for the list of all records now and then, so that a new
//! one is found and one that is gone is marked. `said-past`, of the lowest priority, reads what no store has yet, the newest first and those of sub-agents last. `said-units`, of the lowest priority too, makes
//! the units of the index. A record that cannot be read, or whose newest sayings are not in the store yet, is left to the search as it was before there was a store.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

use lico_core::wire::derive_auto_title;
use lico_procs::DOORS;
use lico_records::{After, Page, Refusal, Said};
use lico_said::{About, Found, Line, Reached, Sort, Sorts, Store, TAIL};
use lico_search::bot_find::{self, Terms};
use lico_search::hist_corpus;

use super::bots_chats::{handle_of, Plan, Way};
use super::said_sources::{Source, Stamp, Walk};
use crate::chats::ChatItem;
use crate::core::Shared;

/// How often the records in use are looked at.
const LOOK: Duration = Duration::from_millis(500);
/// How often the list of the records is asked for, and how soon again when a session of Lico has a conversation that is not in it yet: twice as long after each list that still has not got it.
const LIST: Duration = Duration::from_secs(15);
const LIST_SOON: Duration = Duration::from_secs(1);
/// The making of a list takes at most one part in so many of the time.
const LIST_SHARE: u32 = 20;
/// So many lists are made sooner for a conversation that is not in them.
const NEW_TRIES: u32 = 4;
/// How long a session that did something is waited for to have a record.
const NEW: u64 = 60;
/// The records written last that are looked at twice a second, besides those of the sessions of Lico.
const IN_USE: usize = 64;
/// What is read of a record at a time.
const PAGE: usize = 4 << 20;
/// While this much is in no unit, old records wait for the units.
const FULL: u64 = 8 << 20;
/// A record that could not be read is tried again after this, or when it changes.
const AGAIN: Duration = Duration::from_secs(60);
/// After each further try of a record that is as it was the wait is twice as long, so many times at the most (about four hours).
const MOST_AGAIN: u32 = 8;
/// A Codex record that has told its sayings only as events for so long has no messages of its own.
const SETTLED: Duration = Duration::from_secs(600);
/// A record that nobody wrote for so long is taken as it is: a last line without its end, and a saying agy did not finish (a program that ended in the middle of one leaves it so for ever). When it is written
/// again after all, it is read from its start.
const WAIT: Duration = Duration::from_secs(120);
/// A store of agy keeps its size while it is written, and the clock of a disk has ticks: a record that was written so lately when it was read is read once more.
const TICK: Duration = Duration::from_secs(2);
/// A record that was looked at so lately is as it was read: no search asks the disk.
const LATELY: Duration = Duration::from_secs(2);
/// How many stores of agy are kept open between two looks. (Each new reading of one goes through its whole log.)
const KEPT_OPEN: usize = 16;
/// The making of a list keeps the next one off for this long at the most, however slow the disk was.
const LIST_REST: Duration = Duration::from_secs(120);
/// How long a search waits for a store that is being opened: after that it goes on without one, as in a host that has none.
const OPEN_SOON: Duration = Duration::from_millis(500);
/// How many times a host puts a damaged store aside: a disk that damages each new one is not filled with them.
const MENDED: usize = 3;
/// The index of the records is taken away when the store has everything, and not sooner than this after the start: a list may be short of some at first.
const OLD_INDEX: Duration = Duration::from_secs(600);

/// `LICO_SAID=off`: a host with no store, which searches by the index of the records (`hist_corpus`). That is also what a host does that cannot open its store.
const OFF: &str = "LICO_SAID";

/// What is known of the record of a conversation since this host began.
#[derive(Default)]
struct Talk {
    /// How the record was when it was read to its end. None while anything of it is known to be missing in the store.
    read: Option<Stamp>,
    /// When it was last known to be as it was read.
    looked: Option<Instant>,
    /// It was read within a tick of its last change, and is read once more after this.
    again: Option<Instant>,
    /// It is being read now, or waits for `said-past`.
    held: bool,
    /// When its stamp was taken for the reading that goes on.
    taken: Option<Instant>,
    /// When it could not be read to its end, and how it was then.
    failed: Option<(Stamp, Instant)>,
    /// How many times more it could not be read although it was as it had been.
    tries: u32,
    /// It was the store that did not take it, which says nothing of the record.
    refused: bool,
    /// It could not be read, and that was told.
    told: bool,
}

/// How a reading of a record ended.
#[derive(Debug, PartialEq, Eq)]
enum End {
    /// At its end.
    Read,
    /// At the end of a page, with more after it.
    More,
    /// It says nothing yet that can be kept, or its last saying is still being written.
    Later,
}

/// Why nothing came of a reading.
#[derive(Debug)]
enum Trouble {
    /// The record cannot be read.
    Record(String),
    /// The store cannot be written or read (a full disk): it is the same for every conversation.
    Store(String),
}

impl From<lico_said::Error> for Trouble {
    fn from(why: lico_said::Error) -> Trouble {
        Trouble::Store(format!("{why:?}"))
    }
}

impl From<Refusal> for Trouble {
    fn from(why: Refusal) -> Trouble {
        Trouble::Record(why.words())
    }
}

struct Live {
    store: Store,
    talks: Mutex<HashMap<String, Talk>>,
    /// What each conversation is that the store has, as the store has it.
    abouts: Mutex<HashMap<String, About>>,
    /// Held from the reading of what is known of a conversation to the writing of what is new: the list and the beginning of a record each say a part of it, and neither may take back what the other said.
    naming: Mutex<()>,
    /// The last list of the records, the newest first.
    list: Mutex<Arc<Vec<Source>>>,
    /// Records in use that were found to be there no more: a reason for a new list, as a new one is.
    lost: Mutex<HashSet<String>>,
    /// What `said-past` has to read, the next one first.
    old: Mutex<VecDeque<Source>>,
    more: Condvar,
    untidy: Mutex<bool>,
    tidy: Condvar,
    /// The stores of agy that are read now, each with the place it is at.
    open: Mutex<HashMap<String, (PathBuf, u64, After)>>,
    /// Every conversation of a list was read once: the index of the records has nothing more to give.
    filled: AtomicBool,
    /// The store could not be written or read the last time.
    trouble: AtomicBool,
    /// How many records the last list had.
    total: AtomicUsize,
}

/// The store that is followed now. (One that was damaged is left to the threads that still have it: there are at most `MENDED` of them.)
static LIVE: RwLock<Option<&'static Live>> = RwLock::new(None);
/// The store is being opened, which can take a while on a slow disk.
static OPENING: AtomicBool = AtomicBool::new(false);

fn live() -> Option<&'static Live> {
    *LIVE.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What the store remembers of a conversation beside the place: how the record was when all of it was taken (nothing while there is more to do), how many sayings it has, what stands before the place, and five
/// things that are so or not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Note {
    read: Option<Stamp>,
    sayings: i64,
    /// A Codex record has messages of its own.
    own: bool,
    /// A saying of agy was taken although it was not finished.
    running: bool,
    /// Another session began the turn the place is in.
    between: bool,
    /// Something the person or another session said was taken: who began the conversation is known.
    person: bool,
    /// What the store had of a former record is still to be compared with this one (`Store::settle`). It outlives a host that is killed before that.
    unsettled: bool,
    /// `Page::mark`: by it a record that is another one than it was is known.
    mark: u64,
}

impl Note {
    fn parse(note: &str) -> Note {
        let mut parts = note.split(' ');
        let (sayings, kind) = (parts.next().and_then(|p| p.parse().ok()).unwrap_or(0), parts.next().unwrap_or_default());
        let mark = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let size = parts.next().and_then(|p| p.parse().ok());
        let is = |letter| kind.contains(letter);
        Note { read: size.zip(parts.next().and_then(|p| p.parse().ok())), sayings, own: is('o'), running: is('r'), between: is('b'), person: is('p'), unsettled: is('u'), mark }
    }

    fn text(&self) -> String {
        let read = self.read.map_or(String::new(), |(size, at)| format!(" {size} {at}"));
        let kinds = [(self.own, 'o'), (self.running, 'r'), (self.between, 'b'), (self.person, 'p'), (self.unsettled, 'u')];
        let kind: String = kinds.iter().filter(|(is, _)| *is).map(|(_, letter)| letter).collect();
        format!("{} -{kind} {}{read}", self.sayings, self.mark)
    }
}

/// Whether a saying is one between agents. What another session sent begins such a turn, and all that is answered until the person speaks again belongs to it. The answer another session gave to a question of this
/// one is between them too, but what follows is said to the person. `turn` is whether the turn so far is such a one.
pub(super) fn is_between(person: bool, text: &str, turn: &mut bool) -> bool {
    if !person {
        return *turn;
    }
    let text = text.trim_start();
    *turn = text.starts_with("[from session '") || text.starts_with("[lico call '");
    *turn || text.starts_with("[peer reply from '")
}

/// Opens the store in the state folder and starts the threads. A damaged store is put aside and a new one is filled: nearly all of it is a copy of the records. With none at all the search is as it was before there
/// was one.
pub(crate) fn start(shared: &Arc<Shared>) {
    let Some(state) = shared.cfg.registry_dir.parent().map(Path::to_path_buf) else { return };
    if std::env::var_os(OFF).is_some_and(|off| off == "off") {
        return;
    }
    let shared = shared.clone();
    OPENING.store(true, Ordering::Relaxed);
    let begun = begin("said-live", move || {
        let folder = lico_said::folder(&state);
        let mut mended = 0;
        while let Some(live) = open_at_last(&folder, &mut mended) {
            let live: &'static Live = Box::leak(Box::new(live));
            *LIVE.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(live);
            OPENING.store(false, Ordering::Relaxed);
            begin("said-units", move || live.make_units());
            live.take_back(&folder); // before anything is read: what a record still has is compared with it then
            let (list, state) = (shared.clone(), state.clone());
            begin("said-past", move || live.read_the_past());
            begin("said-list", move || live.list_on(&list, &state));
            live.look_on(&shared);
            // it was found damaged: the other threads end too, and a new one is made
            drop(locked(&live.old)); // (so that none of them is between its look at the store and its wait)
            live.more.notify_all();
            live.tidy_up();
            std::thread::sleep(AGAIN);
        }
        OPENING.store(false, Ordering::Relaxed);
    });
    if !begun {
        OPENING.store(false, Ordering::Relaxed);
    }
}

/// Opens the store, and tries it again while that does not go (a full disk, a file that another program holds). A search does not wait for the second try. None: it is of a newer Lico and is left alone, or this host
/// has put `MENDED` of them aside already, counted in `mended`.
fn open_at_last(folder: &Path, mended: &mut usize) -> Option<Live> {
    let mut told = false;
    loop {
        let mut again_and_again = false;
        let opened = Store::open(folder).or_else(|why| match why {
            lico_said::Error::Damaged if *mended == MENDED => {
                again_and_again = true;
                Err(why)
            }
            lico_said::Error::Damaged => {
                *mended += 1;
                if DOORS.is_shut() {
                    lico_procs::rest(); // it is the store of the next host now
                }
                eprintln!("lico-host: the store of what was said was damaged: it is kept beside the new one, which is filled from it and from the records");
                Store::put_aside(folder)?;
                Store::open(folder)
            }
            why => Err(why),
        });
        let why = match opened.and_then(Live::new) {
            Ok(live) => return Some(live),
            Err(why) => why,
        };
        OPENING.store(false, Ordering::Relaxed);
        if again_and_again {
            eprintln!("lico-host: the store of what was said is damaged again and again: the search reads the records until the host starts again");
            return None;
        }
        if !std::mem::replace(&mut told, true) {
            eprintln!("lico-host: no store of what was said: {why:?}");
        }
        if matches!(why, lico_said::Error::Newer) {
            return None;
        }
        std::thread::sleep(AGAIN);
        if DOORS.is_shut() {
            lico_procs::rest();
        }
    }
}

/// Releases cached SQLite pages on the live `lico-said` store without blocking active queries or writes.
pub(crate) fn shrink_memory() {
    if let Some(live) = live() {
        live.store.shrink_memory();
    }
}

/// Whether this host has a store, or is opening it. Without one the index of the records is made.
pub(super) fn is_here() -> bool {
    is_opening() || live().is_some_and(|live| !live.store.is_damaged())
}

/// Whether the store is being opened: what only the store has is not found yet.
pub(super) fn is_opening() -> bool {
    OPENING.load(Ordering::Relaxed)
}

/// How many records the store has to their end, how many there are, and whether it is still being filled, for the Dashboard. None for a host without a store.
pub(super) fn held() -> Option<(usize, usize, bool)> {
    if !is_here() {
        return None;
    }
    let Some(live) = live() else { return Some((0, 0, true)) };
    let held = locked(&live.talks).values().filter(|talk| talk.read.is_some()).count();
    Some((held, live.total.load(Ordering::Relaxed).max(held), live.is_filling()))
}

/// The conversations that only the store has beside those of `listed`: the sub-agents, those of agy nobody typed at its own prompt, and those whose record is gone, also when `listed` still names them (agy keeps
/// the name of a conversation it deleted), and with them the sub-agents that `listed` names for conversations. With each, what it is.
pub(super) fn others(listed: &[ChatItem], deadline: Instant) -> Vec<(ChatItem, About)> {
    opened(deadline).map_or(Vec::new(), |live| live.others(listed))
}

/// The names of the conversations that another agent began.
pub(super) fn begun_by_agents(deadline: Instant) -> HashSet<String> {
    opened(deadline).map_or(HashSet::new(), |live| locked(&live.abouts).iter().filter(|(_, about)| about.begun).map(|(handle, _)| handle.clone()).collect())
}

/// The store, unless there is none or it was found damaged. One that is being opened is waited for, but not for long: the records can be read meanwhile.
fn opened(deadline: Instant) -> Option<&'static Live> {
    let deadline = deadline.min(Instant::now() + OPEN_SOON);
    while is_opening() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    live().filter(|live| !live.store.is_damaged())
}

/// False: there is no such thread.
fn begin(name: &str, work: impl FnOnce() + Send + 'static) -> bool {
    let begun = std::thread::Builder::new().name(name.into()).spawn(work);
    if let Err(why) = &begun {
        eprintln!("lico-host: no thread {name}: {:?}", why.kind());
    }
    begun.is_ok()
}

/// Leave to write to the store. After the host has handed over to the next one there is none, and the thread rests.
fn pass() -> lico_procs::Pass {
    DOORS.enter().unwrap_or_else(|| lico_procs::rest())
}

impl Live {
    fn new(store: Store) -> lico_said::Result<Live> {
        let abouts = store.known()?;
        Ok(Live {
            store, abouts: Mutex::new(abouts), naming: Mutex::default(), talks: Mutex::default(), list: Mutex::default(), lost: Mutex::default(), old: Mutex::default(), more: Condvar::new(), untidy: Mutex::new(true), tidy: Condvar::new(),
            open: Mutex::default(), filled: AtomicBool::new(false), trouble: AtomicBool::new(false), total: AtomicUsize::new(0),
        })
    }

    fn is_filling(&self) -> bool {
        !self.filled.load(Ordering::Relaxed) || !locked(&self.old).is_empty()
    }

    fn ask(&self, terms: &Terms, sorts: Sorts, deadline: Instant) -> Option<Kept> {
        let known = |talk: &Talk| Some((talk.read?, talk.looked.is_some_and(|at| at.elapsed() < LATELY)));
        let mut known: HashMap<String, (Stamp, bool)> = locked(&self.talks).iter().filter_map(|(handle, talk)| Some((handle.clone(), known(talk)?))).collect();
        let filling = self.is_filling();
        let found = self.store.find(terms, sorts, deadline).ok()?;
        // one that was read, or read anew, while the words were looked for is not taken for known
        let talks = locked(&self.talks);
        known.retain(|handle, (read, _)| talks.get(handle).is_some_and(|talk| talk.read == Some(*read)));
        drop(talks);
        Some(Kept { found, known, filling })
    }

    fn others(&self, listed: &[ChatItem]) -> Vec<(ChatItem, About)> {
        let listed: HashSet<String> = listed.iter().map(handle_of).collect();
        let abouts = locked(&self.abouts);
        abouts.iter().filter(|(handle, about)| about.gone || about.sub || !listed.contains(*handle)).filter_map(|(handle, about)| Some((item_of(handle, about)?, about.clone()))).collect()
    }

    /// Until the store is found damaged.
    fn look_on(&self, shared: &Arc<Shared>) {
        while !self.store.is_damaged() {
            let list = locked(&self.list).clone();
            let threads = in_sessions(shared, &list).0;
            let used: Vec<&Source> = list.iter().enumerate().filter(|(k, source)| *k < IN_USE || threads.contains(&source.id)).map(|(_, source)| source).collect();
            for source in &used {
                if !self.look(source) && !source.about.gone {
                    locked(&self.lost).insert(source.handle.clone());
                }
            }
            self.hurry(&used);
            std::thread::sleep(LOOK);
        }
    }

    /// Those that wait for `said-past` and are in use now come before all others there: a search has no other way to what a sub-agent says.
    fn hurry(&self, used: &[&Source]) {
        let mut old = locked(&self.old);
        if old.is_empty() {
            return;
        }
        let used: HashSet<&str> = used.iter().map(|source| source.handle.as_str()).collect();
        let is_used = |source: &Source| used.contains(source.handle.as_str());
        if old.iter().skip_while(|source| is_used(source)).any(is_used) {
            old.make_contiguous().sort_by_key(|source| !is_used(source)); // (it keeps the order within each)
        }
    }

    /// Takes back what a damaged store still has: the conversations whose records are gone are nowhere else.
    fn take_back(&self, folder: &Path) {
        for from in lico_said::to_recover(folder) {
            let paced = || {
                let _ = self.brake(); // (a search reads line by line what is in no unit)
                pass()
            };
            match self.store.recover(&from, paced) {
                Ok(0) => {}
                Ok(count) => eprintln!("lico-host: what was said in {count} conversations was taken from the damaged store"),
                Err(why) => eprintln!("lico-host: the damaged store could not be read to its end: {why:?}"),
            }
            self.tidy_up();
        }
        if let Ok(known) = self.store.known() {
            *locked(&self.abouts) = known;
        }
    }

    fn list_on(&self, shared: &Arc<Shared>, state: &Path) {
        let (mut walk, mut asked, mut pause, mut tries) = (Walk::default(), None::<Instant>, Duration::ZERO, HashMap::new());
        let (began, mut has_list, mut dropped) = (Instant::now(), false, false);
        while !self.store.is_damaged() {
            let since = asked.map_or(Duration::MAX, |at| at.elapsed());
            let mut new = in_sessions(shared, &locked(&self.list).clone()).1;
            new.extend(locked(&self.lost).iter().cloned());
            if since >= soonest(&new, &mut tries).max(rest_of_the_list(pause, &new, &tries)) {
                let start = Instant::now();
                locked(&self.lost).clear();
                if let Ok(list) = walk.every(shared).map(Arc::new) {
                    self.take_the_list(&list, start);
                    has_list = true;
                }
                (asked, pause) = (Some(Instant::now()), start.elapsed());
                new.into_iter().for_each(|thread| *tries.entry(thread).or_insert(0) += 1);
            }
            let old = !dropped && began.elapsed() >= OLD_INDEX;
            if has_list && (old || !self.filled.load(Ordering::Relaxed)) {
                let list = locked(&self.list).clone();
                if self.has_read(&list) {
                    self.filled.store(true, Ordering::Relaxed);
                    if old && !list.is_empty() {
                        hist_corpus::forget(state);
                        dropped = true;
                    }
                }
            }
            std::thread::sleep(LOOK);
        }
    }

    /// A new list, which was begun at `at`.
    fn take_the_list(&self, list: &Arc<Vec<Source>>, at: Instant) {
        self.tell_of(list);
        self.total.store(list.len(), Ordering::Relaxed);
        *locked(&self.list) = list.clone();
        self.send_to_the_past(list, at);
    }

    /// Whether each of `list` was read, or cannot be.
    fn has_read(&self, list: &[Source]) -> bool {
        let talks = locked(&self.talks);
        let done = |talk: &Talk| !talk.held && (talk.read.is_some() || (talk.failed.is_some() && !talk.refused));
        !self.store.is_damaged() && !self.trouble.load(Ordering::Relaxed) && locked(&self.old).is_empty() && list.iter().all(|source| talks.get(&source.handle).is_some_and(done))
    }

    /// Says in the store what a conversation is, when that is news: `of` says it from what is known of it.
    fn tell(&self, handle: &str, of: impl Fn(Option<&About>) -> About) -> Result<(), Trouble> {
        let new = || {
            let abouts = locked(&self.abouts);
            let known = abouts.get(handle);
            Some(of(known)).filter(|about| known != Some(about))
        };
        if new().is_none() {
            return Ok(());
        }
        let _pass = pass();
        let _one = locked(&self.naming);
        let Some(about) = new() else { return Ok(()) }; // (another thread may have said more of it while this one waited)
        if self.store.tell(handle, &about)? {
            locked(&self.abouts).insert(handle.to_string(), about);
        }
        Ok(())
    }

    /// Says of each conversation the store has what the list says of it now. One that no list has any more is gone, and what was said in it stays; it may come back (a folder that was not mounted).
    fn tell_of(&self, list: &[Source]) {
        let mut missing: HashSet<String> = locked(&self.abouts).iter().filter(|(_, about)| !about.gone).map(|(handle, _)| handle.clone()).collect();
        for source in list {
            missing.remove(&source.handle);
            let has = locked(&self.abouts).contains_key(&source.handle);
            if has && self.tell(&source.handle, |known| about_of(source, known)).is_err() {
                return; // the store takes nothing now: the next list says it again
            }
        }
        for handle in missing {
            if self.tell(&handle, |known| About { gone: true, ..known.cloned().unwrap_or_default() }).is_err() {
                return;
            }
        }
    }

    /// Takes a conversation whose record is not as it was when it was read, for the thread that asks. `stamp` is how the record is, and was taken at `at`. False: there is nothing to read, or another thread has it.
    fn take(&self, source: &Source, stamp: Stamp, at: Instant) -> bool {
        let handle = &source.handle;
        let mut talks = locked(&self.talks);
        if !talks.contains_key(handle) {
            drop(talks); // (the store is not asked with the lock held: a search waits for it)
            let Ok(reached) = self.store.reached(handle) else { return false };
            let read = reached.and_then(|r| Note::parse(&r.note).read);
            talks = locked(&self.talks);
            talks.entry(handle.clone()).or_insert(Talk { read, ..Talk::default() });
        }
        let Some(talk) = talks.get_mut(handle) else { return false };
        let failed = talk.failed.is_some_and(|(then, at)| then == stamp && at.elapsed() < AGAIN * 2u32.pow(talk.tries.min(MOST_AGAIN)));
        if talk.held || failed {
            return false;
        }
        if talk.read == Some(stamp) && talk.again.is_none_or(|again| again > at) {
            talk.looked = talk.looked.max(Some(at));
            return false;
        }
        (talk.held, talk.taken) = (true, Some(at));
        true
    }

    /// Takes a conversation for `said-past`: until it is read to its end it is not known, and a search reads its record.
    fn wait_for_the_past(&self, source: &Source, stamp: Stamp, at: Instant) -> bool {
        let taken = self.take(source, stamp, at);
        if let Some(talk) = locked(&self.talks).get_mut(&source.handle).filter(|_| taken) {
            talk.read = None;
        }
        taken
    }

    /// Reads what is new in a record. False: it is there no more.
    fn look(&self, source: &Source) -> bool {
        let at = Instant::now();
        let Some(stamp) = source.now() else { return false };
        if !self.take(source, stamp, at) {
            return true;
        }
        let done = self.read_on(source, stamp, true);
        self.give_back(source, stamp, &done);
        if matches!(done, Ok(End::More)) && self.wait_for_the_past(source, stamp, at) {
            locked(&self.old).push_front(source.clone()); // more than a page: not here, where the others wait
            self.more.notify_one();
        }
        if self.store.tail() >= TAIL {
            self.tidy_up();
        }
        true
    }

    fn give_back(&self, source: &Source, stamp: Stamp, done: &Result<End, Trouble>) {
        let now = Instant::now();
        let was_in_trouble = match done {
            Err(Trouble::Store(_)) => self.trouble.swap(true, Ordering::Relaxed),
            Ok(End::Read | End::More) => self.trouble.swap(false, Ordering::Relaxed),
            _ => false,
        };
        let mut talks = locked(&self.talks);
        let Some(talk) = talks.get_mut(&source.handle) else { return };
        (talk.held, talk.read, talk.looked, talk.again, talk.refused) = (false, None, None, None, matches!(done, Err(Trouble::Store(_))));
        // (a compressed record that is damaged is decoded from its start at each try, and does not get better by itself)
        let as_before = matches!(done, Err(Trouble::Record(_))) && talk.failed.is_some_and(|(then, _)| then == stamp);
        talk.tries = if as_before { talk.tries + 1 } else { 0 };
        talk.failed = (!matches!(done, Ok(End::Read | End::More))).then_some((stamp, now));
        match done {
            Ok(End::Read) => {
                (talk.read, talk.looked, talk.told) = (Some(stamp), talk.taken, false);
                talk.again = is_young(&source.program, stamp).then(|| now + TICK);
            }
            Ok(_) => {}
            Err(Trouble::Record(why)) => {
                if !std::mem::replace(&mut talk.told, true) {
                    eprintln!("lico-host: a conversation of {} is not in the store of what was said: {why}", source.program); // once for each, and nothing of it is named
                }
            }
            Err(Trouble::Store(why)) if !was_in_trouble => eprintln!("lico-host: the store of what was said takes nothing now: {why}"),
            Err(Trouble::Store(_)) => {}
        }
    }

    /// Those of the list that are not in use and have something new wait for `said-past`: those of the person and of agents among each other first, then the sub-agents. `at` is when the list was begun.
    fn send_to_the_past(&self, list: &[Source], at: Instant) {
        let waiting: Vec<Source> = list.iter().skip(IN_USE).filter(|source| self.wait_for_the_past(source, source.stamp, at)).cloned().collect();
        if !waiting.is_empty() {
            let mut old = locked(&self.old);
            old.extend(waiting);
            old.make_contiguous().sort_by_key(|source| source.about.sub); // (it keeps the order within each)
            self.more.notify_one();
        }
    }

    fn read_the_past(&self) {
        lico_search::lower_priority();
        loop {
            let source = {
                let mut old = locked(&self.old);
                let mut trimmed = false;
                loop {
                    if self.store.is_damaged() {
                        return;
                    }
                    match old.pop_front() {
                        Some(source) => break source,
                        None if !trimmed => {
                            drop(old);
                            self.store.shrink_memory();
                            lico_util::heap::trim_heap();
                            trimmed = true;
                            old = locked(&self.old);
                        }
                        None => old = self.more.wait(old).unwrap_or_else(|poisoned| poisoned.into_inner()),
                    }
                }
            };
            let taken = self.read_one_of_the_past(&source) && self.brake().is_ok();
            if !taken {
                std::thread::sleep(AGAIN); // it would be the same for the next one: this one is tried again, and the others wait
                if source.now().is_some_and(|stamp| self.wait_for_the_past(&source, stamp, Instant::now())) {
                    locked(&self.old).push_front(source);
                }
            }
        }
    }

    /// False: the store takes nothing now.
    fn read_one_of_the_past(&self, source: &Source) -> bool {
        let at = Instant::now();
        let (stamp, done) = match source.now() {
            Some(stamp) => {
                if let Some(talk) = locked(&self.talks).get_mut(&source.handle) {
                    talk.taken = Some(at);
                }
                (stamp, self.read_on(source, stamp, false))
            }
            None => ((0, 0), Ok(End::More)), // gone: the next list has its copy, or does not have it
        };
        self.give_back(source, stamp, &done);
        !matches!(done, Err(Trouble::Store(_)))
    }

    /// Waits while too much is in no unit.
    fn brake(&self) -> Result<(), Trouble> {
        if self.store.tail() >= TAIL {
            self.tidy_up();
        }
        while self.store.tail() > FULL {
            std::thread::sleep(Duration::from_millis(50));
            if DOORS.is_shut() {
                lico_procs::rest();
            }
            if self.store.is_damaged() {
                return Err(Trouble::Store("it is damaged".into()));
            }
            self.tidy_up();
        }
        Ok(())
    }

    fn tidy_up(&self) {
        *locked(&self.untidy) = true;
        self.tidy.notify_one();
    }

    fn make_units(&self) {
        lico_search::lower_priority();
        let mut told = false;
        while !self.store.is_damaged() {
            {
                let mut untidy = locked(&self.untidy);
                while !*untidy {
                    untidy = self.tidy.wait(untidy).unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                *untidy = false;
            }
            loop {
                if DOORS.is_shut() {
                    lico_procs::rest(); // (no pass is held while a unit is made, which takes seconds: a unit that is not named yet is swept by the next host)
                }
                match self.store.tend() {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(why) => {
                        if !std::mem::replace(&mut told, true) {
                            eprintln!("lico-host: the index of what was said was not made: {why:?}");
                        }
                        std::thread::sleep(AGAIN);
                        break;
                    }
                }
            }
            self.store.shrink_memory();
            lico_util::heap::trim_heap();
        }
    }
}

/// What a conversation is: what the list says of it, and for one the list has no name of what is known already.
fn about_of(source: &Source, known: Option<&About>) -> About {
    let mut about = source.about.clone();
    about.title = bot_find::redact(&about.title).into_owned();
    if let Some(known) = known {
        about.begun = known.begun; // (no list says it)
        if about.title.is_empty() {
            about.title = known.title.clone();
        }
        if source.unnamed {
            (about.title, about.folder, about.sub) = (known.title.clone(), known.folder.clone(), known.sub || about.sub);
            if about.parent.is_empty() {
                about.parent = known.parent.clone();
            }
        }
        if about.gone {
            about.at = known.at; // (a copy has the time it was made at)
        }
    }
    about
}

/// How long ago a record was changed.
fn age((_, changed): Stamp) -> Option<Duration> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(now.saturating_sub(Duration::from_nanos(u64::try_from(changed).ok()?)))
}

/// Whether the record may have been written again since it was read, and still look the same.
fn is_young(program: &str, stamp: Stamp) -> bool {
    program == "agy" && age(stamp).is_none_or(|age| age < TICK)
}

/// How long after the last list the next one is asked for. `new` are the conversations no list has yet, and `tries` how many lists were asked for each: one that never comes into a list (of a program on another
/// computer) is not looked for at every second.
fn soonest(new: &HashSet<String>, tries: &mut HashMap<String, u32>) -> Duration {
    tries.retain(|thread, _| new.contains(thread));
    new.iter().map(|thread| LIST_SOON * 2u32.pow(tries.get(thread).copied().unwrap_or(0).min(10))).min().unwrap_or(LIST).min(LIST)
}

/// How long no list is made after one that took `pause`. A conversation that is new waits for no more than that time (nothing else has what a new sub-agent says), but only for a few lists: one that they still have not
/// got may never come (its program runs on another computer).
fn rest_of_the_list(pause: Duration, new: &HashSet<String>, tries: &HashMap<String, u32>) -> Duration {
    let soon = new.iter().any(|thread| tries.get(thread).is_none_or(|tries| *tries < NEW_TRIES));
    (if soon { pause } else { pause * LIST_SHARE }).min(LIST_REST)
}

/// The conversations that sessions of Lico hold, and those of them that are not in the list yet although their session did something lately.
fn in_sessions(shared: &Shared, list: &[Source]) -> (HashSet<String>, HashSet<String>) {
    let now = crate::session::now_secs();
    let sessions = shared.sessions.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let (mut threads, mut lately) = (HashSet::new(), HashSet::new());
    for session in sessions {
        let Ok(s) = session.try_lock() else { continue }; // (it is asked again at the next look)
        if s.purged || !lico_records::PROGRAMS.contains(&s.provider) {
            continue;
        }
        if let Some(thread) = s.codex_thread.clone() {
            if now.saturating_sub(s.last_active_at) < NEW {
                lately.insert(thread.clone());
            }
            threads.insert(thread);
        }
    }
    for source in list {
        lately.remove(&source.id);
    }
    (threads, lately)
}

#[path = "said_live_kept.rs"]
mod kept;
#[path = "said_live_read.rs"]
mod reading;

use kept::item_of;
pub(in crate::ipc) use kept::{ask, report, Kept};

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/said_live_tests.rs"]
mod tests;
