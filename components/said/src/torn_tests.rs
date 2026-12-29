//! What is read of a store whose write-ahead log is spoiled: against all that stands in a page nobody touched.

use super::tests::{line, say, Folder};
use super::torn::Torn;
use super::*;
use std::collections::BTreeMap;
use std::ops::Range;

/// The size of a page, and of a page with the head of its frame.
pub(super) const PAGE: usize = 4096;
pub(super) const FRAME: usize = 24 + PAGE;

/// The two files of a store, and what was said in it: by the number that stands in the text.
struct Files {
    name: &'static str,
    file: Vec<u8>,
    log: Vec<u8>,
    said: BTreeMap<i64, (String, Line)>,
    about: About,
    /// All of the log is in the file.
    is_filled: bool,
    /// The pages: where each lies in the log (None: in the file), and the lines of which it has the row, or a further part of the text.
    pages: Vec<(Option<usize>, Vec<i64>, Vec<i64>)>,
}

impl Files {
    fn of(f: &Folder, name: &'static str, said: &BTreeMap<i64, (String, Line)>, about: &About, is_filled: bool) -> Files {
        let bytes = |name: &str| std::fs::read(folder(&f.0).join(name)).unwrap();
        let mut files = Files { name, file: bytes("said.sqlite"), log: bytes("said.sqlite-wal"), said: said.clone(), about: about.clone(), is_filled, pages: Vec::new() };
        let has = |page: &[u8], word: String| page.windows(word.len()).any(|there| there == word.as_bytes());
        let of = |at: Option<usize>, page: &[u8]| (at, said.keys().copied().filter(|n| page[0] == 13 && has(page, format!("alpha{n}."))).collect(), said.keys().copied().filter(|n| page[0] == 0 && has(page, format!("/{n}/"))).collect());
        let in_log = (0..files.frames()).map(|n| 32 + n * FRAME).map(|at| of(Some(at), &files.log[at + 24..][..PAGE]));
        files.pages = files.file.chunks_exact(PAGE).map(|page| of(None, page)).chain(in_log).collect();
        files
    }

    /// The frames of the last use of the log.
    fn frames(&self) -> usize {
        self.log[32..].chunks_exact(FRAME).take_while(|frame| frame[8..16] == self.log[16..24]).count()
    }

    /// The lines that can be read when these bytes of the log are not what they were, and whether all of the text can: from the pages alone, whatever stands before them.
    fn readable(&self, spoiled: &Range<usize>) -> BTreeMap<i64, bool> {
        let touched = |at: Option<usize>, from: usize, to: usize| at.is_some_and(|at| spoiled.start < at + to && at + from < spoiled.end);
        let pages: Vec<_> = self.pages.iter().filter(|(at, ..)| !touched(*at, 24, FRAME)).collect();
        let rows = self.said.iter().filter(|(n, _)| pages.iter().any(|(_, rows, _)| rows.contains(n)));
        rows.map(|(n, (_, line))| (*n, line.text.len() < 1000 || pages.iter().any(|(at, _, further)| further.contains(n) && !touched(*at, 0, 8)))).collect()
    }
}

pub(super) fn read(dir: &Path) -> (Vec<(String, Line)>, Option<About>) {
    let torn = Torn::open(dir).unwrap().unwrap();
    let (talks, lines) = torn.all();
    let about = talks.values().find(|talk| talk.handle == "claude:0").and_then(|talk| talk.about.clone());
    (lines.iter().filter_map(|place| Some((talks.get(&place.talk)?.handle.clone(), torn.line(place)?))).collect(), about)
}

/// A store with a log that is not in the file, and one with a log that is; also behind the frames of an earlier use, in which a line was that is deleted.
fn stores(is_second_use: bool) -> [Files; 2] {
    let f = Folder::new(if is_second_use { "torn-second" } else { "torn-first" });
    let store = f.open();
    let (mut said, mut about) = (BTreeMap::new(), About::default());
    let mut add = |n: i64| {
        let text = if n % 4 == 3 { format!("alpha{n}. {}", format!("/{n}").repeat(6000 / format!("/{n}").len())) } else { format!("alpha{n}. {}", "w ".repeat(250)) };
        let (talk, line) = (format!("claude:{}", n % 2), Line { between: n % 3 == 0, ..line(n, n, n % 2 == 0, &text) });
        say(&store, &talk, std::slice::from_ref(&line));
        said.insert(n, (talk, line));
    };
    let checkpoint = || locked(&store.write).query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(())).unwrap();
    let first = if is_second_use { 16 } else { 0 };
    (0..first).for_each(&mut add);
    if is_second_use {
        say(&store, "claude:0", &[line(500, 500, true, "canaryinthemine")]);
        locked(&store.write).execute("DELETE FROM line WHERE seq = 500", []).unwrap();
        checkpoint(); // the next one who writes begins the log anew
    }
    for n in first..first + 10 {
        add(n);
        if n % 4 == 0 {
            about = About { title: format!("title {n}"), at: n, ..About::default() };
            assert!(store.tell("claude:0", &about).unwrap());
        }
    }
    let open = Files::of(&f, if is_second_use { "a second use" } else { "a first use" }, &said, &about, false);
    checkpoint();
    let all = [open, Files::of(&f, if is_second_use { "a second use, filled" } else { "a first use, filled" }, &said, &about, true)];
    for files in &all {
        let frames = files.frames();
        assert!(frames > 30, "{}: {frames}", files.name);
        assert_eq!(files.log.len() > 32 + (frames + 6) * FRAME, files.name.starts_with("a second"), "{}: {frames}", files.name);
    }
    all
}

#[test]
fn a_spoiled_part_of_the_log_takes_nothing_away_that_stands_in_another_place() {
    spoil_each_part(stores(false));
}

#[test]
fn a_spoiled_part_of_a_log_that_was_begun_anew_brings_nothing_back_from_before() {
    spoil_each_part(stores(true));
}

/// Each part of the log is spoiled, one after the other, and all is read that stands in the pages nobody touched: each block in three ways, and of the parts of a frame each in another way than in the next.
fn spoil_each_part(stores: [Files; 2]) {
    let (mut spoils, mut cut) = (0, 0);
    for files in stores {
        let f = Folder::new(if files.name.starts_with("a second") { "torn-log-second" } else { "torn-log-first" });
        std::fs::write(f.0.join("said.sqlite"), &files.file).unwrap();
        let end = 32 + files.frames() * FRAME;
        let mut parts: Vec<(&str, Range<usize>)> = vec![("no part", 0..0), ("the kind of the log", 0..4), ("the size of the pages", 8..12), ("the salts of the log", 16..24), ("the sum of the log", 24..32), ("the head of the log", 0..32)];
        for (n, at) in (32..end).step_by(FRAME).enumerate() {
            parts.extend([("a page number", at..at + 4), ("a commit size", at + 4..at + 8), ("the salts", at + 8..at + 16), ("the first salt", at + 8..at + 12), ("the sum", at + 16..at + 24), ("a head", at..at + 24)]);
            parts.extend([0, 1, 2].map(|k| [0, 3, 9, 700, 2048, 3900, 4000, 4090][(3 * n + k) % 8]).map(|byte| ("a byte of a page", at + 24 + byte..at + 25 + byte)));
            parts.push(("a page", at + 24..at + FRAME));
        }
        parts.extend((0..end).step_by(4096).map(|at| ("a block", at..(at + 4096).min(files.log.len()))));
        for (nth, (what, part)) in parts.into_iter().enumerate() {
            let readable = files.readable(&part);
            cut += usize::from(readable.len() < files.said.len());
            let ways = [("a bit", (|byte| byte ^ 0x20) as fn(u8) -> u8), ("zeros", |_| 0), ("noise", |byte| byte.wrapping_mul(167).wrapping_add(91))];
            for (how, spoil) in ways.into_iter().enumerate().filter(|(way, _)| what == "a block" || *way == nth % 3).map(|(_, way)| way) {
                let mut log = files.log.clone();
                let spoiled = if how == "a bit" { part.start..part.end.min(part.start + 1) } else { part.clone() };
                log[spoiled].iter_mut().for_each(|byte| *byte = spoil(*byte));
                std::fs::write(f.0.join("said.sqlite-wal"), &log).unwrap();
                spoils += 1;
                let of = format!("{}: {what} at {part:?} (frame {}), {how}", files.name, (part.start.max(32) - 32) / FRAME);
                let (lines, about) = read(&f.0);
                assert!(lines.len() <= files.said.len(), "{of}: {} lines", lines.len());
                assert!(!lines.iter().any(|(_, line)| line.text.contains("canary")), "{of}: what was deleted before this use of the log is back");
                for (n, is_whole) in &readable {
                    let (talk, want) = &files.said[n];
                    let there: Vec<&(String, Line)> = lines.iter().filter(|(_, line)| line.seq == *n).collect();
                    assert_eq!(there.len(), 1, "{of}: alpha{n}");
                    let (its, got) = there[0];
                    // (a text may be only the beginning of what it was, or be another one in what is spoiled and nowhere else)
                    let same = |a: &mut dyn Iterator<Item = (u8, u8)>| a.take_while(|(a, b)| a == b).count();
                    let (a, b) = (want.text.as_bytes(), got.text.as_bytes());
                    let around = same(&mut a.iter().copied().zip(b.iter().copied())) + same(&mut a.iter().rev().copied().zip(b.iter().rev().copied()));
                    let is_as_it_was = want.text.starts_with(&got.text) || around + part.len() >= a.len();
                    assert!(its == talk && is_as_it_was && got.text.starts_with(&format!("alpha{n}.")), "{of}: alpha{n} of {talk} is {} bytes of {its}", got.text.len());
                    assert_eq!(*got, Line { text: got.text.clone(), ..want.clone() }, "{of}");
                    assert!(got.text == want.text || !is_whole, "{of}: only {} of {} bytes of alpha{n}", got.text.len(), want.text.len());
                }
                assert!(!files.is_filled || (about.as_ref() == Some(&files.about) && readable.len() == files.said.len()), "{of}: {about:?}");
                assert!(about.is_some_and(|about| about.title.is_empty() || about.title == format!("title {}", about.at)), "{of}");
            }
        }
    }
    assert!(spoils > 800 && cut > 3, "{spoils} spoils, and {cut} with something that is in no other place");
}

#[test]
fn an_earlier_use_of_the_log_is_never_taken_for_the_last_one() {
    let f = Folder::new("torn-uses");
    let store = f.open();
    let title = |title: &str, at: i64| assert!(store.tell("claude:0", &About { title: title.into(), at, ..About::default() }).unwrap());
    (0..6).for_each(|n| say(&store, "claude:0", &[line(n, n, true, &format!("alpha{n}."))]));
    say(&store, "claude:0", &[line(500, 500, true, "canaryinthemine")]);
    title("old", 7);
    locked(&store.write).execute("DELETE FROM line WHERE seq = 500", []).unwrap();
    title("newer", 7);
    let checkpoint = || locked(&store.write).query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(())).unwrap();
    checkpoint();
    title("newest", 8); // one frame, and behind it all those of the use before
    checkpoint();
    let (said, about) = ((0..6).map(|n| (n, ("claude:0".to_string(), line(n, n, true, &format!("alpha{n}."))))).collect(), store.known().unwrap()["claude:0"].clone());
    let files = Files::of(&f, "one frame", &said, &about, true);
    assert!(files.frames() == 1 && files.log.len() > 32 + 20 * FRAME);
    let g = Folder::new("torn-uses-copy");
    std::fs::write(g.0.join("said.sqlite"), &files.file).unwrap();
    for part in [0..0, 0..4, 16..24, 24..32, 0..32, 32..36, 40..48, 48..56, 32..56, 0..4096] {
        let mut log = files.log.clone();
        log[part.clone()].fill(0);
        std::fs::write(g.0.join("said.sqlite-wal"), &log).unwrap();
        let (lines, title) = read(&g.0);
        assert_eq!((lines, title), (said.values().cloned().collect(), Some(about.clone())), "{part:?}");
    }
}

#[test]
fn a_part_that_cannot_be_read_now_is_asked_for_again_and_what_could_be_read_is_taken() {
    let f = Folder::new("torn-unread");
    let store = f.open();
    say(&store, "claude:a", &[line(0, 0, true, "in the file")]);
    assert!(db::empty_the_log(&locked(&store.write)).unwrap());
    say(&store, "claude:a", &[line(1, 1, true, "in the log")]);
    let (file, log) = (std::fs::read(folder(&f.0).join("said.sqlite")).unwrap(), std::fs::read(folder(&f.0).join("said.sqlite-wal")).unwrap());
    let from = f.0.join("said.damaged-7");
    std::fs::create_dir_all(&from).unwrap();
    std::fs::write(from.join("said.sqlite"), &file).unwrap();
    drop(store);
    std::fs::remove_dir_all(folder(&f.0)).unwrap();
    let store = f.open();
    let to_do = || to_recover(&folder(&f.0));

    let its_log = from.join("said.sqlite-wal");
    std::fs::create_dir(&its_log).unwrap(); // it can be opened, and no byte of it can be read
    assert_eq!((store.recover(&from, || ()), store.size().unwrap().lines), (Ok(1), 1), "what could be read is there");
    assert_eq!(to_do(), std::slice::from_ref(&from), "and the folder is not done");
    std::fs::remove_dir(&its_log).unwrap();
    std::os::unix::fs::symlink(&its_log, &its_log).unwrap(); // it is there, and cannot be opened
    assert!(matches!(store.recover(&from, || ()), Err(Error::Failed(_))));
    assert_eq!(to_do(), std::slice::from_ref(&from));
    std::fs::write(from.join("said.sqlite"), "").unwrap(); // the lines are in the log alone
    for n in 0..3 { // (one of which no line can be read goes when there are more than two)
        let blank = f.0.join(format!("said.damaged-{}", [5, 8, 9][n]));
        std::fs::create_dir_all(&blank).unwrap();
        std::fs::write(blank.join("said.sqlite"), "").unwrap();
    }
    store.recover(&f.0.join("said.damaged-9"), || ()).unwrap();
    assert!(from.exists() && !f.0.join("said.damaged-8").exists(), "a folder nobody could look into is none without a line");

    std::fs::remove_file(&its_log).unwrap();
    std::fs::write(from.join("said.sqlite"), &file).unwrap();
    std::fs::write(&its_log, &log).unwrap();
    assert_eq!((store.recover(&from, || ()), store.size().unwrap().lines), (Ok(1), 2), "the rest, and nothing twice");
    assert!(!to_do().contains(&from));
}

/// Everything that was ever said, by the number that stands in the text again and again, so that every part of a text shows whose it is and where in it it stood.
pub(super) type Said = BTreeMap<i64, (String, Line)>;

pub(super) fn numbered(n: i64, length: usize) -> String {
    (0..).map(|at| format!("<{n}.{at}>")).scan(0, |have, word| { *have += word.len(); (*have - word.len() < length).then_some(word) }).collect()
}

/// Takes all that can be read of the store in `f` when its log is `log` into a new one: each line that is there then, with its conversation.
fn recovered(f: &Folder, log: &[u8]) -> Vec<(String, Line)> {
    recovered_of(f, &std::fs::read(folder(&f.0).join("said.sqlite")).unwrap(), log)
}

fn recovered_of(f: &Folder, file: &[u8], log: &[u8]) -> Vec<(String, Line)> {
    let (new, from) = (Folder(f.0.join("new")), f.0.join("said.damaged-7"));
    std::fs::create_dir_all(&from).unwrap();
    std::fs::write(from.join("said.sqlite"), file).unwrap();
    std::fs::write(from.join("said.sqlite-wal"), log).unwrap();
    let store = new.open();
    store.recover(&from, || ()).unwrap();
    std::fs::remove_dir_all(&from).unwrap();
    let write = locked(&store.write);
    let mut ask = write.prepare("SELECT handle, seq, saying, line.at, person, agents, text FROM line JOIN talk ON talk.id = line.talk ORDER BY seq").unwrap();
    let all = ask.query_map([], |r| Ok((r.get(0)?, Line { seq: r.get(1)?, saying: r.get(2)?, at: r.get(3)?, person: r.get(4)?, between: r.get(5)?, text: r.get(6)? }))).unwrap();
    all.collect::<rusqlite::Result<_>>().unwrap()
}

/// The number a line of `Said` has: that at the beginning of its text (several lines of one saying have the same `seq`), or its `seq` when nothing of the text is there.
pub(super) fn number_of(line: &Line) -> i64 {
    line.text.strip_prefix('<').and_then(|text| text.split_once(".0>")?.0.parse().ok()).unwrap_or(line.seq)
}

/// Whether it is a line that was said in that conversation, or the beginning of one.
pub(super) fn was_said(said: &Said, talk: &str, line: &Line) -> bool {
    said.get(&number_of(line)).is_some_and(|(its, want)| its == talk && want.text.starts_with(&line.text) && *line == Line { text: line.text.clone(), ..want.clone() })
}

/// Lets a conversation be written that does not fit on the disk: a part of it is in the log when it fails. False: there were free pages enough.
pub(super) fn fail(store: &Store, talk: &str, lines: &[Line]) -> bool {
    let limit = |pages: i64| locked(&store.write).pragma_update(None, "max_page_count", pages).unwrap();
    let there: i64 = locked(&store.write).pragma_query_value(None, "page_count", |r| r.get(0)).unwrap();
    locked(&store.write).pragma_update(None, "cache_size", 8).unwrap(); // so that it is written before its end
    limit(there + 40);
    let has_failed = matches!(store.add(talk, &Reached::default(), lines), Err(Error::Failed(_)));
    limit(1 << 30);
    has_failed
}

#[test]
fn the_lines_of_a_transaction_that_failed_go_to_no_other_conversation() {
    let f = Folder::new("torn-failed");
    let store = f.open();
    let mut said = Said::new();
    let mut of = |talk: &str, numbers: Range<i64>| -> Vec<Line> {
        let lines: Vec<Line> = numbers.map(|n| line(n, n, true, &numbered(n, 400))).collect();
        said.extend(lines.iter().map(|line| (line.seq, (talk.to_string(), line.clone()))));
        lines
    };
    say(&store, "claude:x", &of("claude:x", 0..5));
    assert!(fail(&store, "claude:big", &of("claude:big", 1000..2000)));
    (5..9).for_each(|n| say(&store, "claude:small", &of("claude:small", n..n + 1))); // it has the number the other one had
    let log = std::fs::read(folder(&f.0).join("said.sqlite-wal")).unwrap();
    assert!(log.windows(7).any(|word| word == b"<1200.0"), "the frames of what failed are there still");
    let there = recovered(&f, &log);
    assert_eq!(there.iter().map(|(_, line)| line.seq).collect::<Vec<_>>(), (0..9).collect::<Vec<_>>(), "no part of it was ever committed");
    assert!(there.iter().all(|(talk, line)| was_said(&said, talk, line)));
    let frames = (log.len() - 32) / FRAME;
    for frame in (0..frames).step_by(3).chain([frames - 1]) { // when the last one is spoiled nobody can say that it did not end the transaction
        let mut log = log.clone();
        log[32 + frame * FRAME + 24 + 4000] ^= 0x20;
        assert!(recovered(&f, &log).iter().all(|(talk, line)| was_said(&said, talk, line) || (talk == &said[&line.seq].0 && line.text.len() == said[&line.seq].1.text.len())), "frame {frame} of {frames}");
    }
}

#[test]
fn a_deleted_text_does_not_come_back_with_a_part_of_another_one_in_it() {
    let f = Folder::new("torn-mixed");
    let store = f.open();
    let mut said = Said::new();
    let mut of = |talk: &str, n: i64, length: usize| {
        said.insert(n, (talk.to_string(), line(n, n, false, &numbered(n, length))));
        said[&n].1.clone()
    };
    let first = [of("claude:a", 0, 20), of("claude:a", 1, 12_000)];
    say(&store, "claude:a", &first);
    store.set_aside("claude:a").unwrap();
    say(&store, "claude:a", &first);
    assert!(store.settle("claude:a", || ()).unwrap());
    say(&store, "claude:b", &[of("claude:b", 2, 8000)]); // on the pages that are free now, but not on all of them
    let log = std::fs::read(folder(&f.0).join("said.sqlite-wal")).unwrap();
    let mut wholes = 0;
    for frame in 0..(log.len() - 32) / FRAME {
        let mut log = log.clone();
        log[32 + frame * FRAME + 3] ^= 1; // the number of its page
        let there = recovered(&f, &log);
        for (talk, line) in &there {
            assert!(was_said(&said, talk, line), "frame {frame}: {} bytes of {talk}, {:?}", line.text.len(), said.get(&line.seq).map(|(_, want)| want.text.bytes().zip(line.text.bytes()).position(|(a, b)| a != b)));
        }
        wholes += usize::from((0..3).all(|n| there.iter().any(|(_, line)| *line == said[&n].1)));
    }
    assert_eq!(wholes, (log.len() - 32) / FRAME, "and nothing is lost: every frame has a page that is as it was");
}

#[test]
fn the_last_part_of_a_text_is_taken_and_not_what_its_page_was_before() {
    let mut met = 0;
    for filler in 0..2 {
        let f = Folder::new("torn-trunk");
        let store = f.open();
        let text = |n: i64| line(n, n, true, &numbered(n, 4600)); // it goes on in one other page
        let twice = |talk: &str, lines: &[Line]| {
            say(&store, talk, lines);
            store.set_aside(talk).unwrap();
            say(&store, talk, lines);
        };
        say(&store, "claude:f", &(100..100 + filler).map(|n| line(n, n, true, &numbered(n, 500))).collect::<Vec<_>>());
        twice("claude:b", &[text(1)]);
        twice("claude:c", &[text(2), text(3)]);
        // the first text of `claude:a` is on the last page of the file, and all that comes later is on pages that are free again
        say(&store, "claude:a", &[text(4)]);
        assert!(store.settle("claude:b", || ()).unwrap());
        say(&store, "claude:a", &[text(5)]);
        assert!(store.settle("claude:c", || ()).unwrap());
        store.set_aside("claude:a").unwrap();
        say(&store, "claude:a", &[text(4), text(5)]);
        assert!(store.settle("claude:a", || ()).unwrap()); // so the last page is free, and names the other one that is
        let last = line(6, 6, true, &numbered(6, 4600 + PAGE - 4));
        say(&store, "claude:a", std::slice::from_ref(&last));
        let mut log = std::fs::read(folder(&f.0).join("said.sqlite-wal")).unwrap();
        let (end, page) = (log.len() - FRAME, |at: usize| &log[at + 24..at + FRAME]);
        let named_others = |at: usize| log[at..at + 4] == log[end..end + 4] && page(at)[..12] == [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, page(at)[11]];
        met += usize::from(page(end)[0] == 0 && (32..end).step_by(FRAME).any(named_others));
        log[end + 16..end + 24].fill(0);
        let there = recovered(&f, &log);
        assert!(there.iter().any(|(_, line)| *line == last), "{filler}: {:?}", there.iter().map(|(_, line)| line.text.len()).collect::<Vec<_>>());
    }
    assert!(met > 0);
}

#[test]
fn lines_of_one_saying_that_are_the_same_are_all_taken() {
    let f = Folder::new("torn-same");
    let store = f.open();
    let same = line(0, 0, true, &"again ".repeat(100));
    for count in 1..20 { // sometimes the last page that is written is a new one with lines
        say(&store, "claude:a", std::slice::from_ref(&same));
        let mut log = std::fs::read(folder(&f.0).join("said.sqlite-wal")).unwrap();
        let last = log.len() - FRAME;
        log[last + 16..last + 24].fill(0); // the sum: nobody can show that this frame is good
        assert_eq!(recovered(&f, &log), vec![("claude:a".to_string(), same.clone()); count]);
    }
}

/// The two files of the store in `f` as they are now.
fn files(f: &Folder) -> [Vec<u8>; 2] {
    ["said.sqlite", "said.sqlite-wal"].map(|name| std::fs::read(folder(&f.0).join(name)).unwrap())
}

fn checkpoint(store: &Store) {
    locked(&store.write).query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(())).unwrap();
}

/// Where the page begins that has this word, the last one of them.
fn page_with(bytes: &[u8], word: &str, first: usize, step: usize) -> usize {
    (first..bytes.len()).step_by(step).rfind(|at| bytes[*at..*at + PAGE].windows(word.len()).any(|there| there == word.as_bytes())).unwrap()
}

#[test]
fn a_letter_that_is_spoiled_in_the_log_takes_no_other_one_of_a_long_text_away() {
    let long = numbered(1, 200_003);
    for is_last in [false, true] { // the text ends the log, or another line follows
        let f = Folder::new("torn-letter");
        let store = f.open();
        say(&store, "claude:a", &[line(0, 0, true, "hello")]);
        say(&store, "claude:a", &[line(1, 1, true, &long)]);
        if !is_last {
            say(&store, "claude:a", &[line(2, 2, true, "one more")]);
        }
        let [_, log] = files(&f);
        let text_of = |log: &[u8]| recovered(&f, log).into_iter().find(|(talk, line)| talk == "claude:a" && line.seq == 1).unwrap().1.text;
        let first = page_with(&log, &long[14_000..14_010], 56, FRAME);
        let last = page_with(&log, &long[long.len() - 10..], 56, FRAME);
        for page in [first, (first + 25 * FRAME), last] {
            for at in [[104, 104], [107, 107], [600, 1700], [401, 401]] { // one letter, in different places of a number of four bytes, or two
                let mut log = log.clone();
                at.iter().for_each(|at| log[page + at] = b'#');
                let text = text_of(&log);
                assert_eq!((text.len(), text.bytes().zip(long.bytes()).filter(|(a, b)| a != b).count()), (long.len(), if at[0] == at[1] { 1 } else { 2 }), "{is_last}: {at:?} in the page at {page}");
            }
            for bit in (0..32).step_by(5) { // the number of the next page
                let mut log = log.clone();
                log[page + bit / 8] ^= 1 << (bit % 8);
                assert!(text_of(&log) == long, "{is_last}: bit {bit} of the number of the next page at {page}");
            }
        }
        let mut log = log.clone();
        log[first + 25 * FRAME + 3000..][..PAGE].fill(0); // a block that lies in two frames
        let text = text_of(&log);
        assert!(long.starts_with(&text) && text.len() > 100_000, "{is_last}: {} bytes up to the spoiled page", text.len());
    }
}

#[test]
fn a_line_whose_conversation_is_another_number_is_still_of_its_own() {
    let f = Folder::new("torn-number");
    let store = f.open();
    let said: Vec<(String, Line)> = (0..3).map(|n| (format!("claude:{}", ["a", "b", "c"][n]), line(n as i64, n as i64, true, &format!("the secret of conversation {n}")))).collect();
    said.iter().for_each(|(talk, line)| say(&store, talk, std::slice::from_ref(line)));
    checkpoint(&store);
    let [file, _] = files(&f);
    let text = file.windows(28).position(|there| there == said[1].1.text.as_bytes()).unwrap();
    let row = (0..text).rfind(|at| file[*at..].starts_with(&[10, 0])).unwrap(); // its head: ten kinds, that of the id first
    let talk = row + 10;
    assert_eq!(file[talk], 2);
    for bit in 0..8 {
        let mut file = file.clone();
        file[talk] ^= 1 << bit;
        assert_eq!(recovered_of(&f, &file, &[]), said, "bit {bit}");
    }
}

#[test]
fn what_is_left_of_a_failed_transaction_makes_nothing_unsure() {
    let f = Folder::new("torn-left");
    let store = f.open();
    let long = numbered(0, 200_003);
    say(&store, "claude:a", &[line(0, 0, true, &long)]);
    checkpoint(&store);
    say(&store, "claude:a", &[line(1, 1, true, "one more")]);
    assert!(fail(&store, "claude:b", &(2..1000).map(|n| line(n, n, true, &numbered(n, 400))).collect::<Vec<_>>()));
    (1000..1003).for_each(|n| say(&store, "claude:a", &[line(n, n, true, "one more")]));
    let [mut file, log] = files(&f);
    let page = page_with(&file, &long[90_000..90_010], 0, PAGE);
    file[page + 101] = b'#';
    let there = recovered_of(&f, &file, &log);
    assert_eq!((there.len(), there[0].1.text.len()), (5, long.len()), "nothing in the log is spoiled");
}

#[test]
fn a_text_whose_bytes_are_all_there_is_found_among_what_its_pages_were_before() {
    let f = Folder::new("torn-reused");
    let store = f.open();
    let (first, second) = (line(0, 0, true, &numbered(0, 100 * PAGE)), line(1, 1, true, &numbered(1, 60 * PAGE)));
    say(&store, "claude:a", std::slice::from_ref(&first));
    checkpoint(&store);
    store.set_aside("claude:a").unwrap();
    say(&store, "claude:a", std::slice::from_ref(&first));
    assert!(store.settle("claude:a", || ()).unwrap());
    say(&store, "claude:b", std::slice::from_ref(&second)); // on pages that lead on through the first one in the file
    let [file, log] = files(&f);
    let g = Folder::new("torn-reused-copy");
    std::fs::write(g.0.join("said.sqlite"), file).unwrap();
    for frame in (0..(log.len() - 32) / FRAME).rev().step_by(4) {
        let mut log = log.clone();
        let head = 32 + frame * FRAME;
        log[head + 3] ^= 1; // the number of its page, and its sum
        log[head + 20] ^= 1;
        std::fs::write(g.0.join("said.sqlite-wal"), log).unwrap();
        let (lines, _) = read(&g.0);
        for (talk, want) in [("claude:a", &first), ("claude:b", &second)] {
            assert!(lines.iter().any(|(its, line)| its == talk && line == want), "frame {frame}: {talk}, {:?}", lines.iter().map(|(_, line)| line.text.len()).collect::<Vec<_>>());
        }
    }
}

#[test]
fn what_the_file_says_of_the_size_of_its_pages_is_not_asked() {
    let f = Folder::new("torn-size");
    let store = f.open();
    (0..50).for_each(|n| say(&store, "claude:a", &[line(n, n, true, &numbered(n, 300))]));
    for _ in 0..2 { // all in the log, and all in the file
        let [file, log] = files(&f);
        for byte in [0x00, 0x01, 0x02, 0x04, 0x08, 0x20, 0x40, 0x80, 0xFF] {
            let mut file = file.clone();
            if let Some(size) = file.get_mut(16) { *size = byte }
            assert_eq!(recovered_of(&f, &file, &log).len(), 50, "{byte:#x}");
        }
        assert!(db::empty_the_log(&locked(&store.write)).unwrap());
    }
}

/// Where each row of a leaf page of a table lies: its number, where that begins, and where its head does, read as plainly as can be.
fn cells_of(page: &[u8]) -> Vec<(i64, usize, usize)> {
    let cells = if page[0] == 13 { usize::from(page[3]) << 8 | usize::from(page[4]) } else { 0 };
    let row = |cell: usize| {
        let mut at = usize::from(page[8 + 2 * cell]) << 8 | usize::from(page[9 + 2 * cell]);
        let mut number = || {
            let (begins, mut value) = (at, 0i64);
            loop {
                at += 1;
                value = value << 7 | i64::from(page[at - 1] & 0x7F);
                if page[at - 1] < 0x80 { return (value, begins) }
            }
        };
        let (_, (id, begins)) = (number(), number());
        (id, begins, at)
    };
    (0..cells).map(row).collect()
}

/// How many letters of `text` stand in a page from `at` on.
pub(super) fn letters(page: &[u8], at: usize, text: &str) -> usize {
    page[at..].iter().zip(text.as_bytes()).take_while(|(a, b)| a == b).count()
}

#[test]
fn a_spoiled_letter_beside_the_row_of_a_long_text_costs_that_letter_alone() {
    for length in [4200, 200_000] {
        let f = Folder::new("torn-row");
        let store = f.open();
        let long = numbered(1, length);
        say(&store, "claude:a", &[line(0, 0, true, "hello"), line(2, 2, true, "one more")]);
        say(&store, "claude:a", &[line(1, 1, true, &long)]);
        let [_, log] = files(&f);
        let page = page_with(&log, "<1.0>", 56, FRAME);
        let text = page + log[page..].windows(5).position(|there| there == b"<1.0>").unwrap();
        let here = letters(&log, text, &long);
        assert!(log[page] == 13 && here > 100 && here < long.len());
        let text_of = |at: usize, spoil: u8| {
            let mut log = log.clone();
            log[at] ^= spoil;
            let there = recovered(&f, &log);
            assert_eq!(there.len(), 3, "{length}: {spoil:#x} at {at}");
            there.into_iter().find(|(talk, line)| talk == "claude:a" && line.seq == 1).unwrap().1.text
        };
        for at in (0..4).map(|n| text + 100 + n).chain([text + here - 1]) {
            for bit in [0, 4] { // low in a number of four bytes, and high
                let got = text_of(at, 1 << bit);
                assert_eq!((got.len(), got.bytes().zip(long.bytes()).filter(|(a, b)| a != b).count()), (long.len(), 1), "{length}: bit {bit} of the letter at {}", at - text);
            }
        }
        for bit in (0..32).step_by(3) {
            assert!(text_of(text + here + bit / 8, 1 << (bit % 8)) == long, "{length}: bit {bit} of the number of the page where it goes on");
            assert!(text_of(text - 4 + bit / 8, 1 << (bit % 8)) == long, "{length}: bit {bit} of the sum of the text");
        }
    }
}

#[test]
fn a_spoiled_number_of_a_line_takes_no_other_line_away() {
    let f = Folder::new("torn-id");
    let store = f.open();
    let text = |n: i64| if n % 10 == 4 { "the same words again and again, as long as the others are".to_string() } else { format!("line {n:03} of a message, {}", "as long as it is. ".repeat(2)) };
    let said: Vec<Line> = (0..120).map(|n| Line { text: text(n), ..line(0, 0, true, "") }).collect();
    say(&store, "claude:a", &said);
    let in_the_log = files(&f);
    checkpoint(&store);
    let [file, _] = files(&f);
    let g = Folder::new("torn-id-copy");
    for (is_log, [file, log]) in [(true, in_the_log), (false, [file, Vec::new()])] {
        let (bytes, first, step) = if is_log { (&log, 56, FRAME) } else { (&file, 0, PAGE) };
        let pages = (first..bytes.len()).step_by(step).filter(|at| bytes[*at] == 13 && bytes[*at..*at + PAGE].windows(5).any(|word| word == b"as lo"));
        let (mut rows, mut wrong_order) = (0, 0);
        for page in pages {
            let cells = cells_of(&bytes[page..page + PAGE]);
            for (nth, (id, begins, _)) in cells.iter().enumerate() {
                rows += 1;
                for bit in 0..7 {
                    let (mut file, mut log) = (file.clone(), log.clone());
                    (if is_log { &mut log } else { &mut file })[page + begins] ^= 1 << bit;
                    std::fs::write(g.0.join("said.sqlite"), file).unwrap();
                    std::fs::write(g.0.join("said.sqlite-wal"), log).unwrap();
                    let there: Vec<Line> = read(&g.0).0.into_iter().map(|(talk, line)| { assert_eq!(talk, "claude:a"); line }).collect();
                    if (1..cells.len() - 1).contains(&nth) {
                        assert!(there == said, "in the log: {is_log}, bit {bit} of the number of row {id}: {} lines", there.len());
                    } else { // no row stands on both sides of it in its page: it may be in another place of its saying
                        let sorted = |lines: &[Line]| { let mut lines: Vec<String> = lines.iter().map(|line| line.text.clone()).collect(); lines.sort(); lines };
                        assert_eq!(sorted(&there), sorted(&said), "in the log: {is_log}, bit {bit} of the number of row {id}: {}, {:?}", there.len(), cells);
                        wrong_order += usize::from(there != said);
                    }
                }
            }
        }
        assert!(rows == 120 && wrong_order < 60, "{rows} rows, {wrong_order}");
    }
}

#[test]
fn a_long_text_that_stands_whole_in_the_file_is_read_there_whatever_is_spoiled_in_the_log() {
    let f = Folder::new("torn-region");
    let store = f.open();
    let long = numbered(1, 400_000);
    say(&store, "claude:a", &[line(0, 0, true, "hello")]);
    say(&store, "claude:a", &[line(1, 1, true, &long)]);
    checkpoint(&store);
    let [_, log] = files(&f);
    for size in [32 << 10, 256 << 10] {
        for at in (0..log.len()).step_by(37_000) {
            let mut log = log.clone();
            let end = log.len().min(at + size);
            log[at..end].fill(0);
            let there = recovered(&f, &log);
            assert!(there.len() == 2 && there[1].1.text == long, "{size} bytes at {at}: {:?}", there.iter().map(|(_, line)| line.text.len()).collect::<Vec<_>>());
        }
    }
}

#[test]
fn a_spoiled_number_in_a_row_of_the_log_is_made_what_it_was() {
    let f = Folder::new("torn-numbers");
    let store = f.open();
    say(&store, "claude:other", &[line(7, 7, true, "another one")]);
    let lines: Vec<Line> = (0..5).map(|n| Line { at: 1_700_000_000 + n, ..line(300 + n, 200 + n, n % 2 == 0, &format!("the text of line {n}, {}", "and more ".repeat(5))) }).collect();
    say(&store, "claude:a", &lines);
    let [_, log] = files(&f);
    let page = page_with(&log, "the text of line 2", 56, FRAME);
    let text = page + log[page..].windows(18).position(|there| there == b"the text of line 2").unwrap();
    let (_, _, head) = cells_of(&log[page..page + PAGE]).into_iter().filter(|(.., head)| page + head < text).max_by_key(|(.., head)| *head).unwrap();
    let numbers = page + head + usize::from(log[page + head])..text;
    assert!(numbers.len() > 14, "{numbers:?}");
    for bit in 0..8 * numbers.len() {
        let mut log = log.clone();
        log[numbers.start + bit / 8] ^= 1 << (bit % 8);
        let there: Vec<Line> = recovered(&f, &log).into_iter().filter(|(talk, _)| talk == "claude:a").map(|(_, line)| line).collect();
        assert_eq!(there, lines, "bit {bit}");
    }
}

#[test]
fn one_frame_that_is_left_of_a_failed_transaction_makes_nothing_unsure() {
    let f = Folder::new("torn-one-left");
    let store = f.open();
    let long = numbered(0, 11_761);
    say(&store, "claude:a", &[line(0, 0, true, &long)]);
    checkpoint(&store);
    say(&store, "claude:a", &[line(1, 1, true, "one more")]);
    assert!(fail(&store, "claude:b", &(2..1000).map(|n| line(n, n, true, &numbered(n, 400))).collect::<Vec<_>>()));
    (1000..1003).for_each(|n| say(&store, "claude:a", &[line(n, n, true, "one more")]));
    let [file, mut log] = files(&f);
    let of_this_use = |at: &usize| log[at + 8..at + 16] == log[16..24];
    let end = (32..log.len()).step_by(FRAME).filter(of_this_use).rfind(|at| log[at + 4..at + 8] != [0; 4]).unwrap();
    assert!(of_this_use(&(end + FRAME)) && log[end + FRAME..end + FRAME + 4] != [0; 4], "the next ones were written over all the others");
    log.truncate(end + 2 * FRAME);
    let page = page_with(&file, &long[9000..9010], 0, PAGE);
    let mut spoiled = file.clone();
    spoiled[page + 101] = b'#';
    let there = recovered_of(&f, &spoiled, &log);
    assert_eq!((there.len(), there[0].1.text.len()), (5, long.len()), "nothing in the log is spoiled");
}
