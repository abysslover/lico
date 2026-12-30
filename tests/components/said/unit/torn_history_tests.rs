//! Stores of any history, spoiled in any place: what is left is read, and nothing that nobody said (`torn_tests.rs` has the single cases).

use super::tests::{line, say, Dice, Folder};
use super::torn_tests::{fail, letters, number_of, numbered, read, was_said, Said, FRAME, PAGE};
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// A page as the two files have it: its number, whether it is in the log and where it begins there, the rows of it by their numbers, each with the number in its text, and
/// the numbers in all the parts of texts that are in it.
struct Stood {
    page: usize,
    in_log: bool,
    at: usize,
    rows: Vec<(i64, i64)>,
    parts: BTreeSet<i64>,
    has_names: bool,
}

/// A store that was used at random, and what is in it at the end.
struct History {
    file: Vec<u8>,
    log: Vec<u8>,
    said: Said,
    forgotten: Vec<i64>,
    /// The number in the text of each line that is there, by the number of its row.
    live: BTreeMap<i64, i64>,
    /// Every page of the file and of the frames that were committed.
    pages: Vec<Stood>,
}

/// The rows of a leaf page of a table, read as plainly as can be.
fn rows_of(page: &[u8]) -> Vec<(i64, i64)> {
    let cells = if page[0] == 13 { usize::from(page[3]) << 8 | usize::from(page[4]) } else { 0 };
    let row = |cell: usize| {
        let mut at = usize::from(page[8 + 2 * cell]) << 8 | usize::from(page[9 + 2 * cell]);
        let mut number = || {
            let mut value = 0i64;
            loop {
                at += 1;
                value = value << 7 | i64::from(page[at - 1] & 0x7F);
                if page[at - 1] < 0x80 { return value }
            }
        };
        let (_, id) = (number(), number());
        let mut words = page[at..].split(|byte| *byte == b'<' || *byte == b'>');
        words.next().filter(|numbers| numbers.len() < 60)?;
        Some((id, std::str::from_utf8(words.next()?).ok()?.strip_suffix(".0")?.parse().ok()?))
    };
    (0..cells).filter_map(row).collect()
}

impl History {
    fn of(dice: &mut Dice) -> History {
        let f = Folder::new("torn-history");
        let store = f.open();
        let (mut said, mut now, mut forgotten) = (Said::new(), BTreeMap::<String, Vec<i64>>::new(), Vec::new());
        let checkpoint = || locked(&store.write).query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| r.get::<_, i64>(1)).unwrap();
        for _ in 0..12 + dice.roll(30) {
            let (talk, begin) = (format!("claude:{}", dice.roll(5)), said.len() as i64);
            let what = dice.roll(25);
            let mut lines = |count: u64, dice: &mut Dice| -> Vec<Line> {
                let of_one = (dice.roll(2) == 0).then(|| (dice.roll(2) == 0, dice.roll(2) == 0, 10 + dice.roll(if count < 5 { 5000 } else { 300 }))); // all are lines of one saying, as long as one another
                let lines: Vec<Line> = (begin..begin + count as i64).map(|n| {
                    let length = if dice.roll(3) == 0 { 3000 + dice.roll(14_000) } else { 10 + dice.roll(700) };
                    let its = Line { between: dice.roll(2) == 0, ..line(n, n, dice.roll(2) == 0, &numbered(n, length as usize)) };
                    of_one.map_or(its, |(person, between, length)| Line { between, ..line(begin, begin, person, &numbered(n, length as usize)) })
                }).collect();
                said.extend(lines.iter().map(|line| (number_of(line), (talk.clone(), line.clone()))));
                lines
            };
            match what {
                0..=11 => {
                    let lines = lines(1 + dice.roll(4), dice);
                    say(&store, &talk, &lines);
                    now.entry(talk).or_default().extend(lines.iter().map(number_of));
                }
                12..=14 => {
                    let lines = lines(60, dice);
                    if !fail(&store, &talk, &lines) {
                        now.entry(talk).or_default().extend(lines.iter().map(number_of));
                    }
                }
                15..=18 => {
                    store.set_aside(&talk).unwrap();
                    let again: Vec<i64> = now.remove(&talk).unwrap_or_default().into_iter().filter(|_| dice.roll(4) > 0).collect();
                    say(&store, &talk, &again.iter().map(|n| said[n].1.clone()).collect::<Vec<_>>());
                    now.insert(talk, again);
                }
                19..=21 => drop(store.settle(&talk, || ()).unwrap()),
                22 => drop(store.tell(&talk, &About { title: format!("title {begin}"), at: begin, ..About::default() }).unwrap()),
                23 => drop(checkpoint()),
                _ => if store.forget(&talk).unwrap() {
                    forgotten.extend(said.iter().filter(|(_, (its, _))| *its == talk).map(|(n, _)| *n));
                    now.remove(&talk);
                }
            }
        }
        let live = locked(&store.write).prepare("SELECT id, text FROM line").unwrap().query_map([], |r| Ok((r.get(0)?, number_of(&line(-1, -1, true, &r.get::<_, String>(1)?))))).unwrap().collect::<rusqlite::Result<_>>().unwrap();
        let (file, log) = (std::fs::read(folder(&f.0).join("said.sqlite")).unwrap(), std::fs::read(folder(&f.0).join("said.sqlite-wal")).unwrap());
        let frames = checkpoint() as usize; // (the bytes were taken before)
        let of = |in_log: bool, page: usize, at: usize, bytes: &[u8]| {
            let bytes = &bytes[at..at + PAGE];
            let number = |part: &[u8]| std::str::from_utf8(part).ok()?.split_once('.')?.0.parse().ok();
            let parts = bytes.split(|byte| *byte == b'<').skip(1).filter_map(|part| number(&part[..part.iter().position(|byte| *byte == b'>')?])).collect();
            Stood { page, in_log, at, rows: rows_of(bytes), parts, has_names: bytes.windows(7).any(|word| word == b"claude:") }
        };
        let in_log = (0..frames).map(|n| 32 + n * FRAME).map(|at| of(true, u32::from_be_bytes(log[at..at + 4].try_into().unwrap()) as usize, at + 24, &log));
        let pages = (0..file.len() / PAGE).map(|n| of(false, n + 1, n * PAGE, &file)).chain(in_log).collect();
        History { file, log, said, forgotten, live, pages }
    }

    fn bytes(&self, page: &Stood) -> &[u8] {
        &(if page.in_log { &self.log } else { &self.file })[page.at..page.at + PAGE]
    }

    /// Where something is spoiled: whether in the log, and which bytes.
    fn place(&self, dice: &mut Dice) -> (bool, Range<usize>) {
        let page = &self.pages[dice.roll(self.pages.len() as u64) as usize];
        let (length, block) = (if page.in_log { self.log.len() } else { self.file.len() }, page.at / 512 * 512);
        let byte = page.at + dice.roll(PAGE as u64) as usize;
        let head = page.at.saturating_sub(24);
        let range = match dice.roll(9) {
            0 if page.in_log => head..head + 4,
            1 if page.in_log => head + 4..head + 8,
            2 if page.in_log => head + 8..head + 16,
            3 if page.in_log => head + 16..head + 24,
            4 if page.in_log => { // the last frame that counts: nothing after it shows what it was
                let last = self.pages.iter().map(|page| page.at).rfind(|_| page.in_log).unwrap();
                [last - 8..last, last - 24..last - 20, last + 100..last + 101][dice.roll(3) as usize].clone()
            }
            5 => page.at..page.at + PAGE,
            6 | 7 => block..block + PAGE,
            8 if page.in_log && dice.roll(4) == 0 => 0..32,
            _ => byte..byte + 1,
        };
        (page.in_log, range.start..range.end.min(length))
    }

    /// Spoils it, reads what can be read, and says how many lines there are that are not as they were said.
    fn check(&self, f: &Folder, (in_log, range): (bool, Range<usize>), way: usize, of: &str) -> usize {
        let spoil = [(|byte| byte ^ 0x20) as fn(u8) -> u8, |byte| byte ^ 1, |byte| byte ^ 0x80, |_| 0, |byte| byte.wrapping_mul(167).wrapping_add(91)][way];
        let range = if way < 3 { range.start..range.start + 1 } else { range };
        let (mut file, mut log) = (self.file.clone(), self.log.clone());
        (if in_log { &mut log } else { &mut file })[range.clone()].iter_mut().for_each(|byte| *byte = spoil(*byte));
        std::fs::write(f.0.join("said.sqlite"), file).unwrap();
        std::fs::write(f.0.join("said.sqlite-wal"), log).unwrap();
        let (lines, _) = read(&f.0);
        let of = format!("{of}: {} at {range:?} (frame {}), way {way}", if in_log { "the log" } else { "the file" }, range.start.saturating_sub(32) / FRAME);

        let (touched, whole): (Vec<&Stood>, Vec<&Stood>) = self.pages.iter().partition(|page| page.in_log == in_log && range.start < page.at + PAGE && page.at < range.end);
        let (mut changed, mut there) = (0, BTreeMap::<i64, Vec<usize>>::new());
        for (talk, line) in &lines {
            // (a name that was itself spoiled is nobody's: what is under it may be right all the same)
            let spoiled_name = touched.iter().any(|page| page.has_names) && self.said.values().all(|(its, _)| its != talk);
            let whose = if spoiled_name { self.said.get(&number_of(line)).map_or(talk, |(its, _)| its) } else { talk };
            if was_said(&self.said, whose, line) {
                let n = number_of(line);
                assert!(!self.forgotten.contains(&n), "{of}: {n} of {talk} was forgotten");
                there.entry(n).or_default().push(line.text.len());
                continue;
            }
            // then it stood in the spoiled page, and is another one only there
            let is_like = |n: i64, (_, want): &(String, Line)| {
                // up to what is spoiled and behind it (a letter that is none is written with three bytes) it is as it was, but for the end of a text that goes on in other pages
                let (a, b) = (want.text.as_bytes(), line.text.as_bytes());
                let before = a.iter().zip(b).take_while(|(a, b)| a == b).count();
                // (in the file nothing shows that the number of the next page is another one: then a page of another text follows)
                if !in_log && (range.len() > 1 || range.start % PAGE < 4) && (a.len() - before).wrapping_sub(1) % (PAGE - 4) > PAGE - 20 {
                    return true;
                }
                let behind = &b[(before + 3 * range.len()).min(b.len())..];
                let others = line.text.split('<').filter_map(|part| part.split_once('>')?.0.split_once('.')?.0.parse().ok()).filter(|other| *other != n && self.said.contains_key(other));
                others.count() < 3 && (behind.is_empty() || a.windows(behind.len()).any(|there| there == behind)) // (a digit may be the letter that is another one)
            };
            let from = touched.iter().flat_map(|page| &page.parts).find(|n| self.said.get(n).is_some_and(|said| is_like(**n, said)));
            assert!(from.is_some(), "{of}: nobody said number {} of {} bytes in {talk}, {:?}", number_of(line), line.text.len(), self.said.get(&number_of(line)).map(|(its, want)| (its, want.text.len(), want.text.bytes().zip(line.text.bytes()).position(|(a, b)| a != b))));
            // one byte takes no line from its conversation
            let (its, want) = &self.said[from.unwrap()];
            assert!(range.len() > 1 || whose == its, "{of}: number {} of {its} is in {talk}", from.unwrap());
            there.entry(*from.unwrap()).or_default().push(line.text.len().min(want.text.len()));
            changed += 1;
        }
        if touched.iter().filter(|page| page.has_names).count() > 1 {
            return changed; // the names may be lost
        }
        let mut newest = BTreeMap::new();
        newest.extend(self.pages.iter().map(|page| (page.page, page)));
        let mut wanted = BTreeMap::<i64, usize>::new();
        let is_letter = range.len() == 1 && (in_log || range.start % PAGE >= 4); // not the number of the next page in the file, where nothing shows that it is another one
        // whether it is a letter of the text beside this row that is spoiled: then the row is there all the same
        let is_its_letter = |page: &Stood, row: (i64, i64)| {
            let (bytes, word) = (self.bytes(page), format!("<{}.0>", row.1));
            let at = Some(bytes).filter(|_| range.len() == 1 && page.rows.contains(&row)).and_then(|bytes| bytes.windows(word.len()).position(|there| there == word.as_bytes()));
            at.is_some_and(|at| (page.at + at..page.at + at + letters(bytes, at, &self.said[&row.1].1.text)).contains(&range.start))
        };
        for (id, n) in self.live.iter().filter(|(id, n)| whole.iter().any(|page| page.rows.contains(&(**id, **n))) || touched.iter().any(|page| is_its_letter(page, (**id, **n)))) {
            *wanted.entry(*n).or_default() += 1;
            let length = there.get(n).into_iter().flatten().max();
            assert!(length.is_some(), "{of}: row {id}, number {n} is not there");
            let is_touched = touched.iter().any(|page| page.rows.contains(&(*id, *n)) && !is_its_letter(page, (*id, *n)));
            // the further pages of its text, each as it was in some place
            let mut further = newest.values().filter(|page| self.bytes(page)[0] == 0 && page.parts.contains(n));
            if is_letter || further.all(|page| whole.iter().any(|other| other.page == page.page && self.bytes(other) == self.bytes(page))) {
                assert!(*length.unwrap() == self.said[n].1.text.len() || is_touched, "{of}: only {length:?} of {} bytes of number {n}", self.said[n].1.text.len());
            }
        }
        for (n, wanted) in wanted {
            assert!(there[&n].len() >= wanted, "{of}: number {n} is there {} times, not {wanted}", there[&n].len());
        }
        changed
    }
}

#[test]
fn wherever_a_store_of_any_history_is_spoiled_all_that_is_left_is_read_and_nothing_nobody_said() {
    const HISTORIES: usize = 8;
    const SPOILS: usize = 40;
    let (f, mut changed) = (Folder::new("torn-any"), 0);
    for round in 0..HISTORIES {
        let mut dice = Dice(5220261234 * (round as u64 + 1));
        let history = History::of(&mut dice);
        for _ in 0..SPOILS {
            let (place, way) = (history.place(&mut dice), dice.roll(5) as usize);
            changed += history.check(&f, place, way, &format!("history {round}"));
        }
    }
    assert!(changed > 0, "sometimes a letter is another one");
}
