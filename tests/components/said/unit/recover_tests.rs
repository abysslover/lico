//! What is taken back from a damaged store, against what was said in it.

use super::tests::{found, found_in, line, names, say, tend_all, Dice, Folder, Plain, Told};
use super::*;
use lico_search::bot_find::Terms;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Puts the store aside and says where it is now.
fn put_aside(f: &Folder) -> PathBuf {
    Store::put_aside(&folder(&f.0)).unwrap();
    to_recover(&folder(&f.0)).pop().unwrap()
}

fn rows(store: &Store) -> i64 {
    locked(&store.write).query_row("SELECT count(*) FROM talk", [], |r| r.get(0)).unwrap()
}

/// Every line that a store has, by its conversation.
fn all_lines(store: &Store) -> BTreeSet<(String, String)> {
    let write = locked(&store.write);
    let mut ask = write.prepare("SELECT handle, text FROM line JOIN talk ON talk.id = line.talk").unwrap();
    let all = ask.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    all
}

#[test]
fn what_was_said_in_a_damaged_store_is_found_in_the_new_one_and_is_taken_once() {
    let f = Folder::new("back");
    let store = f.open();
    let long = format!("lantern of many pages {}", "대화 ".repeat(5000)); // it goes on in other pages of the file
    let about = About { sub: true, parent: "claude:p".into(), title: "등대".into(), folder: "a folder".into(), at: 77, gone: true, begun: true };
    say(&store, "claude:gone", &[line(0, 0, true, "alpha before")]);
    store.set_aside("claude:gone").unwrap();
    say(&store, "claude:gone", &[line(5, 0, true, "yes"), Line { between: true, ..line(6, 1, false, &long) }, line(7, 1, false, "beta"), line(8, 2, true, "yes"), line(-300, 3, true, "")]);
    store.tell("claude:gone", &about).unwrap();
    say(&store, "claude:deleted", &[line(0, 0, true, "canaryinthemine"), line(1, 1, true, &format!("canaryinthemine {long}"))]);
    say(&store, "codex:b", &[line(0, 0, true, "gamma")]);
    store.add("codex:empty", &Reached { next: 4, note: "n".into() }, &[]).unwrap();
    assert!(store.forget("claude:deleted").unwrap());
    let (lines, hit) = (all_lines(&store), found(&store, "pages beta")["claude:gone"].clone());
    drop(store);
    let from = put_aside(&f);
    let held = |from: &Path| -> BTreeMap<PathBuf, Vec<u8>> { std::fs::read_dir(from).unwrap().flatten().map(|e| (e.path(), std::fs::read(e.path()).unwrap())).collect() };
    let was = held(&from);

    let store = f.open();
    assert_eq!(store.recover(&from, || ()).unwrap(), 2);
    assert_eq!(all_lines(&store), lines);
    assert_eq!(store.known().unwrap(), HashMap::from([("claude:gone".to_string(), about), ("codex:b".to_string(), About::default())]));
    assert_eq!(found(&store, "pages beta")["claude:gone"], hit, "with its place, its time, its side and its sort");
    assert_eq!(found(&store, "before")["claude:gone"].sort, Sort::Sub);
    assert!(names(&store, "canaryinthemine").is_empty(), "a deletion the person asked for is not undone");
    assert_eq!((found(&store, "yes")["claude:gone"].seq, store.size().unwrap().lines), (8, 7), "what was said twice is there twice");
    assert_eq!(store.reached("claude:gone").unwrap(), Some(Reached::default()), "its record, if there is one, is read from its start");
    let mut now = held(&from);
    assert_eq!(now.remove(&from.join("recovered")), Some(Vec::new()));
    assert_eq!(now, was, "it is only read");
    assert!(to_recover(&folder(&f.0)).is_empty());

    assert_eq!(store.recover(&from, || ()).unwrap(), 0);
    assert_eq!((all_lines(&store), store.size().unwrap().lines, rows(&store)), (lines, 7, 5), "nothing is there twice");
    say(&store, "codex:b", &[line(9, 0, true, "gamma"), line(10, 1, true, "delta")]);
    assert!(store.settle("codex:b", || ()).unwrap());
    assert_eq!((found(&store, "gamma")["codex:b"].seq, store.size().unwrap().lines), (9, 8));
}

#[test]
fn a_conversation_that_is_read_already_keeps_its_rows_and_its_place_and_what_is_taken_is_older() {
    let f = Folder::new("known");
    let store = f.open();
    say(&store, "claude:a", &[line(0, 0, true, "alpha one"), line(1, 1, true, "only before"), line(2, 2, true, "alpha old")]);
    say(&store, "claude:c", &[line(0, 0, true, "alpha one"), line(1, 1, true, "omega")]);
    drop(store);
    let from = put_aside(&f);
    let store = f.open();
    let (at, about) = (Reached { next: 7, note: "a place".into() }, About { title: "new".into(), ..About::default() });
    store.add("claude:a", &at, &[line(5, 0, true, "alpha one"), line(6, 1, true, "alpha new")]).unwrap();
    store.tell("claude:a", &about).unwrap();
    store.add("claude:c", &at, &[line(5, 0, true, "alpha one"), line(6, 1, true, "omega")]).unwrap();
    assert_eq!(store.recover(&from, || ()).unwrap(), 1, "of the other one everything is there");
    assert_eq!((store.reached("claude:a").unwrap(), &store.known().unwrap()["claude:a"]), (Some(at), &about));
    assert_eq!(store.size().unwrap().lines, 6);
    let old_and_new = |store: &Store| {
        assert_eq!(found(store, "alpha")["claude:a"].text, "alpha new", "what was taken was written last and is older all the same");
        assert_eq!(found(store, "alpha one")["claude:a"].seq, 5);
        assert_eq!((found(store, "before")["claude:a"].seq, found(store, "alpha old")["claude:a"].seq), (1, 2));
    };
    old_and_new(&store);
    say(&store, "claude:other", &(0..40).map(|n| line(n, n, false, &"y ".repeat(4000))).collect::<Vec<_>>());
    assert_eq!(tend_all(&store), 1);
    old_and_new(&store); // by the index
}

#[test]
fn a_recovery_that_is_killed_anywhere_is_done_by_the_next_host_and_doubles_nothing() {
    let f = Folder::new("killed");
    let store = f.open();
    let much = "word ".repeat(120);
    for talk in ["claude:a", "claude:b"] {
        // (every hundredth saying is the same one)
        let text = |n: i64| if n / 3 % 100 == 0 { format!("go on {much}") } else { format!("number{n}. {much}") };
        say(&store, talk, &(0..5000).map(|n| line(n, n / 3, n % 2 == 0, &text(n))).collect::<Vec<_>>());
    }
    say(&store, "codex:c", &[line(0, 0, true, "gamma")]);
    let lines = all_lines(&store);
    drop(store);
    let from = put_aside(&f);
    let (mut kills, mut most) = (0, 0);
    loop {
        let store = f.open();
        assert_eq!(to_recover(&folder(&f.0)), std::slice::from_ref(&from));
        let mut left = 2; // each host does a little more, and dies when it asks for the next pass
        let done = catch_unwind(AssertUnwindSafe(|| store.recover(&from, || {
            assert!(left > 0, "killed");
            left -= 1;
        })));
        let size = store.size().unwrap().lines;
        assert!(size <= 10_001 && size >= most, "{size}");
        most = size;
        match done {
            Ok(done) => break assert!(done.is_ok()),
            Err(_) => kills += 1,
        }
    }
    let store = f.open();
    assert!(kills >= 3, "{kills}");
    assert_eq!((all_lines(&store), store.size().unwrap().lines), (lines, 10_001));
    assert_eq!(found(&store, "number1000. number1001.")["claude:b"].seq, 999, "no saying was torn");
    assert_eq!(["claude:a", "claude:b"].map(|talk| found(&store, "go on")[talk].seq), [4800, 4800], "what was said again and again is there each time, wherever the recovery was cut");
    assert!(to_recover(&folder(&f.0)).is_empty());
}

#[test]
fn a_leave_to_write_is_held_for_one_transaction_and_the_store_can_be_written_while_it_is_waited_for() {
    let f = Folder::new("passes");
    let store = f.open();
    say(&store, "claude:a", &(0..9000).map(|n| line(n, n, true, &format!("number{n}."))).collect::<Vec<_>>());
    drop(store);
    let from = put_aside(&f);
    let store = f.open();
    let (held, mut asked) = (std::cell::Cell::new(false), 0);
    struct Pass<'a>(&'a std::cell::Cell<bool>);
    impl Drop for Pass<'_> {
        fn drop(&mut self) {
            self.0.set(false);
        }
    }
    let mut pass = || {
        assert!(!held.replace(true), "never two at once");
        asked += 1;
        store.add("codex:meanwhile", &Reached::default(), &[line(asked, asked, true, "a lock would hold this for ever")]).unwrap();
        Pass(&held)
    };
    assert_eq!(store.recover(&from, &mut pass).unwrap(), 1);
    say(&store, "claude:a", &(0..9000).map(|n| line(n, n, true, &format!("number{n}."))).collect::<Vec<_>>());
    assert!(store.settle("claude:a", &mut pass).unwrap());
    assert!(!held.get() && asked == 8, "three pieces and the mark, three pieces and what is left: {asked}");
}

/// The numbers of the pages of a file that hold what `mark` names.
fn pages_with(bytes: &[u8], mark: &[u8]) -> Vec<usize> {
    bytes.chunks(4096).enumerate().filter(|(_, page)| page.windows(mark.len()).any(|w| w == mark)).map(|(n, _)| n).collect()
}

#[test]
fn a_file_of_which_only_a_part_can_be_read_gives_that_part() {
    let f = Folder::new("part");
    let store = f.open();
    for n in 0..60 {
        let talk = format!("claude:{}", n % 6);
        say(&store, &talk, &(0..40).map(|k| line(n * 40 + k, n * 40 + k, true, &format!("number{}. {}", n * 40 + k, "w ".repeat(30)))).collect::<Vec<_>>());
    }
    let about = About { title: "a title".into(), at: 5, ..About::default() };
    (0..6).for_each(|n| assert!(store.tell(&format!("claude:{n}"), &about).unwrap()));
    drop(store);
    let whole = std::fs::read(folder(&f.0).join("said.sqlite")).unwrap();
    let numbers = |page: &[u8]| -> BTreeSet<i64> {
        page.windows(6).enumerate().filter(|(_, w)| *w == b"number").filter_map(|(at, _)| std::str::from_utf8(&page[at + 6..]).ok().or_else(|| std::str::from_utf8(&page[at + 6..at + 12]).ok())?.split('.').next()?.parse().ok()).collect()
    };
    let titled = pages_with(&whole, b"a title");
    assert_eq!(titled.len(), 1);
    let mut dice = Dice(52);
    type Ruin<'a> = Box<dyn Fn(&mut Vec<u8>, &mut Dice) + 'a>;
    let ruins: [(&str, Ruin); 5] = [
        ("the beginning", Box::new(|bytes, _| bytes[..4096].fill(0x5A))), // the page that names the tables
        ("the conversations", Box::new(|bytes, _| bytes[titled[0] * 4096..][..4096].fill(0))),
        ("the end", Box::new(|bytes, _| bytes.truncate(bytes.len() / 2 + 77))),
        ("some pages", Box::new(|bytes, dice| (0..12).for_each(|_| {
            let page = 1 + dice.roll(bytes.len() as u64 / 4096 - 1) as usize;
            if page != titled[0] {
                bytes[page * 4096..][..4096].iter_mut().for_each(|b| *b = dice.roll(256) as u8);
            }
        }))),
        ("every page above the rows", Box::new(|bytes, _| bytes.chunks_mut(4096).filter(|page| page[0] == 5 || page[0] == 2).for_each(|page| page.fill(0xFF)))),
    ];
    std::fs::remove_dir_all(folder(&f.0)).unwrap();
    for (name, ruin) in ruins {
        let mut bytes = whole.clone();
        ruin(&mut bytes, &mut dice);
        let from = f.0.join("said.damaged-7");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("said.sqlite"), &bytes).unwrap();
        let store = f.open();
        assert_eq!(to_recover(&folder(&f.0)), std::slice::from_ref(&from));
        // the leaves of the table that are as they were
        let want: BTreeSet<i64> = bytes.chunks_exact(4096).zip(whole.chunks(4096)).filter(|(now, was)| now == was && now[0] == 13).flat_map(|(page, _)| numbers(page)).collect();
        assert!(want.len() > 900, "{name}: {}", want.len());
        assert_eq!(store.recover(&from, || ()).unwrap(), 6, "{name}");
        let got: BTreeSet<i64> = all_lines(&store).into_iter().map(|(talk, text)| {
            let number: i64 = text[6..].split('.').next().unwrap().parse().unwrap();
            assert_eq!(talk, format!("claude:{}", number / 40 % 6), "{name}");
            number
        }).collect();
        assert_eq!(got, want, "{name}");
        let title = &store.known().unwrap()["claude:0"];
        assert!(if name == "the conversations" { title.title.is_empty() && title.at > 1000 } else { *title == about }, "{name}: {title:?}");
        drop(store);
        std::fs::remove_dir_all(folder(&f.0)).unwrap();
        std::fs::remove_dir_all(&from).unwrap();
    }
}

#[test]
fn what_is_in_the_log_only_is_taken_too_and_a_spoiled_part_of_the_log_takes_no_other_away() {
    let f = Folder::new("log");
    let store = f.open();
    say(&store, "claude:a", &[line(0, 0, true, "in the file")]);
    assert!(db::empty_the_log(&locked(&store.write)).unwrap());
    for n in 1..=9 {
        say(&store, "claude:a", &[line(n, n, true, &format!("logged{n}. {}", "z".repeat(9000)))]);
    }
    let copy = |name: &str, spoil: Option<usize>| {
        let from = f.0.join(name);
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("said.sqlite"), std::fs::read(folder(&f.0).join("said.sqlite")).unwrap()).unwrap();
        let mut log = std::fs::read(folder(&f.0).join("said.sqlite-wal")).unwrap();
        if let Some(at) = spoil {
            log[at] ^= 0x20;
        }
        std::fs::write(from.join("said.sqlite-wal"), log).unwrap();
        from
    };
    let log = std::fs::read(folder(&f.0).join("said.sqlite-wal")).unwrap();
    let middle = log.windows(3000).position(|w| w == [b'z'; 3000]).unwrap() + 1500; // in a page that has text of the first of them alone
    let (good, spoiled) = (copy("good", None), copy("spoiled", Some(middle)));
    for (from, whole) in [(good, true), (spoiled, false)] {
        let g = Folder::new("log-new");
        let new = g.open();
        assert_eq!(new.recover(&from, || ()).unwrap(), 1);
        assert_eq!(names(&new, "file"), ["claude:a"]);
        for n in 2..=9 {
            assert_eq!(found(&new, &format!("logged{n}."))["claude:a"].text.len(), 9009, "{n}");
        }
        let first = &found(&new, "logged1.")["claude:a"].text;
        assert_eq!((first.len(), first.bytes().filter(|letter| *letter == b'Z').count()), (9009, usize::from(!whole)), "one letter is another one, and no other is gone");
    }
}

#[test]
fn a_store_that_is_put_aside_is_kept_until_it_was_recovered_unless_there_are_more_than_four() {
    let f = Folder::new("many");
    let dir = folder(&f.0);
    let mut first = None;
    for n in 0..6 {
        say(&f.open(), &format!("claude:{n}"), &[line(0, 0, true, &format!("alpha{n}."))]);
        Store::put_aside(&dir).unwrap();
        let there = to_recover(&dir);
        assert_eq!(there.len(), 4.min(n + 1));
        assert!(there[0] == *first.get_or_insert(there[0].clone()), "the oldest is never given up for a newer one");
        assert!(there.is_sorted(), "the oldest first");
    }
    let store = f.open();
    let there = to_recover(&dir);
    for (n, from) in there.iter().enumerate() {
        assert_eq!(store.recover(from, || ()).unwrap(), 1);
        assert_eq!(to_recover(&dir), there[n + 1..], "a host that starts now goes on with the others");
    }
    assert_eq!(names(&store, "alpha"), ["claude:0", "claude:1", "claude:2", "claude:5"], "those in the middle went");
    assert_eq!(there.iter().map(|from| from.exists()).collect::<Vec<_>>(), [false, false, true, true]);
    drop(store);
    Store::put_aside(&dir).unwrap(); // the one that has what was taken from the others
    std::fs::write(put_aside_newest(&dir).join("said.sqlite"), "nothing can be read of it").unwrap();
    let store = f.open();
    let taken: usize = to_recover(&dir).iter().map(|from| store.recover(from, || ()).unwrap()).sum();
    assert_eq!((taken, names(&store, "alpha")), (2, vec!["claude:2".to_string(), "claude:5".to_string()]), "it is taken from them again");
}

/// The conversations of which a line can be read in the folders that were put aside, and how many these are.
fn kept_aside(f: &Folder) -> (BTreeSet<String>, usize) {
    let there: Vec<PathBuf> = std::fs::read_dir(&f.0).unwrap().flatten().map(|e| e.path()).filter(|path| path.to_string_lossy().contains(".damaged-")).collect();
    let names = there.iter().flat_map(|from| {
        let (talks, lines) = torn::Torn::open(from).unwrap().unwrap().all();
        lines.iter().map(|line| talks[&line.talk].handle.clone()).collect::<Vec<_>>()
    });
    (names.collect(), there.len())
}

#[test]
fn a_store_that_alone_has_what_was_in_a_removed_folder_is_never_the_one_that_goes() {
    let mut dice = Dice(5220261232);
    let mut met = (0, 0);
    for round in 0..10 {
        let f = Folder::new("holder");
        let dir = folder(&f.0);
        let mut said = BTreeSet::new();
        for host in 0..9 {
            let store = f.open();
            // in the first round the case that was met: four that wait, the next host is damaged after the first of them, and the one after it at once
            let most = if round > 0 { [0, 1, 2, 9][dice.roll(4) as usize] } else { [0, 0, 0, 0, 1, 0, 9, 9, 9][host] };
            for from in to_recover(&dir).iter().take(most) {
                store.recover(from, || ()).unwrap();
            }
            met.0 += usize::from(kept_aside(&f).1 == 2 && host > 2);
            say(&store, &format!("claude:{host}"), &[line(0, 0, true, "alpha")]);
            said.insert(format!("claude:{host}"));
            let before: BTreeSet<String> = kept_aside(&f).0.into_iter().chain(names(&store, "alpha")).collect();
            assert_eq!(before, said, "round {round}, host {host}");
            drop(store);
            Store::put_aside(&dir).unwrap();
            let (after, folders) = kept_aside(&f);
            assert!(folders <= 4, "round {round}, host {host}: {folders}");
            for gone in said.difference(&after) {
                assert_eq!(*gone, format!("claude:{}", host - 1), "round {round}: only what the one before the newest had alone may go with it");
                met.1 += 1;
            }
            said = after;
        }
    }
    assert!(met.0 > 5 && met.1 > 5, "{met:?}");
}

#[test]
fn a_store_of_which_nothing_can_be_read_pushes_no_other_out_and_the_units_go() {
    let f = Folder::new("blank");
    let dir = folder(&f.0);
    let store = f.open();
    say(&store, "claude:a", &(0..40).map(|n| line(n, n, true, &format!("alpha{n}. {}", "y ".repeat(4000)))).collect::<Vec<_>>());
    assert_eq!(tend_all(&store), 1);
    drop(store);
    let from = put_aside(&f);
    let files = |of: &Path| std::fs::read_dir(of).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect::<BTreeSet<_>>();
    assert!(files(&from).contains("said.sqlite") && files(&from).iter().all(|name| !name.starts_with("u.")), "{:?}", files(&from));
    for n in 0..7 {
        drop(f.open()); // it was just made, and is damaged before anything is taken into it
        if n % 3 == 1 {
            std::fs::write(dir.join("said.sqlite"), "no store ".repeat(1000)).unwrap();
        }
        Store::put_aside(&dir).unwrap();
        let there = to_recover(&dir);
        assert_eq!((there[0].clone(), there.len()), (from.clone(), 3.min(n + 2)), "and of the others two are kept");
    }
    let store = f.open();
    let taken: usize = to_recover(&dir).iter().map(|from| store.recover(from, || ()).unwrap()).sum();
    assert_eq!((taken, names(&store, "alpha7.")), (1, vec!["claude:a".to_string()]));
    assert!(to_recover(&dir).is_empty());
}

#[test]
fn a_store_is_not_called_recovered_when_the_one_it_was_taken_into_is_damaged_meanwhile() {
    let f = Folder::new("both");
    say(&f.open(), "claude:a", &[line(0, 0, true, "alpha")]);
    let from = put_aside(&f);
    let store = f.open();
    let damage = || drop(store.seen::<()>(Err(Error::Damaged))); // as another thread meets it
    assert_eq!(store.recover(&from, damage), Err(Error::Damaged));
    assert_eq!(to_recover(&folder(&f.0)), std::slice::from_ref(&from));
    drop(store);
    put_aside(&f);
    let store = f.open();
    assert_eq!(store.recover(&from, || ()).unwrap(), 1);
}

#[test]
fn a_page_of_the_file_is_read_when_its_newest_frame_in_the_log_is_spoiled() {
    let f = Folder::new("frame");
    let store = f.open();
    let long = "z".repeat(6000);
    for n in 0..12 {
        say(&store, "claude:a", &[line(n, n, true, &if n % 4 == 3 { format!("alpha{n}. {long}") } else { format!("alpha{n}.") })]);
    }
    let lines = all_lines(&store);
    locked(&store.write).query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(())).unwrap(); // all of it is in the file now, and the log is as it was
    let (file, log) = (std::fs::read(folder(&f.0).join("said.sqlite")).unwrap(), std::fs::read(folder(&f.0).join("said.sqlite-wal")).unwrap());
    let frames = (log.len() - 32) / 4120;
    assert!(frames > 24, "{frames}");
    for frame in 0..frames {
        let from = f.0.join("copy");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("said.sqlite"), &file).unwrap();
        let mut log = log.clone();
        log[32 + frame * 4120 + 24 + 4000] ^= 0x20;
        std::fs::write(from.join("said.sqlite-wal"), log).unwrap();
        let g = Folder::new("frame-new");
        let new = g.open();
        assert_eq!(new.recover(&from, || ()).unwrap(), 1);
        assert_eq!((all_lines(&new), new.size().unwrap().lines), (lines.clone(), 12), "frame {frame} of {frames}");
        std::fs::remove_dir_all(&from).unwrap();
    }
}

/// Does all the work there is on the units, and adds up the bytes of the files that were written.
fn tend_and_weigh(store: &Store, f: &Folder, there: &mut BTreeSet<String>) -> u64 {
    let mut bytes = 0;
    while store.tend().unwrap() {
        let units: BTreeMap<String, u64> = std::fs::read_dir(folder(&f.0)).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().to_string(), e.metadata().unwrap().len())).filter(|(name, _)| name.starts_with("u.")).collect();
        bytes += units.iter().filter(|(name, _)| !there.contains(*name)).map(|(_, bytes)| bytes).sum::<u64>();
        *there = units.into_keys().collect();
    }
    bytes
}

#[test]
fn a_store_that_is_filled_again_after_a_recovery_does_not_make_its_large_units_again_all_the_time() {
    let f = Folder::new("refill");
    let mut dice = Dice(5220261230);
    const WORDS: [&str; 8] = ["색인", "harbour", "검색", "lantern", "대화", "window", "keeper", "창"];
    const TALKS: usize = 48;
    let mut texts: Vec<Vec<String>> = (0..TALKS).map(|talk| (0..24).map(|n| {
        let words: Vec<&str> = (0..100).map(|_| WORDS[dice.roll(8) as usize]).collect();
        format!("only{talk}.{n}. {}", words.join(" "))
    }).collect()).collect();
    let told = |texts: &[String]| texts.iter().enumerate().map(|(n, text)| Told { seq: 0, person: n % 2 == 0, between: false, text: text.clone() }).collect::<Vec<_>>();
    let mut plain: Vec<Plain> = (0..TALKS).map(|_| Plain::default()).collect();
    let (store, mut there, mut first) = (f.open(), BTreeSet::new(), 0);
    for (n, said) in plain.iter_mut().enumerate() {
        said.say(&store, &format!("claude:{n:02}"), told(&texts[n]));
        first += tend_and_weigh(&store, &f, &mut there);
    }
    drop(store);
    let from = put_aside(&f);
    let store = f.open();
    assert_eq!(store.recover(&from, || ()).unwrap(), TALKS);
    there.clear();
    let again = tend_and_weigh(&store, &f, &mut there);
    assert!(again > 0 && store.size().unwrap().units == 1);
    plain.iter_mut().for_each(|said| said.aside.push(std::mem::take(&mut said.now)));

    let (mut left, mut second, mut kept) = ((0..TALKS).collect::<Vec<_>>(), 0, 0);
    while left.len() > 6 { // the records of six are gone
        let n = left.swap_remove(dice.roll(left.len() as u64) as usize);
        let talk = format!("claude:{n:02}");
        texts[n][5].push_str(" and more"); // so that something stays aside
        plain[n].say(&store, &talk, told(&texts[n]));
        assert!(store.settle(&talk, || ()).unwrap());
        let said = &mut plain[n];
        said.aside[0].retain(|old| !said.now.iter().any(|new| new.text == old.text));
        kept += said.aside[0].len();
        second += tend_and_weigh(&store, &f, &mut there);
        let (one, other) = (dice.roll(TALKS as u64), n);
        for query in [format!("only{one}."), format!("only{other}.5."), format!("only{one}.{}. 색", dice.roll(24)), "window 창".into()] {
            let terms = Terms::parse(&query).unwrap();
            let want: BTreeMap<String, String> = plain.iter().enumerate().filter_map(|(n, said)| Some((format!("claude:{n:02}"), said.newest(&terms, Sorts::ALL)?.2))).collect();
            let got: BTreeMap<String, String> = found(&store, &query).into_iter().map(|(talk, hit)| (talk, hit.text)).collect();
            assert_eq!(got, want, "{query}, {} are left", left.len());
        }
    }
    assert!(!store.tend().unwrap(), "and it comes to an end");
    assert_eq!((kept, store.size().unwrap().lines), (TALKS - 6, (TALKS * 24 + TALKS - 6) as u64));
    println!("units written: {first} for the first filling, {again} after the recovery, {second} for the second filling");
    assert!(second <= 3 * first, "{second} bytes of units were written, and {first} the first time");
}

#[test]
fn the_work_of_a_refill_grows_with_the_store_and_not_with_its_square() {
    let mut dice = Dice(5220261231);
    for mib in (1u64..60).chain([100, 500]) {
        // the units a recovery makes: sealed ones, and what is left
        let sizes: Vec<u64> = (0..).map(|n| (mib << 20).saturating_sub(n * SEALED).min(SEALED)).take_while(|bytes| *bytes > 0).collect();
        let read = units::read_in_a_refill(&sizes, 64 << 10, |sides| dice.roll(sides));
        assert!(read <= 10 * (mib << 20), "{mib} MiB: {:.2} times the text is read (the first filling: about four times)", read as f64 / (mib << 20) as f64);
    }
}

fn put_aside_newest(dir: &Path) -> PathBuf {
    to_recover(dir).pop().unwrap()
}

#[test]
fn the_answers_after_a_recovery_are_those_of_a_plain_scan() {
    let mut dice = Dice(5220261229);
    const WORDS: [&str; 6] = ["색인", "검색", "index", "대화", "창", "xyz"];
    let mut met = (0, 0);
    for round in 0..12 {
        let f = Folder::new("back-oracle");
        let mut plain: [BTreeMap<String, Plain>; 2] = Default::default();
        for (turn, plain) in plain.iter_mut().enumerate() {
            let store = f.open();
            for _ in 0..12 {
                let talk = format!("claude:{}", dice.roll(6));
                let told = (0..8).map(|_| {
                    let text: Vec<&str> = (0..1 + dice.roll(3)).map(|_| WORDS[dice.roll(6) as usize]).collect();
                    Told { seq: 0, person: dice.roll(2) == 0, between: dice.roll(3) == 0, text: text.join(["\n", " "][dice.roll(2) as usize]) }
                }).collect();
                let said = plain.entry(talk.clone()).or_default();
                if dice.roll(4) == 0 && store.reached(&talk).unwrap().is_some() {
                    store.set_aside(&talk).unwrap();
                    said.aside.push(std::mem::take(&mut said.now));
                }
                said.say(&store, &talk, told);
                if turn == 0 && dice.roll(3) == 0 {
                    said.about.sub = true;
                    store.tell(&talk, &said.about).unwrap();
                }
            }
            if turn == 0 {
                drop(store);
                put_aside(&f);
            }
        }
        let [old, mut now] = plain;
        let same = |a: &Told, b: &Told| (a.person, &a.text) == (b.person, &b.text);
        for (talk, old) in &old {
            let said = now.entry(talk.clone()).or_insert_with(|| Plain { about: old.about.clone(), ..Plain::default() });
            let (mut have, aside) = (said.now.clone(), said.aside.concat());
            let at_its_place = |told: &Told| aside.iter().any(|there| same(there, told) && there.seq == told.seq);
            let mut taken: Vec<Vec<Told>> = Vec::new();
            for row in std::iter::once(&old.now).chain(old.aside.iter().rev()) {
                // what is aside already has a saying once more only when it has it at that place, if it has it at a place of this row at all
                let is_aside = |told: &Told| aside.iter().any(|there| same(there, told)) && (at_its_place(told) || !row.iter().any(|other| same(other, told) && at_its_place(other)));
                taken.push(row.iter().filter(|told| !have.iter().any(|there| same(there, told)) && !is_aside(told)).cloned().collect());
                have.extend(row.iter().cloned());
            }
            met.0 += taken.iter().flatten().count();
            said.aside.extend(taken.into_iter().rev());
            said.aside.iter_mut().for_each(|aside| aside.retain(|told| !said.now.iter().any(|there| same(there, told)))); // it is settled too
        }
        let store = f.open();
        store.recover(&to_recover(&folder(&f.0))[0], || ()).unwrap();
        for query in ["색인", "인", "index 창", "xyz", "대화 검색", "검색 xyz index"] {
            let sorts = if dice.roll(2) == 0 { Sorts::ALL } else { Sorts { main: dice.roll(2) == 0, between: true, sub: dice.roll(2) == 0 } };
            let terms = Terms::parse(query).unwrap();
            let want: BTreeMap<String, (i64, Sort, String)> = now.iter().filter_map(|(talk, said)| Some((talk.clone(), said.newest(&terms, sorts)?))).collect();
            let got: BTreeMap<String, (i64, Sort, String)> = found_in(&store, query, sorts).into_iter().map(|(talk, hit)| (talk, (hit.seq, hit.sort, hit.text))).collect();
            assert_eq!(got, want, "round {round}, {query}, {sorts:?}");
            met.1 += want.len();
        }
        let lines: usize = now.values().flat_map(|said| said.now.iter().chain(said.aside.iter().flatten())).map(|told| told.text.split('\n').count()).sum();
        assert_eq!(store.size().unwrap().lines, lines as u64, "round {round}");
    }
    assert!(met.0 > 200 && met.1 > 100, "{met:?}");
}

#[test]
fn a_file_with_spoiled_bytes_anywhere_is_read_without_an_end_or_a_fall() {
    let f = Folder::new("bytes");
    let store = f.open();
    for n in 0..8 {
        say(&store, &format!("claude:{}", n % 3), &(0..6).map(|k| line(n * 6 + k, n * 6 + k, true, &format!("alpha {}", "대화 ".repeat((k * k * 90) as usize)))).collect::<Vec<_>>());
    }
    drop(store);
    let whole = std::fs::read(folder(&f.0).join("said.sqlite")).unwrap();
    std::fs::remove_dir_all(folder(&f.0)).unwrap();
    let (from, mut dice, mut most) = (f.0.join("ruin"), Dice(77), 0);
    std::fs::create_dir_all(&from).unwrap();
    for round in 0..150 {
        let mut bytes = whole.clone();
        for _ in 0..dice.roll(60) {
            // most of them where they hurt: in the heads of the pages and in the numbers before a row
            let page = dice.roll(bytes.len() as u64 / 4096) as usize * 4096;
            bytes[page + dice.roll(if round % 2 == 0 { 24 } else { 4096 }) as usize] = dice.roll(256) as u8;
        }
        std::fs::write(from.join("said.sqlite"), &bytes).unwrap();
        let (talks, lines) = torn::Torn::open(&from).unwrap().unwrap().all();
        let read = torn::Torn::open(&from).unwrap().unwrap();
        let texts = lines.iter().filter_map(|place| read.line(place)).inspect(|line| assert!(line.text.len() <= whole.len() * 3)).count();
        assert!(talks.len() <= 3 + 60 && texts <= 48 + 60, "round {round}");
        most = most.max(texts);
    }
    assert_eq!(most, 48, "sometimes all of it is there");
}
