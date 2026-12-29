//! What can still be read of the file of a damaged store. sqlite gives up a table when one page above its rows is spoiled, so the file is read here by itself, page by page, in the documented format of
//! SQLite 3: every leaf page stands alone, and a page or a row that makes no sense is passed over. Of the write-ahead log the newest good frame of each page is taken in the place of the page of the
//! file, when its transaction was ended. When a frame is spoiled, nobody knows of which page it was, so what the pages were before it is read too, in the log and in the file, and so are the frames nobody can call
//! good: each only for the lines that no better place has. Where more than one version of something may be meant, a line is taken only with the name and with the pages its proof fits (`proof.rs`), so that
//! nothing of one conversation gets into another. What was forgotten does not come back: its rows were overwritten (`secure_delete`), and only the rows a page names are read. Nothing is written.

use crate::{db, proof, About, Line, Result};
use lico_os::unix::fs::FileExt;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::ErrorKind;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

/// The size of a page of every store Lico made. What the files say of it is not asked: it may be what is spoiled.
const PAGE: usize = 4096;
/// The kinds of the pages that are read: the leaves of a table, and both kinds of an index.
const ROWS: u8 = 0x0D;
const KEYS: u8 = 0x0A;
const KEYS_ABOVE: u8 = 0x02;

/// Which version of a page is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    /// The newest good one: that of the log, or that of the file when the log has none.
    Newest,
    /// The one of the file, although the log has one too.
    File,
    /// This frame of the log.
    Frame(u32),
    /// This one, with the number at this place in it (counted in numbers of four bytes) that its sum asks for (`Bad::mends`).
    Mended(u32, u16),
}

/// The number of a page, and which one of it.
type Version = (u32, Source);

/// The frames that one transaction may have written, None: those before the log. That is all up to one that ends it; a spoiled one may be the end of one too, so it may be a part of these: which `turn`, and the first and
/// the last frame.
type Written = Option<(u32, u32, u32)>;

/// The rest of a text is looked for in so many times the pages it has, and so many more.
const TRIES: (usize, usize) = (64, 256);

/// The head of a frame, and whether its sum says that all of it is as it was written.
struct Frame {
    page: u32,
    /// It ends a transaction, or its sum says that it did, when only the commit size is spoiled in it.
    may_end: bool,
    ends: bool,
    salts: (u32, u32),
    good: bool,
    /// It has neither salts nor a sum: behind a page that it wrote a second time sqlite writes them so until the transaction ends, so this one was never committed.
    put_off: bool,
    /// By how much its sum is another one than what is counted.
    off: (u32, u32),
}

/// A frame that nobody can show to be good: it may be of any page.
struct Bad {
    turn: u32,
    frame: u32,
    /// The page it says it is of. 0: what it says makes no sense.
    says: u32,
    /// Not only its sum is another one, so what it says may be wrong.
    is_spoiled: bool,
    /// The numbers of four bytes in it that may be the only spoiled one, and what has to be added to it then. When a high bit is spoiled these may be many, so what is read with one has to fit its proof.
    mends: Vec<(u16, u32)>,
    /// It may be the last one of a transaction.
    ends: bool,
}

/// What the log has.
#[derive(Default)]
struct Log {
    /// The newest good frame of each page, of those whose transaction was ended.
    newer: HashMap<u32, u32>,
    /// All good frames of each page, each after the number of its transaction: how many good frames before it end one.
    good: HashMap<u32, Vec<(u32, u32)>>,
    bad: Vec<Bad>,
    /// How many frames there are up to the last spoiled one. 0: none is.
    spoiled: u32,
    /// The order of the bytes in the numbers that the sums are over.
    big_first: bool,
}

pub struct Torn {
    file: File,
    log: Option<File>,
    pages: u32,
    has: Log,
    /// Everything in the log is in the file too. It is only looked at when a frame is spoiled.
    filled: bool,
    /// The page that was read last: the lines of a conversation lie side by side.
    last: RefCell<Option<(Version, Rc<Vec<u8>>)>>,
    /// A part of the disk could not be read.
    unread: Cell<bool>,
}

/// Where a line is, in the order in which the lines of a conversation were said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub talk: i64,
    pub saying: i64,
    pub id: i64,
    /// Its proof, and what the upper half of it says of the handle of its conversation if the numbers are right.
    proof: i64,
    page: u32,
    from: Source,
    cell: u16,
    whose: u32,
}

/// A row of `talk`. Of one whose page is lost the index may still have the name, and then nothing else is known.
pub struct Talk {
    pub id: i64,
    pub handle: String,
    pub aside: i64,
    pub about: Option<About>,
}

/// A row as it lies: the kind of each of its values and where it begins, and the bytes that are in the page itself.
struct Record<'a> {
    id: i64,
    values: Vec<(u64, usize)>,
    here: &'a [u8],
    /// Where these begin in the page; behind them stands the number of the first page of the rest.
    begins: usize,
    size: usize,
    /// The first page of the rest.
    rest: Option<u32>,
}

/// A number of one to nine bytes, and how many they were.
fn varint(bytes: &[u8]) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for n in 0..8 {
        let byte = *bytes.get(n)?;
        value = value << 7 | u64::from(byte & 0x7F);
        if byte < 0x80 {
            return Some((value, n + 1));
        }
    }
    Some((value << 8 | u64::from(*bytes.get(8)?), 9))
}

/// How many bytes a value of this kind has.
fn length(kind: u64) -> Option<usize> {
    match kind {
        0 | 8 | 9 => Some(0),
        1..=4 => Some(kind as usize),
        5 => Some(6),
        6 | 7 => Some(8),
        12.. => usize::try_from((kind - 12) / 2).ok(),
        _ => None,
    }
}

fn is_number(kind: u64) -> bool {
    matches!(kind, 1..=6 | 8 | 9)
}

fn is_text(kind: u64) -> bool {
    kind >= 13 && kind % 2 == 1
}

fn big(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// A number as the sum of the log takes it.
fn word(bytes: [u8; 4], big_first: bool) -> u32 {
    if big_first { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) }
}

/// The running checksum of the log over `bytes`, going on from `sum`. The kind of the log says in which order the bytes of a number are.
fn summed(mut sum: (u32, u32), bytes: &[u8], big_first: bool) -> (u32, u32) {
    for pair in bytes.chunks_exact(8) {
        sum.0 = sum.0.wrapping_add(word([pair[0], pair[1], pair[2], pair[3]], big_first)).wrapping_add(sum.1);
        sum.1 = sum.1.wrapping_add(word([pair[4], pair[5], pair[6], pair[7]], big_first)).wrapping_add(sum.0);
    }
    sum
}

/// What is `off` in the sum of a frame, followed back over so many pairs of numbers from its end. A change of one number goes on through both halves of the sum in one way only: where the halves are the same, the first
/// number of the pair before makes all of it when it alone is another one by so much, and where the first half is nothing, the second number does.
fn followed_back(off: (u32, u32), pairs: usize) -> (u32, u32) {
    (0..pairs).fold(off, |off, _| (off.0.wrapping_mul(2).wrapping_sub(off.1), off.1.wrapping_sub(off.0)))
}

/// The numbers of a page that may be the only spoiled one when its sum is `off`, the last one first (`Bad::mends`).
fn mends(mut off: (u32, u32)) -> Vec<(u16, u32)> {
    let mut all = Vec::new();
    for pair in (0..PAGE as u16 / 8).rev() {
        if off.0 == off.1 && off.0 != 0 {
            all.push((2 * pair, off.0));
        } else if off.0 == 0 && off.1 != 0 {
            all.push((2 * pair + 1, off.1));
        }
        off = followed_back(off, 1);
    }
    all
}

/// Reads at one place. What lies behind the end is just not there; any other failure is remembered, for it may pass.
fn read(file: &File, bytes: &mut [u8], at: u64, unread: &Cell<bool>) -> bool {
    let answer = file.read_exact_at(bytes, at);
    unread.set(unread.get() || answer.as_ref().is_err_and(|why| why.kind() != ErrorKind::UnexpectedEof));
    answer.is_ok()
}

fn two(bytes: &[u8], at: usize) -> (u32, u32) {
    (big(bytes, at).unwrap_or(0), big(bytes, at + 4).unwrap_or(0))
}

/// Where the page of a frame begins in the log.
fn page_in_log(frame: u32) -> u64 {
    32 + 24 + u64::from(frame) * (24 + PAGE as u64)
}

/// What the log says, frame by frame. The frames an earlier use of the log left behind the last one of this use do not count (their salts are others, and they do not follow it).
///
/// The sum of a frame goes on from that of the one before, so a frame is good when it follows the sum the one before says it has, whatever its salts are: then the one before may be spoiled itself. It is
/// good too, and the one before with it, when it follows the sum that is counted over that one: then only the sum that was written there is spoiled. A frame that does neither is spoiled, or the ones
/// before it are, and nobody can say of which page a spoiled one was: so every page is unsure that has no newer good frame. When the head of the log is spoiled, the salts are those of the frames.
///
/// A transaction that failed while it was written (a full disk) leaves its frames there, and the next ones may be written over the first of them only. So when the last frame does not end its
/// transaction, all behind the last one that may have ended one was never committed, and is not read: neither good ones, nor one with a whole head (the first that is left of an older transaction does not
/// follow, and a page that was written twice has the sum of the first time), nor one whose sum was put off. But when nobody can say of the last frame whether it ended its transaction, it may have been the end.
fn frames(log: &File, in_file: u32, unread: &Cell<bool>) -> Result<Log> {
    let (length, mut head, mut found) = (log.metadata()?.len(), [0u8; 32], Log::default());
    if !read(log, &mut head, 0, unread) {
        head.fill(0);
    }
    let order = match big(&head, 0) { Some(0x377F_0682) => Some(false), Some(0x377F_0683) => Some(true), _ => None };
    let order = order.filter(|big_first| summed((0, 0), &head[..24], *big_first) == two(&head, 24));
    let big_first = order.unwrap_or(cfg!(target_endian = "big")); // the log was written on this machine
    found.big_first = big_first;
    let (mut all, mut bytes) = (Vec::<Frame>::new(), vec![0u8; 24 + PAGE]);
    let (mut said, mut counted) = (two(&head, 24), two(&head, 24));
    for at in (0..u32::MAX - 1).map(|frame| page_in_log(frame) - 24).take_while(|at| at + 24 + PAGE as u64 <= length) {
        if !read(log, &mut bytes, at, unread) {
            bytes.fill(0);
        }
        let from = |sum| summed(summed(sum, &bytes[..8], big_first), &bytes[24..], big_first);
        let (page, sum, by_said) = (big(&bytes, 0).unwrap_or(0), two(&bytes, 16), from(said));
        let follows = page != 0 && by_said == sum; // (nothing but zeros follows nothing but zeros)
        let follows_counted = page != 0 && !follows && from(counted) == sum;
        if let Some(before) = all.last_mut().filter(|_| follows_counted) {
            before.good = true;
        }
        // when only the commit size is another one, the sum says so
        let off = (sum.0.wrapping_sub(by_said.0), sum.1.wrapping_sub(by_said.1));
        let of_size = followed_back(off, PAGE / 8);
        let ends = big(&bytes, 4) != Some(0);
        all.push(Frame { page, ends, may_end: ends || (of_size.0 == 0 && of_size.1 != 0), salts: two(&bytes, 8), good: follows || follows_counted, put_off: page != 0 && bytes[4..24] == [0; 20], off });
        (said, counted) = (sum, by_said);
    }
    let is_earlier = |its: (u32, u32), than: (u32, u32)| (1..=0xFFFF).contains(&than.0.wrapping_sub(its.0)); // the first number is one more for each use
    let salts = match all[..] {
        _ if order.is_some() => two(&head, 16),
        // when the first frame is neither of the use of the second one nor of a later one, it is spoiled as the head is
        [ref first, ref second, ..] if first.salts != second.salts && !is_earlier(second.salts, first.salts) => second.salts,
        [ref first, ..] => first.salts,
        [] => return Ok(found),
    };
    let mut used = 0;
    for (n, frame) in all.iter().enumerate() {
        if frame.salts == salts || (frame.good && used == n) {
            used = n + 1;
        }
    }
    used += usize::from(all.get(used).is_some_and(|next| !next.put_off && !is_earlier(next.salts, salts))); // the last frame, with a head that is spoiled
    let is_left = |frame: &Frame| frame.good || frame.put_off || (frame.page != 0 && frame.salts == salts);
    while used > 0 && !all[used - 1].may_end && is_left(&all[used - 1]) {
        used -= 1;
    }
    let (mut open, mut turn) = (Vec::new(), 0);
    for (n, frame) in all[..used].iter().enumerate() {
        if frame.good {
            open.push((frame.page, n as u32));
            found.good.entry(frame.page).or_default().push((turn, n as u32));
            if frame.ends {
                turn += 1;
                found.newer.extend(open.drain(..));
            }
            continue;
        }
        let says = if frame.salts != salts || u64::from(frame.page) > u64::from(in_file) + all.len() as u64 { 0 } else { frame.page };
        // Behind a good one it is this one that is spoiled, and more of it than its sum, for then the next one had shown that it is good (the last one has no next).
        let is_spoiled = says == 0 || (n + 1 < used && if n == 0 { order.is_some() } else { all[n - 1].good });
        found.bad.push(Bad { turn, frame: n as u32, says, is_spoiled, ends: frame.ends || says == 0, mends: mends(frame.off) });
        found.spoiled = n as u32 + 1;
    }
    found.bad.iter_mut().filter(|bad| bad.turn == turn).for_each(|bad| bad.ends = true); // (behind the last good end each may be the first that is left of another transaction)
    if order.is_none() {
        found.spoiled = u32::MAX; // this may be an earlier use
    }
    Ok(found)
}

impl Torn {
    /// None: there is no file. A log that is there and cannot be opened is a failure: the newest lines may be in it.
    pub fn open(dir: &Path) -> Result<Option<Torn>> {
        let there = |name: &str| match File::open(dir.join(name)) {
            Err(why) if why.kind() == ErrorKind::NotFound => Ok(None),
            file => file.map(Some),
        };
        let Some(file) = there(db::FILE)? else { return Ok(None) };
        let unread = Cell::new(false);
        let in_file = u32::try_from(file.metadata()?.len() / PAGE as u64).unwrap_or(u32::MAX - 1);
        let log = there(&format!("{}-wal", db::FILE))?;
        let has = log.as_ref().map(|log| frames(log, in_file, &unread)).transpose()?.unwrap_or_default();
        let pages = has.good.keys().copied().chain(has.bad.iter().map(|bad| bad.says)).fold(in_file, u32::max).saturating_add(has.bad.len() as u32); // (a spoiled frame may be a new one)
        let mut torn = Torn { file, log, pages, has, filled: false, last: RefCell::default(), unread };
        torn.filled = torn.has.spoiled > 0 && torn.is_filled();
        Ok(Some(torn))
    }

    /// Whether the log was written into the file to its end: the last good frame is there, and most of the newest ones are (a page may have been written once more as it was, and one of the file may be spoiled).
    fn is_filled(&self) -> bool {
        let mut newest: Vec<(u32, u32)> = self.has.good.iter().filter_map(|(page, all)| Some((all.last()?.1, *page))).collect();
        newest.sort_unstable();
        let same: Vec<bool> = newest.iter().map(|(frame, page)| self.page(*page, Source::File).is_some_and(|there| self.page(*page, Source::Frame(*frame)) == Some(there))).collect();
        same.last() == Some(&true) && same.iter().filter(|same| **same).count() * 2 > same.len()
    }

    /// The newest version of this page can only be the one that is known: no frame is spoiled after it, which may have been a newer one.
    fn is_sure(&self, number: u32) -> bool {
        self.has.spoiled == 0 || self.has.newer.get(&number).is_some_and(|frame| *frame >= self.has.spoiled)
    }

    /// A part of the disk could not be read, and what is on it is not known.
    pub fn is_unread(&self) -> bool {
        self.unread.get()
    }

    /// The spoiled frame at this place of the log.
    fn bad_at(&self, frame: u32) -> Option<&Bad> {
        self.has.bad.binary_search_by_key(&frame, |bad| bad.frame).ok().map(|at| &self.has.bad[at])
    }

    /// This frame with each of the numbers that may be the only spoiled one in it, of those that have a part in `bytes`. None when it is good.
    fn mended(&self, frame: u32, bytes: Range<usize>) -> impl Iterator<Item = Source> + '_ {
        let of = move |at: u16| (bytes.start / 4..bytes.end.div_ceil(4)).contains(&usize::from(at));
        self.bad_at(frame).into_iter().flat_map(|bad| &bad.mends).filter(move |(at, _)| of(*at)).map(move |(at, _)| Source::Mended(frame, *at))
    }

    fn page(&self, number: u32, from: Source) -> Option<Rc<Vec<u8>>> {
        if let Some((_, page)) = self.last.borrow().as_ref().filter(|(last, _)| *last == (number, from)) {
            return Some(page.clone());
        }
        let frame = match from {
            Source::Newest => self.has.newer.get(&number).copied(),
            Source::File => None,
            Source::Frame(frame) | Source::Mended(frame, _) => Some(frame),
        };
        let mut page = vec![0u8; PAGE];
        // (a part of the disk that cannot be read is passed over, and no other version is given for it: a place names a row of one version)
        let is_read = match frame.zip(self.log.as_ref()) {
            Some((frame, log)) => read(log, &mut page, page_in_log(frame), &self.unread),
            None => number != 0 && number <= self.pages && read(&self.file, &mut page, u64::from(number - 1) * PAGE as u64, &self.unread),
        };
        if let Source::Mended(frame, at) = from {
            let (_, more) = self.bad_at(frame)?.mends.iter().find(|(its, _)| *its == at)?;
            let number = page[4 * usize::from(at)..].first_chunk_mut::<4>()?;
            let is = word(*number, self.has.big_first).wrapping_add(*more);
            *number = if self.has.big_first { is.to_be_bytes() } else { is.to_le_bytes() };
        }
        is_read.then(|| Rc::new(page))
    }

    /// A page in which a long text goes on, with `left` bytes of its row, and the number of the next one. One that is gone is zeros (`secure_delete`).
    fn further(&self, number: u32, from: Source, left: usize) -> Option<(Rc<Vec<u8>>, u32)> {
        let page = self.page(number, from)?;
        let after = big(&page, 0).filter(|after| *after <= self.pages && (*after == 0 || left > PAGE - 4))?;
        page[4..PAGE.min(4 + left)].iter().any(|byte| *byte != 0).then_some((page, after))
    }

    /// Where the rows of a version of a page were written: its frame, after the number of its transaction. None: it is not in the log, or not as a transaction left it. A spoiled frame has a place too, when it says itself of
    /// which page it is and none behind it in its transaction may be of that page.
    fn written(&self, number: u32, from: Source) -> Option<(u32, u32)> {
        let frame = match from {
            Source::Newest => self.has.newer.get(&number).copied(),
            Source::File => None,
            Source::Frame(frame) | Source::Mended(frame, _) => Some(frame),
        };
        if let Some(bad) = frame.and_then(|frame| self.bad_at(frame)) {
            let good = self.has.good.get(&bad.says).into_iter().flatten().copied();
            let others = self.bad(bad.turn, bad.frame + 1, u32::MAX).filter(|other| [0, bad.says].contains(&other.says)).map(|other| (other.turn, other.frame));
            let is_last = !good.chain(others).any(|(turn, its)| turn == bad.turn && its > bad.frame);
            return (bad.says != 0 && is_last).then_some((bad.turn, bad.frame));
        }
        let all = self.has.good.get(&number)?;
        let at = all.iter().position(|(_, its)| Some(*its) == frame)?;
        all.get(at + 1).is_none_or(|(turn, _)| *turn != all[at].0).then_some(all[at])
    }

    /// The only thing that a further page of a text can be when its row stands in `row` (`written`), and whether it is good. The page was not written again between the text and that row, so it is the last frame up to
    /// there that says it is of this page. None: that may be another text, or a spoiled frame may be a later one. One transaction writes a page once, so in that of the last frame it is one only behind a spoiled frame that
    /// may have been its end, and only when its own head says so or nothing.
    fn stands(&self, number: u32, row: Option<(u32, u32)>) -> Option<(Source, bool)> {
        if self.has.spoiled == 0 {
            return Some((Source::Newest, true));
        }
        let row = row?;
        let up_to = || self.has.bad.iter().filter(|bad| bad.turn <= row.0);
        let good = self.has.good.get(&number).and_then(|all| all.iter().rfind(|(turn, _)| *turn <= row.0)).copied();
        let bad = up_to().rfind(|bad| bad.says == number).map(|bad| (bad.turn, bad.frame)).filter(|bad| good.is_none_or(|good| bad.0 > good.0));
        let (turn, frame) = bad.or(good)?;
        let is_of_another = turn == row.0 && up_to().any(|bad| bad.ends && (row.1..frame).contains(&bad.frame));
        let is_older = up_to().any(|bad| bad.turn > turn) || up_to().filter(|bad| bad.turn == turn && bad.frame >= frame).skip_while(|bad| !bad.ends).skip(1).any(|bad| [0, number].contains(&bad.says));
        (!is_of_another && !is_older).then_some((Source::Frame(frame), bad.is_none()))
    }

    fn bad(&self, turn: u32, first: u32, last: u32) -> impl Iterator<Item = &Bad> + '_ {
        self.has.bad.iter().filter(move |bad| bad.turn == turn && (first..=last).contains(&bad.frame))
    }

    /// What this page can be, as one transaction left it, the best last, and how many more pages of its text may be in doubt behind it. It is what a good frame of it says. When there is none, its frame is one of the
    /// spoiled ones, and the page of the file may be as that one was: so there are no more such pages in a text than spoiled frames.
    fn versions(&self, number: u32, by: Written, doubts: usize) -> (Vec<Source>, usize) {
        let Some((turn, first, last)) = by else { return (vec![Source::File], 0) };
        if let Some(good) = self.has.good.get(&number).and_then(|all| all.iter().rfind(|(its, frame)| *its == turn && (first..=last).contains(frame))) {
            return (vec![Source::Frame(good.1)], doubts);
        }
        if doubts == 0 {
            return (Vec::new(), 0);
        }
        let bad = |says_it: bool| self.bad(turn, first, last).filter(move |bad| (bad.says == number) == says_it).flat_map(|bad| bad.mends.last().filter(|(at, _)| *at == 0).map(|_| Source::Mended(bad.frame, 0)).into_iter().chain([Source::Frame(bad.frame)]));
        (std::iter::once(Source::File).chain(bad(false)).chain(bad(true)).collect(), doubts - 1)
    }

    /// All transactions that may have written this page: first those before the log, for that is one chain of pages only and soon looked at, then those that say that they did.
    fn writers(&self, number: u32) -> impl Iterator<Item = Written> + '_ {
        let good: BTreeSet<u32> = self.has.good.get(&number).into_iter().flatten().map(|(turn, _)| *turn).collect();
        let spoiled: BTreeSet<u32> = self.has.bad.iter().map(|bad| bad.turn).collect();
        let parts = spoiled.into_iter().rev().flat_map(move |turn| {
            let bad = move || self.has.bad.iter().filter(move |bad| bad.turn == turn).map(|bad| bad.frame);
            let begins = std::iter::once(0).chain(bad().map(|frame| frame + 1));
            begins.flat_map(move |first| std::iter::once(u32::MAX).chain(bad()).filter(move |last| first <= *last).map(move |last| Some((turn, first, last))))
        });
        std::iter::once(None).chain(good.into_iter().rev().map(|turn| Some((turn, 0, u32::MAX)))).chain(parts)
    }

    /// The whole text of a line of which `text` is known, and which has `left` more bytes from the page `next` on: the one that its proof fits. A text is written by one transaction and never again, so all its pages
    /// are taken as one left them. After `TRIES` it is given up.
    fn whole(&self, text: &[u8], next: u32, left: usize, proof: u32) -> Option<Vec<u8>> {
        let room = PAGE - 4;
        let mut tries = TRIES.0 * left.div_ceil(room) + TRIES.1;
        for by in self.writers(next) {
            tries = tries.checked_sub(1)?;
            let mut text = text.to_vec();
            // of each page: its number, what was not tried of it, how many pages behind it may be in doubt, and how long the text before it is, with its sum
            let doubts = by.map_or(0, |(turn, first, last)| self.bad(turn, first, last).count());
            let mut ways = vec![(next, self.versions(next, by, doubts), text.len(), proof::summed(proof::START, &text))];
            while let Some((_, (versions, _), ..)) = ways.last_mut() {
                let Some(from) = versions.pop() else {
                    ways.pop();
                    continue;
                };
                tries = tries.checked_sub(1)?;
                let (left, (number, (_, doubts), length, sum)) = (left - (ways.len() - 1) * room, &ways[ways.len() - 1]);
                let Some((page, after)) = self.further(*number, from, left) else { continue };
                text.truncate(*length);
                text.extend(&page[4..4 + left.min(room)]);
                let sum = proof::summed(*sum, &text[*length..]);
                if left <= room && proof::folded(sum) == proof {
                    return Some(text);
                }
                if after != 0 {
                    ways.push((after, self.versions(after, by, *doubts), text.len(), sum));
                }
            }
        }
        None
    }

    /// The `cell`th row of a page, if it makes sense. `kind` is that of the page.
    fn record<'a>(&self, page: &'a [u8], first: bool, kind: u8, cell: usize) -> Option<Record<'a>> {
        let begin = if first { 100 } else { 0 } + if kind == KEYS_ABOVE { 12 } else { 8 };
        let at = page.get(begin + 2 * cell..begin + 2 * cell + 2)?;
        let mut at = usize::from(u16::from_be_bytes([at[0], at[1]])) + if kind == KEYS_ABOVE { 4 } else { 0 };
        let (size, n) = varint(page.get(at..)?)?;
        at += n;
        let mut id = 0;
        if kind == ROWS {
            let (value, n) = varint(page.get(at..)?)?;
            (id, at) = (value as i64, at + n);
        }
        let size = usize::try_from(size).ok().filter(|size| (*size as u64) <= u64::from(self.pages) * PAGE as u64)?;
        // how much of a long row stays in the page: the rule of the format
        let most = if kind == ROWS { PAGE - 35 } else { (PAGE - 12) * 64 / 255 - 23 };
        let (here, rest) = if size <= most {
            (page.get(at..at + size)?, None)
        } else {
            let least = (PAGE - 12) * 32 / 255 - 23;
            let fits = least + (size - least) % (PAGE - 4);
            let here = page.get(at..at + if fits <= most { fits } else { least })?;
            (here, Some(big(page, at + here.len())?))
        };
        let (head, mut next) = varint(here)?;
        let head = usize::try_from(head).ok()?;
        let (mut values, mut begins) = (Vec::new(), head);
        while next < head {
            let (kind, n) = varint(here.get(next..)?)?;
            values.push((kind, begins));
            (next, begins) = (next + n, begins.checked_add(length(kind)?)?);
        }
        (next == head && begins == size).then_some(Record { id, values, here, begins: at, size, rest })
    }

    fn number(&self, record: &Record, value: usize) -> Option<i64> {
        let (kind, at) = *record.values.get(value)?;
        if kind == 8 || kind == 9 {
            return Some(kind as i64 - 8);
        }
        let bytes = record.here.get(at..at + length(kind).filter(|_| is_number(kind))?)?;
        Some(bytes.iter().fold(if bytes[0] & 0x80 == 0 { 0 } else { -1 }, |value, byte| value << 8 | i64::from(*byte)))
    }

    /// A text, which may go on in other pages; `row` is where its row was `written`. Where one of them is spoiled or may be more than one thing, or the page of the row is spoiled, the `proof` of a line says which
    /// one it is. When nothing fits it, a letter may be spoiled, or the number of the next page: so a spoiled page that is this one all the same is taken, and what comes behind it when that ends just where the text
    /// does. Else what comes before is given: half of what was said is better than nothing. A letter that is spoiled is replaced.
    fn text(&self, record: &Record, value: usize, row: Option<(u32, u32)>, proof: Option<u32>) -> Option<String> {
        let (kind, from) = *record.values.get(value).filter(|(kind, _)| is_text(*kind))?;
        let to = from + length(kind)?;
        let part = |begins: usize, bytes: &[u8]| bytes[from.saturating_sub(begins).min(bytes.len())..to.saturating_sub(begins).min(bytes.len())].to_vec();
        let mut text = part(0, record.here);
        let of_a_bad_row = row.map(|(_, frame)| frame).filter(|frame| self.bad_at(*frame).is_some());
        let (mut have, mut next, mut met) = (record.here.len(), record.rest, HashSet::new());
        let mut doubt = record.rest.filter(|_| of_a_bad_row.is_some()).map(|first| (first, have));
        while have < to {
            let Some(number) = next.filter(|number| met.insert(*number)) else { break };
            let there = self.stands(number, row);
            if doubt.is_none() && !there.is_some_and(|(_, is_good)| is_good) {
                doubt = Some((number, have));
            }
            let Some((page, after)) = there.and_then(|(there, _)| self.further(number, there, record.size - have)) else { break };
            text.extend(part(have, &page[4..]));
            have += PAGE - 4;
            next = Some(after).filter(|after| *after != 0);
        }
        if let Some((number, begins)) = doubt {
            let before = begins.saturating_sub(from);
            // when the page of the row is spoiled, it may be in the number of the first page
            let at = record.begins + record.here.len();
            let mended = of_a_bad_row.into_iter().flat_map(|frame| self.mended(frame, at..at + 4)).filter_map(|from| big(&self.page(0, from)?, at));
            if let Some(whole) = proof.and_then(|proof| std::iter::once(number).chain(mended).find_map(|number| self.whole(&text[..before], number, to - begins, proof))) {
                (text, have) = (whole, to);
            } else if have < to || (proof.is_none() && of_a_bad_row.is_some()) { // (nothing shows that a title goes on in the right page then)
                have = begins;
                text.truncate(before);
            }
        }
        if have >= to {
            return Some(String::from_utf8(text).unwrap_or_else(|spoiled| String::from_utf8_lossy(spoiled.as_bytes()).into_owned()));
        }
        Some(String::from_utf8_lossy(&text).trim_end_matches(['\0', char::REPLACEMENT_CHARACTER]).to_string())
    }

    fn talk(&self, record: &Record, row: Option<(u32, u32)>) -> Option<Talk> {
        let number = |value| self.number(record, value).unwrap_or(0);
        let text = |value| self.text(record, value, row, None).unwrap_or_default();
        let about = About { sub: number(5) != 0, parent: text(6), title: text(7), folder: text(8), at: number(9), gone: number(10) != 0, begun: number(11) != 0 };
        Some(Talk { id: record.id, handle: self.text(record, 1, row, None)?, aside: self.number(record, 2)?, about: Some(about) })
    }

    /// All rows of the conversations, and where every line is that can be read, in order. When a number has more than one name (one that was never committed, or a letter of one is spoiled), each name is a row, with a
    /// number of its own but for the first, and a line has that of the name its proof fits. When it fits none of them and is that of another conversation, it is the number that is spoiled, or its name is lost:
    /// so the number has that name too.
    pub fn all(&self) -> (HashMap<i64, Talk>, Vec<Place>) {
        let (mut names, mut lines) = (HashMap::new(), Vec::new());
        (1..=self.pages).for_each(|number| self.rows(number, Source::Newest, &mut names, &mut lines));
        let mut others: Vec<(bool, Vec<Place>)> = self.others().into_iter().map(|(number, from, is_good)| {
            let mut rows = Vec::new();
            self.rows(number, from, &mut names, &mut rows);
            (is_good, rows)
        }).collect();
        let (mut talks, mut numbers, mut named) = (HashMap::new(), HashMap::<i64, Vec<(u32, i64)>>::new(), HashMap::<u32, Vec<i64>>::new());
        for (number, mut names) in names {
            let best = names.iter().position(|talk| talk.about.is_some()).unwrap_or(0);
            names.swap(0, best);
            let about = names[0].about.clone().filter(|_| self.has.spoiled == 0); // then all of them are names of one conversation
            for (n, mut talk) in names.into_iter().enumerate() {
                talk.id = if n == 0 { number } else { i64::MIN + talks.len() as i64 };
                talk.about = talk.about.or_else(|| about.clone());
                let name = proof::of_handle(&talk.handle);
                numbers.entry(number).or_default().push((name, talk.id));
                named.entry(name).or_default().push(talk.id);
                talks.insert(talk.id, talk);
            }
        }
        let mut is_of_one = |place: &mut Place| {
            let its = numbers.entry(place.talk).or_default();
            if let Some((_, talk)) = its.iter().find(|(name, _)| *name == place.whose) {
                place.talk = *talk;
                return true;
            }
            let Some(same) = named.get(&place.whose).filter(|same| same.iter().all(|talk| talks[talk].handle == talks[&same[0]].handle)) else { return false };
            let talk = Talk { id: i64::MIN + talks.len() as i64, handle: talks[&same[0]].handle.clone(), aside: 0, about: same.iter().find_map(|talk| talks[talk].about.clone()) };
            its.push((place.whose, talk.id));
            place.talk = talk.id;
            talks.insert(talk.id, talk);
            true
        };
        lines.retain_mut(|place| is_of_one(place) || self.is_sure(place.page)); // (what can only be this line is it, also when a letter or a number of it is spoiled)
        lines.sort_unstable();
        lines.dedup_by_key(|line| (line.talk, line.saying, line.id, line.proof)); // a row that was being moved to another page may be in both, but another line may have its number when that is spoiled
        if !others.is_empty() {
            // A line is never changed, so any version of it is as good as the newest: only those are missing that no good page has. (A transaction that failed gives the numbers of its rows back, so the number of a
            // line alone is not enough to know it.) One that is the same but for the lower half of its proof is another line with a spoiled number when that half fits its text, else it is that half that is spoiled.
            let mut taken = HashMap::<(i64, u32), HashSet<i64>>::new();
            let its = |place: &Place| (place.id, (place.proof >> 32) as u32);
            lines.iter().for_each(|line| { taken.entry(its(line)).or_default().insert(line.proof); });
            let mut is_new = |place: &Place| {
                let same = taken.entry(its(place)).or_default();
                let is_new = same.is_empty() || (!same.contains(&place.proof) && self.line(place).is_some_and(|line| proof::folded(proof::summed(proof::START, line.text.as_bytes())) == place.proof as u32));
                is_new && same.insert(place.proof)
            };
            for good in [true, false] {
                let mut more = Vec::new();
                for (_, rows) in others.iter_mut().filter(|(is_good, _)| *is_good == good) {
                    let here: Vec<i64> = rows.iter().map(|place| place.id).collect();
                    let mut nth = 0..;
                    rows.retain_mut(|place| {
                        let nth = nth.next().unwrap_or(0);
                        is_of_one(place) && is_new(place) && (good || !self.is_there(place, (&here[..nth], &here[nth..]), &lines))
                    });
                    more.append(rows);
                }
                lines.extend(more);
                lines.sort_unstable();
            }
        }
        (talks, lines)
    }

    /// What is read beside the newest versions of the pages when a frame is spoiled, and whether it can be spoiled no more than those: every other version from before the last spoiled frame of the pages that are in the
    /// log, the newest first, that of the file last. The rows that the page of that frame had are there still, also those that were in another page before. Then the spoiled frames, of which only what makes sense is
    /// taken. (What was replaced behind them has only what was deleted.)
    fn others(&self) -> Vec<(u32, Source, bool)> {
        if self.has.spoiled == 0 {
            return Vec::new();
        }
        let last = self.has.bad.last().map_or(0, |bad| bad.frame);
        let older = self.has.good.iter().flat_map(|(page, all)| all.iter().map(|(_, frame)| (*page, *frame))).filter(|(page, frame)| *frame < last && self.has.newer.get(page) != Some(frame));
        let mut older: Vec<(u32, Source, bool)> = older.map(|(page, frame)| (page, Source::Frame(frame), true)).collect();
        older.sort_unstable_by_key(|(_, frame, _)| std::cmp::Reverse(*frame));
        let of_the_file = self.has.newer.keys().map(|page| (*page, Source::File, true));
        let mut bad: Vec<(u32, Source, bool)> = self.has.bad.iter().rev().map(|bad| (if bad.is_spoiled { 0 } else { bad.says }, Source::Frame(bad.frame), false)).collect();
        bad.sort_by_key(|(page, ..)| *page == 0);
        older.into_iter().chain(of_the_file).chain(bad).collect()
    }

    /// Whether the number of this row is spoiled and the same line stands in the same saying under the one it had. The rows of a page stand in the order of their numbers, mostly with none missing: so a row whose number
    /// follows on one beside it is as it was, else it had one that is missing there. `before` and `from` are the numbers of the rows of its page, up to this one and from this one on (one row may be there more than once).
    fn is_there(&self, place: &Place, (before, from): (&[i64], &[i64]), lines: &[Place]) -> bool {
        let (before, after) = (before.iter().rfind(|id| **id != place.id), from.iter().find(|id| **id != place.id));
        let (before, after) = match (before, after) {
            (Some(before), Some(after)) => (*before, *after),
            (Some(before), None) => (*before, before.saturating_add(2)),
            (None, Some(after)) => (after.saturating_sub(2), *after),
            (None, None) => return false,
        };
        if place.id == before.saturating_add(1) || place.id == after.saturating_sub(1) {
            return false;
        }
        let begin = lines.partition_point(|line| (line.talk, line.saying) < (place.talk, place.saying));
        let same = lines[begin..].iter().take_while(|line| (line.talk, line.saying) == (place.talk, place.saying)).filter(|line| before < line.id && line.id < after && line.id != place.id);
        self.line(place).is_some_and(|line| same.into_iter().any(|there| self.line(there).as_ref() == Some(&line)))
    }

    /// Whether a line can be read of it, or could be if the disk were better: false is said only of a file that was read to its end.
    pub fn holds_a_line(&self) -> bool {
        let (mut talks, mut lines) = (HashMap::new(), Vec::new());
        (1..=self.pages).map(|number| (number, Source::Newest, true)).chain(self.others()).any(|(number, from, _)| {
            self.rows(number, from, &mut talks, &mut lines);
            !lines.is_empty()
        }) || self.unread.get()
    }

    /// The line that is in this row, if it is one: the tables are told apart by what is in their rows, for the page that names them may be the one that is lost.
    fn place(&self, record: &Record, id: i64, (page, from): Version, cell: usize) -> Option<Place> {
        let [(0, _), numbers @ .., (text, _)] = &record.values[..] else { return None };
        if numbers.len() != 7 || !is_text(*text) || !numbers.iter().all(|(kind, _)| is_number(*kind)) {
            return None;
        }
        let of = |value| self.number(record, value);
        let (talk, saying, proof) = (of(1)?, of(2)?, of(7)?);
        Some(Place { talk, saying, id, proof, page, from, cell: cell as u16, whose: proof::whose(proof, [saying, of(3)?, of(4)?, of(5)?, of(6)?, length(*text)? as i64]) })
    }

    /// The rows of one version of a page.
    fn rows(&self, number: u32, from: Source, names: &mut HashMap<i64, Vec<Talk>>, lines: &mut Vec<Place>) {
        let Some(page) = self.page(number, from) else { return };
        let head = if number == 1 { 100 } else { 0 };
        let kind = page[head];
        if ![ROWS, KEYS, KEYS_ABOVE].contains(&kind) {
            return;
        }
        let row = self.written(number, from);
        let cells = usize::from(u16::from_be_bytes([page[head + 3], page[head + 4]])).min(PAGE / 2);
        let records: Vec<(usize, Record)> = (0..cells).filter_map(|cell| Some((cell, self.record(&page, number == 1, kind, cell)?))).collect();
        let mut before = None;
        for (nth, (cell, record)) in records.iter().enumerate() {
            // the rows of a table stand in the order of their numbers: when there is one number only between those beside it, it is that one
            let after = records.get(nth + 1).map(|(_, next)| next.id);
            let between = before.and_then(|before: i64| before.checked_add(1)).filter(|between| *between != record.id && between.checked_add(1) == after);
            if kind == ROWS && between.is_some() && records.iter().filter(|(_, other)| other.begins == record.begins).count() > 1 {
                continue; // it is not this number that is spoiled, but the place of the row: this is another one that is there already
            }
            let id = between.unwrap_or(record.id);
            before = Some(id);
            if let Some(place) = Some(record).filter(|_| kind == ROWS).and_then(|record| self.place(record, id, (number, from), *cell)) {
                lines.push(place);
                // in a spoiled frame it may be one of its numbers that is spoiled, up to the upper half of its proof: with what that has to be, it may be of a conversation there is
                if let Source::Frame(frame) = from {
                    let numbers = record.begins + record.values[1].1..record.begins + record.values[8].1 - 4;
                    let mended = self.mended(frame, numbers).filter_map(|from| self.place(&self.record(&self.page(number, from)?, number == 1, kind, *cell)?, id, (number, from), *cell));
                    lines.extend(mended.filter(|mended| mended.whose != place.whose));
                }
                continue;
            }
            let kinds: Vec<u64> = record.values.iter().map(|(kind, _)| *kind).collect();
            match kinds[..] {
                [0, handle, aside, next, note, ..] if kind == ROWS && is_text(handle) && is_number(aside) && is_number(next) && is_text(note) => {
                    if let Some(talk) = self.talk(record, row) {
                        // (where nobody can say which version is the newer, the time does; when it is the same, a file that has all of the log is the newer one)
                        let at = |talk: &Talk| talk.about.as_ref().map(|about| about.at);
                        let is_newer = |there: &Talk| match from {
                            Source::Newest => true,
                            Source::File => !self.is_sure(number) && (at(&talk) > at(there) || (self.filled && at(&talk) == at(there))),
                            Source::Frame(frame) | Source::Mended(frame, _) => number != 0 && at(&talk) > at(there) && self.has.newer.get(&number).is_none_or(|newer| *newer < frame),
                        };
                        let names = names.entry(talk.id).or_default();
                        match names.iter_mut().find(|there| there.handle == talk.handle) {
                            None => names.push(talk),
                            Some(there) => if there.about.is_none() || is_newer(there) { *there = talk }
                        }
                    }
                }
                [handle, aside, id] if kind != ROWS && is_text(handle) && is_number(aside) && is_number(id) => {
                    if let (Some(handle), Some(aside), Some(id)) = (self.text(record, 0, row, None), self.number(record, 1), self.number(record, 2)) {
                        let names = names.entry(id).or_default();
                        if names.iter().all(|there| there.handle != handle) {
                            names.push(Talk { id, handle, aside, about: None });
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub fn line(&self, place: &Place) -> Option<Line> {
        let page = self.page(place.page, place.from)?;
        let record = self.record(&page, place.page == 1, ROWS, usize::from(place.cell))?;
        let row = record.rest.and_then(|_| self.written(place.page, place.from));
        let line = Line {
            seq: self.number(&record, 3)?, saying: place.saying, at: self.number(&record, 4)?, person: self.number(&record, 5)? != 0, between: self.number(&record, 6)? != 0, text: self.text(&record, 8, row, self.number(&record, 7).map(|proof| proof as u32))?,
        };
        *self.last.borrow_mut() = Some(((place.page, place.from), page.clone()));
        Some(line)
    }
}
