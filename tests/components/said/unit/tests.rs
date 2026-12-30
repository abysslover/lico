use super::*;
use lico_search::bot_find::Terms;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("lico-said-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    pub fn open(&self) -> Store {
        Store::open(&folder(&self.0)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn line(seq: i64, saying: i64, person: bool, text: &str) -> Line {
    Line { seq, saying, at: 1000 + seq, person, between: false, text: text.into() }
}

pub fn say(store: &Store, talk: &str, lines: &[Line]) {
    let next = lines.last().map_or(0, |l| l.seq + 1);
    store.add(talk, &Reached { next, note: String::new() }, lines).unwrap();
}

pub fn soon() -> Instant {
    Instant::now() + Duration::from_secs(20)
}

/// The conversations in which a saying holds the words, with the newest such saying.
pub fn found(store: &Store, query: &str) -> BTreeMap<String, Hit> {
    found_in(store, query, Sorts::ALL)
}

pub fn found_in(store: &Store, query: &str, sorts: Sorts) -> BTreeMap<String, Hit> {
    let found = store.find(&Terms::parse(query).unwrap(), sorts, soon()).unwrap();
    assert!(found.whole, "{query}");
    found.hits.into_iter().collect()
}

pub fn names(store: &Store, query: &str) -> Vec<String> {
    found(store, query).into_keys().collect()
}

pub fn tend_all(store: &Store) -> usize {
    (0..).take_while(|_| store.tend().unwrap()).count()
}

/// Numbers that look random and are the same in every run.
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

#[test]
fn a_line_is_found_as_soon_as_it_is_written_also_by_one_or_two_korean_letters_and_inside_a_word() {
    let f = Folder::new("at-once");
    let store = f.open();
    say(&store, "lico:a", &[line(0, 0, true, "세션 이름이 왜 두 개인가"), line(1, 1, false, "The Reviewer made a second ONE")]);
    for query in ["세션", "름", "이름이", "reviewer", "eview", "second one", "두 왜"] {
        assert_eq!(names(&store, query), ["lico:a"], "{query}");
    }
    assert!(names(&store, "세션 reviewer").is_empty(), "the words have to be in one saying");
    let hit = &found(&store, "second")["lico:a"];
    assert_eq!((hit.seq, hit.at, hit.person, hit.text.as_str()), (1, 1001, false, "The Reviewer made a second ONE"));
}

#[test]
fn the_lines_of_one_saying_are_judged_together_and_the_newest_saying_is_shown() {
    let f = Folder::new("saying");
    let store = f.open();
    say(&store, "lico:a", &[line(0, 0, false, "alpha"), line(1, 0, false, "beta"), line(2, 1, true, "alpha beta again"), line(3, 2, false, "alpha")]);
    say(&store, "lico:b", &[line(0, 0, false, "alpha"), line(1, 1, true, "beta")]);
    let hits = found(&store, "alpha beta");
    assert_eq!(hits.keys().collect::<Vec<_>>(), ["lico:a"]);
    assert_eq!(hits["lico:a"].seq, 2);
    assert_eq!(found(&store, "beta alpha")["lico:a"].text, "alpha beta again");
}

/// A conversation as a plain scan knows it.
#[derive(Default)]
pub struct Plain {
    pub about: About,
    pub now: Vec<Told>,
    /// What it had before, the oldest first.
    pub aside: Vec<Vec<Told>>,
}

#[derive(Clone)]
pub struct Told {
    pub seq: i64,
    pub person: bool,
    pub between: bool,
    pub text: String,
}

impl Plain {
    pub fn newest(&self, terms: &Terms, sorts: Sorts) -> Option<(i64, Sort, String)> {
        let sort = |told: &Told| if self.about.sub { Sort::Sub } else if told.between { Sort::Between } else { Sort::Main };
        let all = self.now.iter().rev().chain(self.aside.iter().rev().flat_map(|aside| aside.iter().rev()));
        all.filter(|told| sorts.has(sort(told)) && terms.in_all(&told.text)).map(|told| (told.seq, sort(told), told.text.clone())).next()
    }

    /// Says `told` in the store and here: each text is a saying, each line of it a line.
    pub fn say(&mut self, store: &Store, talk: &str, told: Vec<Told>) {
        let (mut lines, mut next) = (Vec::new(), self.now.last().map_or(0, |t| t.seq + 10));
        for mut told in told {
            told.seq = next;
            lines.extend(told.text.split('\n').map(|text| Line { between: told.between, ..line(next, next, told.person, text) }));
            next += 10;
            self.now.push(told);
        }
        store.add(talk, &Reached { next, note: "n".into() }, &lines).unwrap();
    }
}

#[test]
fn the_units_and_the_tail_find_what_a_plain_scan_finds_while_lines_come_and_conversations_go_or_are_read_anew() {
    let f = Folder::new("oracle");
    let mut store = f.open();
    let mut dice = Dice(20261229);
    const WORDS: [&str; 12] = ["색인", "검색", "세션", "이름", "fm", "index", "Update", "대화", "창", "가나다", "xyz", "인색"];
    let mut plain: BTreeMap<String, Plain> = BTreeMap::new();
    let (mut units, mut removed, mut from_aside, mut sorts_met) = (0, 0, 0, std::collections::BTreeSet::new());
    for round in 0..90 {
        let talk = format!("lico:{}", dice.roll(7));
        let mut told = Vec::new();
        for n in 0..30 {
            let mut text = String::new();
            for _ in 0..dice.roll(4) {
                text.push_str(WORDS[dice.roll(12) as usize]);
                text.push_str(["", " ", "\u{0}", "-", "\n"][dice.roll(5) as usize]);
            }
            text.push_str(&"filler ".repeat(dice.roll(3) as usize));
            if n % 2 == 0 {
                text.push_str(&format!("only{round}.{n}.")); // words that stand in one saying, wherever it is by now
            }
            told.push(Told { seq: 0, person: dice.roll(2) == 0, between: dice.roll(3) == 0, text });
        }
        told.push(Told { seq: 0, person: false, between: false, text: "padding ".repeat(1300) }); // so that there are units
        plain.entry(talk.clone()).or_default().say(&store, &talk, told);
        if round % 5 == 4 { // the record is another one: some of what was said stands in it again, some is changed, some is missing
            let talk = format!("lico:{}", dice.roll(7));
            store.set_aside(&talk).unwrap();
            match plain.get_mut(&talk) {
                None => assert_eq!(store.reached(&talk).unwrap(), None),
                Some(said) => {
                    assert_eq!(store.reached(&talk).unwrap(), Some(Reached::default()));
                    let old = std::mem::take(&mut said.now);
                    let again = old.iter().filter(|_| dice.roll(4) > 0).cloned().collect::<Vec<_>>();
                    said.aside.extend((!old.is_empty()).then_some(old));
                    let again = again.into_iter().map(|told| if dice.roll(9) == 0 { Told { person: !told.person, ..told } } else { told }).collect();
                    said.say(&store, &talk, again);
                }
            }
        }
        if round % 3 == 2 {
            let talk = format!("lico:{}", dice.roll(7));
            let mut fewer = false;
            if let Some(said) = plain.get_mut(&talk) {
                for aside in &mut said.aside {
                    let before = aside.len();
                    aside.retain(|old| !said.now.iter().any(|new| new.person == old.person && new.text == old.text));
                    fewer |= aside.len() < before;
                }
                said.aside.retain(|aside| !aside.is_empty());
            }
            assert_eq!(store.settle(&talk, || ()).unwrap(), fewer);
            assert!(!store.settle(&talk, || ()).unwrap(), "all of it was done");
            removed += usize::from(fewer);
        }
        if round % 4 == 3 {
            let talk = format!("lico:{}", dice.roll(7));
            let about = About { sub: dice.roll(3) == 0, parent: "lico:0".into(), title: format!("title {round}"), folder: "a folder".into(), at: round, gone: dice.roll(2) == 0, begun: dice.roll(2) == 0 };
            assert_eq!(store.tell(&talk, &about).unwrap(), plain.contains_key(&talk));
            plain.entry(talk.clone()).and_modify(|said| said.about = about);
        }
        if round % 19 == 18 {
            let gone = format!("lico:{}", dice.roll(7));
            assert_eq!(store.forget(&gone).unwrap(), plain.remove(&gone).is_some());
        }
        if round % 4 == 1 {
            tend_all(&store);
            units = units.max(store.size().unwrap().units);
        }
        if round % 13 == 12 {
            drop(store);
            store = f.open();
        }
        let rare = [(); 6].map(|()| format!("only{}.{}.", dice.roll(round as u64 + 1), dice.roll(15) * 2));
        for query in ["색인", "인", "fm index", "update", "검색세션", "창 xyz 이름", "없는말", "대화-", "filler"].into_iter().chain(rare.iter().map(String::as_str)) {
            let terms = Terms::parse(query).unwrap();
            let sorts = if dice.roll(3) == 0 { Sorts::ALL } else { Sorts { main: dice.roll(2) == 0, between: dice.roll(2) == 0, sub: dice.roll(2) == 0 } };
            let want: BTreeMap<String, (i64, Sort, String)> = plain.iter().filter_map(|(talk, said)| Some((talk.clone(), said.newest(&terms, sorts)?))).collect();
            let got: BTreeMap<String, (i64, Sort, String)> = found_in(&store, query, sorts).into_iter().map(|(talk, hit)| (talk, (hit.seq, hit.sort, hit.text))).collect();
            assert_eq!(got, want, "round {round}, {query}, {sorts:?}");
            from_aside += want.iter().filter(|(talk, (_, _, text))| !plain[*talk].now.iter().any(|told| told.text == *text)).count();
            sorts_met.extend(want.values().map(|(_, sort, _)| *sort));
        }
        let known: BTreeMap<String, About> = store.known().unwrap().into_iter().collect();
        assert_eq!(known, plain.iter().map(|(talk, said)| (talk.clone(), said.about.clone())).collect());
        let lines: usize = plain.values().flat_map(|said| said.now.iter().chain(said.aside.iter().flatten())).map(|told| told.text.split('\n').count()).sum();
        let size = store.size().unwrap();
        assert_eq!((size.talks, size.lines), (plain.len() as u64, lines as u64), "round {round}");
    }
    assert!(units >= 1 && removed > 5 && from_aside > 30 && sorts_met.len() == 3, "all of it was tried: {units} {removed} {from_aside} {sorts_met:?}");
}

#[test]
fn a_full_tail_becomes_a_unit_and_small_units_are_merged() {
    let f = Folder::new("merge");
    let store = f.open();
    let long = "word ".repeat(2000);
    let mut most = 0;
    for n in 0..260 {
        say(&store, "lico:a", &[line(n, n, false, &format!("{long} number{n}."))]);
        if store.tail() >= TAIL {
            tend_all(&store);
        }
        most = most.max(store.size().unwrap().units);
    }
    assert!((2..=9).contains(&most), "{most} units");
    assert!(store.tail() < TAIL);
    for n in [0, 13, 131, 259] {
        assert_eq!(found(&store, &format!("number{n}."))["lico:a"].seq, n);
    }
    assert_eq!(found(&store, "word")["lico:a"].seq, 259, "a word that is everywhere gives the newest saying");
    let files = std::fs::read_dir(folder(&f.0)).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("u.")).count();
    assert_eq!(files, store.size().unwrap().units, "the files of merged units are gone");
}

#[test]
fn what_was_forgotten_is_found_no_more_and_leaves_every_file() {
    let f = Folder::new("forget");
    let store = f.open();
    let filler = "ordinary words of a day ".repeat(400);
    say(&store, "lico:keep", &(0..40).map(|n| line(n, n, false, &filler)).collect::<Vec<_>>());
    say(&store, "lico:gone", &[line(0, 0, true, "canaryinthemine")]);
    tend_all(&store);
    let held = |what: &str| std::fs::read_dir(folder(&f.0)).unwrap().flatten().any(|e| {
        let bytes = std::fs::read(e.path()).unwrap();
        bytes.windows(what.len()).any(|w| w == what.as_bytes())
    });
    assert!(held("canaryinthemine"));
    let counted = |store: &Store| store.units().iter().map(|u| u.fm.as_ref().unwrap().count(b"canaryinthemine")).sum::<usize>();
    assert_eq!(counted(&store), 1);
    assert!(store.forget("lico:gone").unwrap());
    assert!(names(&store, "canaryinthemine").is_empty());
    assert_eq!(names(&store, "ordinary"), ["lico:keep"]);
    assert!(!held("canaryinthemine"), "no page of the file or of its log holds it");
    assert_eq!(tend_all(&store), 1);
    assert_eq!(counted(&store), 0, "the unit was made again without it");
    assert!(!store.forget("lico:gone").unwrap());
    say(&store, "lico:gone", &[line(0, 0, true, "back again")]);
    assert_eq!(names(&store, "back"), ["lico:gone"]);
}

/// Reads the conversation `talk` anew, all of it, and settles it.
fn read_anew(store: &Store, talk: &str, lines: &[Line]) {
    store.set_aside(talk).unwrap();
    say(store, talk, lines);
    assert!(store.settle(talk, || ()).unwrap());
}

/// Whether a file of the store holds the words, or a unit does.
fn is_on_the_disk(store: &Store, f: &Folder, word: &str) -> bool {
    std::fs::read_dir(folder(&f.0)).unwrap().flatten().any(|e| std::fs::read(e.path()).unwrap().windows(word.len()).any(|w| w == word.as_bytes()))
        || store.units().iter().any(|u| u.fm.as_ref().unwrap().count(word.as_bytes()) > 0)
}

#[test]
fn a_unit_of_which_settle_took_little_stays_as_it_is_until_a_good_part_is_gone_or_somebody_is_forgotten() {
    let f = Folder::new("worn");
    let mut store = f.open();
    let lines = |talk: &str| (0..if talk == "owl" { 1 } else { 10 }).map(|n| line(n, n, false, &format!("{talk}{n}. {}", "y ".repeat(4000)))).collect::<Vec<_>>();
    let talks = ["ant", "bee", "cow", "doe", "eel", "fox", "gnu", "hen", "owl"];
    talks.iter().for_each(|talk| say(&store, talk, &lines(talk)));
    assert_eq!((tend_all(&store), tend_all(&store)), (1, 0));
    let first = |store: &Store| store.units()[0].id;
    let unit = first(&store);
    ["ant", "bee"].iter().for_each(|talk| read_anew(&store, talk, &lines(talk)));
    assert_eq!((store.tend().unwrap(), first(&store)), (false, unit), "a quarter is gone");
    drop(store);
    store = f.open();
    read_anew(&store, "cow", &lines("cow")); // more than a third, counted over the end of a host
    assert!(tend_all(&store) == 1 && first(&store) != unit);
    assert_eq!(names(&store, "bee7."), ["bee"]);

    // the tail first: a search has to read it
    ["doe", "eel"].iter().for_each(|talk| read_anew(&store, talk, &lines(talk)));
    let unit = first(&store);
    assert!(store.tail() >= TAIL && store.tend().unwrap());
    assert_eq!((store.tail(), first(&store), store.size().unwrap().units), (0, unit, 2));
    assert_eq!(tend_all(&store), 1);
    assert_ne!(first(&store), unit);

    // what settle took out is still in the index: a deletion takes it from there
    read_anew(&store, "owl", &lines("owl"));
    assert!(!store.tend().unwrap() && store.forget("owl").unwrap());
    assert!(is_on_the_disk(&store, &f, "owl0."));
    assert_eq!(tend_all(&store), 1, "the one unit that had it");
    assert!(!is_on_the_disk(&store, &f, "owl0."));

    // nothing is left of it
    ["fox", "gnu", "hen"].iter().for_each(|talk| read_anew(&store, talk, &lines(talk)));
    let unit = first(&store);
    tend_all(&store);
    assert!(store.units().iter().all(|u| u.id != unit) && store.units()[0].first > 80, "a unit without a line goes");
    talks.iter().filter(|talk| **talk != "owl").for_each(|talk| assert_eq!(names(&store, &format!("{talk}3.")), [*talk]));
}

#[test]
fn a_unit_out_of_which_lines_are_taken_while_it_is_made_is_made_again_for_a_deletion_only() {
    for forgets in [false, true] {
        let f = Folder::new("meanwhile");
        let store = f.open();
        let lines = |talk: &str| (0..40).map(|n| line(n, n, false, &format!("{talk}{n}. {}", "y ".repeat(4000)))).collect::<Vec<_>>();
        ["ant", "bee", "cow"].iter().for_each(|talk| say(&store, talk, &lines(talk)));
        store.set_aside("bee").unwrap();
        tend_all(&store);
        say(&store, "bee", &lines("bee")[..5]);
        let other = f.open(); // the host before this one, which still works
        let units = || std::fs::read_dir(folder(&f.0)).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".fm")).count();
        assert!(store.forget("ant").unwrap() && units() == 1);
        std::thread::scope(|scope| {
            let held = locked(&store.write);
            let tending = scope.spawn(|| store.tend().unwrap());
            while units() == 1 { // until it is written and waits for its place in the database
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(other.settle("bee", || ()).unwrap());
            if forgets {
                assert!(other.forget("bee").unwrap());
            }
            drop(held);
            assert!(tending.join().unwrap());
        });
        assert_eq!(tend_all(&store), usize::from(forgets), "forgotten: {forgets}");
        assert_eq!(is_on_the_disk(&store, &f, "bee3."), !forgets);
        assert_eq!(names(&store, "ant3.").len() + names(&store, "cow3.").len(), 1);
    }
}

#[test]
fn how_far_a_conversation_was_read_is_kept_with_its_lines() {
    let f = Folder::new("reached");
    let store = f.open();
    assert_eq!(store.reached("lico:a").unwrap(), None);
    let at = Reached { next: 7, note: "p 3".into() };
    store.add("lico:a", &at, &[line(6, 3, true, "hello")]).unwrap();
    store.add("lico:b", &Reached { next: 2, note: String::new() }, &[]).unwrap();
    drop(store);
    let store = f.open();
    assert_eq!(store.reached("lico:a").unwrap(), Some(at));
    assert_eq!(store.size().unwrap(), Size { talks: 2, lines: 1, units: 0, tail: 5 });
}

#[test]
fn a_unit_that_cannot_be_used_is_made_again_and_nothing_is_missed_meanwhile() {
    let f = Folder::new("spoiled");
    let store = f.open();
    say(&store, "lico:a", &(0..40).map(|n| line(n, n, false, &format!("item{n}. {}", "x ".repeat(4000)))).collect::<Vec<_>>());
    assert_eq!(tend_all(&store), 1);
    drop(store);
    let unit = std::fs::read_dir(folder(&f.0)).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("u.")).unwrap().path();
    let mut bytes = std::fs::read(&unit).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    std::fs::write(&unit, bytes).unwrap();
    std::fs::write(folder(&f.0).join("u.left.fm.part"), "half").unwrap();
    let store = f.open();
    assert!(!folder(&f.0).join("u.left.fm.part").exists(), "what a build left half made is removed");
    assert!(store.units()[0].fm.is_none());
    assert_eq!(found(&store, "item7.")["lico:a"].seq, 7);
    assert_eq!(tend_all(&store), 1);
    assert!(store.units()[0].fm.is_some());
    assert_eq!(found(&store, "item7.")["lico:a"].seq, 7);
}

#[test]
fn a_search_whose_time_is_up_says_so() {
    let f = Folder::new("time");
    let store = f.open();
    say(&store, "lico:a", &[line(0, 0, true, "hello")]);
    let terms = Terms::parse("hello").unwrap();
    assert_eq!(store.find(&terms, Sorts::ALL, Instant::now()).unwrap(), Found::default(), "nothing was looked at, and that is no answer about any conversation");
    assert!(store.find(&terms, Sorts::ALL, soon()).unwrap().whole);
    say(&store, "lico:b", &(0..40).map(|n| line(n, n, false, &"z ".repeat(4000))).collect::<Vec<_>>());
    assert_eq!(tend_all(&store), 1);
    assert!(!store.find(&terms, Sorts::ALL, Instant::now()).unwrap().whole);
}

#[test]
fn the_files_are_the_owners_alone_and_a_damaged_store_is_put_aside_not_deleted() {
    let f = Folder::new("private");
    let store = f.open();
    say(&store, "lico:a", &(0..40).map(|n| line(n, n, false, &"y ".repeat(4000))).collect::<Vec<_>>());
    tend_all(&store);
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder(&f.0)), 0o700);
    let files: Vec<_> = std::fs::read_dir(folder(&f.0)).unwrap().flatten().map(|e| e.path()).collect();
    assert!(files.len() >= 2);
    for file in files {
        assert_eq!(mode(&file), 0o600, "{file:?}");
    }
    drop(store);
    for name in ["said.sqlite", "said.sqlite-wal"] {
        std::fs::write(folder(&f.0).join(name), "this is no database, whatever its name says of it. ".repeat(40)).unwrap();
    }
    assert_eq!(Store::open(&folder(&f.0)).err(), Some(Error::Damaged));
    let damaged = || {
        let mut there: Vec<u64> = std::fs::read_dir(&f.0).unwrap().flatten().filter_map(|e| e.file_name().to_str()?.strip_prefix("said.damaged-")?.parse().ok()).collect();
        there.sort_unstable();
        there
    };
    Store::put_aside(&folder(&f.0)).unwrap();
    let first = damaged();
    assert_eq!(first.len(), 1);
    let kept = f.0.join(format!("said.damaged-{}", first[0]));
    assert!(std::fs::read(kept.join("said.sqlite")).unwrap().starts_with(b"this is no database"), "all of it is kept");
    assert_eq!(mode(&kept), 0o700);
    Store::put_aside(&folder(&f.0)).unwrap();
    assert_eq!(damaged(), first, "there is no store, and nothing happens");
    for round in 0..3 { // within one second: none is overwritten, and the newest two stay once all was taken from them
        let store = f.open();
        assert_eq!(store.size().unwrap(), Size::default());
        let taken: usize = to_recover(&folder(&f.0)).iter().map(|from| store.recover(from, || ()).unwrap()).sum();
        assert_eq!(taken, round, "nothing can be read of the first, and that is no failure");
        assert!(to_recover(&folder(&f.0)).is_empty() && damaged().len() <= 2);
        say(&store, &format!("lico:{round}"), &[line(0, 0, true, "something")]); // (one without a line does not count)
        drop(store);
        let before = damaged();
        Store::put_aside(&folder(&f.0)).unwrap();
        let after = damaged();
        assert_eq!(after[..after.len() - 1], before);
        assert!(after[after.len() - 1] > *before.last().unwrap());
        assert_eq!(to_recover(&folder(&f.0)).len(), after.len(), "what was taken from the others went with the store that was put aside now");
    }
    std::fs::create_dir_all(f.0.join("said.damaged-notes")).unwrap(); // not ours
    let later = f.0.join(format!("said.damaged-{}", u64::from(u32::MAX))); // the clock was set back since
    std::fs::create_dir_all(later.join("full")).unwrap();
    say(&f.open(), "lico:a", &[line(0, 0, true, "something")]);
    Store::put_aside(&folder(&f.0)).unwrap();
    assert_eq!(damaged()[3..], [u64::from(u32::MAX), u64::from(u32::MAX) + 1], "the one that was put aside now counts as the newest");
    assert!(later.join("full").exists() && f.0.join("said.damaged-notes").exists());
    assert_eq!(f.open().size().unwrap(), Size::default());
    assert_eq!(damaged().len(), 5, "an open leaves them alone, and four are kept as long as they were not recovered, beside the one that has no line");
}

#[test]
fn a_saying_that_begins_in_one_unit_and_ends_in_the_next_is_found() {
    let f = Folder::new("across");
    let store = f.open();
    let much = |n: i64, saying: i64, text: &str| line(n, saying, false, &format!("{text} {}", "x ".repeat(4000)));
    say(&store, "lico:a", &(0..40).map(|n| much(n, 0, if n == 3 { "alpha" } else { "alpha beta gamma" })).map(|mut l| { l.saying = l.seq; l }).collect::<Vec<_>>());
    assert_eq!(tend_all(&store), 1);
    say(&store, "lico:b", &(0..40).map(|n| much(n, 0, if n == 39 { "onlyhere" } else { "-" })).collect::<Vec<_>>());
    assert_eq!(tend_all(&store), 1);
    say(&store, "lico:b", &(40..80).map(|n| much(n, 0, if n == 40 { "andthere" } else { "-" })).collect::<Vec<_>>());
    assert_eq!(tend_all(&store), 1);
    say(&store, "lico:b", &[line(80, 0, false, "inthetail")]);
    for query in ["onlyhere andthere", "andthere onlyhere", "inthetail onlyhere", "andthere inthetail"] {
        assert_eq!(names(&store, query), ["lico:b"], "{query}");
    }
}

#[test]
fn a_word_in_very_many_lines_is_found_in_every_conversation_that_has_it() {
    let f = Folder::new("common");
    let store = f.open();
    say(&store, "lico:old", &[line(0, 0, true, "the common word, said once")]);
    say(&store, "lico:none", &[line(0, 0, true, "nothing of it")]);
    say(&store, "lico:much", &(0..20_000).map(|n| line(n, n, false, "a common line of a common day")).collect::<Vec<_>>());
    tend_all(&store);
    assert!(store.units()[0].fm.as_ref().unwrap().count(b"common") > 16_384);
    let hits = found(&store, "common");
    assert_eq!((hits.len(), hits["lico:old"].seq, hits["lico:much"].seq), (2, 0, 19_999));
    assert_eq!(names(&store, "common once"), ["lico:old"]);
}

#[test]
fn a_reader_that_holds_the_log_back_does_not_keep_forgotten_words_there_for_good() {
    let f = Folder::new("held");
    let store = f.open();
    say(&store, "lico:keep", &[line(0, 0, true, "stays")]);
    say(&store, "lico:gone", &[line(0, 0, true, "canaryinthemine")]);
    let reader = db::open(&folder(&f.0).join(db::FILE)).unwrap();
    reader.execute_batch("BEGIN; SELECT * FROM line;").unwrap();
    locked(&store.write).busy_timeout(Duration::from_millis(50)).unwrap();
    assert!(store.forget("lico:gone").unwrap(), "it is forgotten all the same");
    assert!(names(&store, "canaryinthemine").is_empty());
    let held = || std::fs::read_dir(folder(&f.0)).unwrap().flatten().any(|e| std::fs::read(e.path()).unwrap().windows(15).any(|w| w == b"canaryinthemine"));
    assert!(held());
    assert!(store.tend().unwrap(), "there is something to do as long as the log is not empty");
    reader.execute_batch("COMMIT").unwrap();
    tend_all(&store);
    assert!(!held());
}

#[test]
fn many_conversations_side_by_side_leave_nothing_when_two_of_them_are_forgotten() {
    let f = Folder::new("interleaved");
    let store = f.open();
    let mut next = [0i64; 6];
    for round in 0..60 {
        for (n, next) in next.iter_mut().enumerate() {
            let lines: Vec<Line> = (0..5).map(|i| line(*next + i, *next + i, true, &format!("canary{n}. {}", "w".repeat((round * 37 + n * 11) % 900)))).collect();
            store.add(&format!("lico:{n}"), &Reached { next: *next + 5, note: String::new() }, &lines).unwrap();
            *next += 5;
        }
    }
    tend_all(&store);
    for n in [2, 4] {
        assert!(store.forget(&format!("lico:{n}")).unwrap());
        tend_all(&store);
        let word = format!("canary{n}.");
        let left: Vec<_> = std::fs::read_dir(folder(&f.0)).unwrap().flatten().filter(|e| std::fs::read(e.path()).unwrap().windows(word.len()).any(|w| w == word.as_bytes())).map(|e| e.file_name()).collect();
        assert!(left.is_empty(), "{word} is still in {left:?}");
    }
    assert_eq!(names(&store, "canary"), ["lico:0", "lico:1", "lico:3", "lico:5"]);
}

#[test]
fn small_units_before_a_large_one_are_merged_and_no_merge_makes_too_large_a_one() {
    let unit = |id: i64, bytes: u64| Arc::new(units::Unit::of_size(id, bytes));
    let next = |sizes: &[u64]| units::next_ids(&sizes.iter().enumerate().map(|(n, mib)| unit(n as i64, *mib << 18)).collect::<Vec<_>>());
    assert_eq!(next(&[80, 1, 1, 1, 1, 1, 1, 1]), None, "seven small ones wait");
    assert_eq!(next(&[1, 1, 1, 1, 1, 1, 1, 1, 80]), Some((0..8).collect()), "also in front of a large one");
    assert_eq!(next(&[40, 1]), None, "a large one is not made again for each small one");
    assert_eq!(next(&[40, 41]), Some(vec![0, 1]), "two that make a full one");
    assert_eq!(next(&[79, 79, 79]), Some(vec![0, 1]), "and no more than that");
    assert_eq!(next(&[80, 160, 128]), None, "full ones are never touched");
}

#[test]
fn damage_that_is_met_while_the_store_is_used_is_remembered() {
    let f = Folder::new("met");
    let store = f.open();
    say(&store, "lico:a", &[line(0, 0, true, "hello")]);
    assert!(!store.is_damaged());
    locked(&store.write).execute("UPDATE line SET text = CAST(x'68656C6C6FFF' AS TEXT)", []).unwrap(); // no UTF-8
    assert_eq!(store.find(&Terms::parse("hello").unwrap(), Sorts::ALL, soon()), Err(Error::Damaged));
    assert!(store.is_damaged());
    drop(store);
    assert_eq!(Store::open(&folder(&f.0)).err(), Some(Error::Damaged), "the next start knows it too");
}

#[test]
fn a_saying_has_the_sort_of_its_conversation_or_of_its_turn_and_a_search_asks_for_some() {
    let f = Folder::new("sorts");
    let store = f.open();
    let two = |text: &str| [line(0, 0, true, text), Line { between: true, ..line(1, 1, true, text) }];
    say(&store, "lico:a", &two("lantern"));
    say(&store, "lico:sub", &two("lantern"));
    assert!(store.tell("lico:sub", &About { sub: true, parent: "lico:a".into(), ..About::default() }).unwrap());
    let none = Sorts { main: false, between: false, sub: false };
    let met = |sorts: Sorts| found_in(&store, "lantern", sorts).into_iter().map(|(talk, hit)| (talk, hit.seq, hit.sort)).collect::<Vec<_>>();
    let hit = |talk: &str, seq: i64, sort: Sort| (talk.to_string(), seq, sort);
    assert_eq!(met(Sorts::default()), [hit("lico:a", 1, Sort::Between), hit("lico:sub", 1, Sort::Sub)]);
    assert_eq!(met(Sorts { main: true, ..none }), [hit("lico:a", 0, Sort::Main)], "the newest of the sorts asked for");
    assert_eq!(met(Sorts { between: true, ..none }), [hit("lico:a", 1, Sort::Between)]);
    assert_eq!(met(Sorts { sub: true, ..none }), [hit("lico:sub", 1, Sort::Sub)]);
    assert!(met(none).is_empty());
}

#[test]
fn the_text_of_a_conversation_that_is_left_out_is_not_looked_at() {
    let f = Folder::new("left-out");
    let store = f.open();
    let much = |text: &str| (0..9000).map(|n| line(n, n, true, &format!("{text} number{n}. of many words"))).collect::<Vec<_>>();
    say(&store, "lico:a", &much("lantern"));
    say(&store, "lico:sub", &much("lantern"));
    store.tell("lico:sub", &About { sub: true, ..About::default() }).unwrap();
    let spoil = |store: &Store| locked(&store.write).execute("UPDATE line SET text = CAST(x'6C616E7465726EFF' AS TEXT) WHERE talk = 2", []).unwrap(); // no UTF-8: whoever reads it says so
    let main = Sorts { sub: false, ..Sorts::ALL };
    tend_all(&store);
    assert_eq!(store.size().unwrap().units, 1);
    spoil(&store);
    for query in ["lantern", "number77."] { // read line by line because it is so common, and named by the index
        assert_eq!(found_in(&store, query, main).into_keys().collect::<Vec<_>>(), ["lico:a"], "{query}");
    }
    say(&store, "lico:sub", &[line(9000, 9000, true, "lantern")]);
    spoil(&store);
    assert_eq!(found_in(&store, "lantern", main).into_keys().collect::<Vec<_>>(), ["lico:a"], "in the tail");
    assert_eq!(store.find(&Terms::parse("lantern").unwrap(), Sorts::ALL, soon()), Err(Error::Damaged));
}

#[test]
fn what_a_conversation_is_is_kept_and_written_only_when_it_changes() {
    let f = Folder::new("about");
    let store = f.open();
    let about = About { sub: true, parent: "claude:p".into(), title: "등대".into(), folder: "a folder".into(), at: 77, gone: false, begun: true };
    assert!(!store.tell("lico:a", &about).unwrap(), "it is not known, and is not made by this");
    assert!(store.known().unwrap().is_empty());
    say(&store, "lico:a", &[line(0, 0, true, "hello")]);
    assert_eq!(store.known().unwrap()["lico:a"], About::default());
    let changes = || locked(&store.write).query_row("SELECT total_changes()", [], |r| r.get::<_, i64>(0)).unwrap();
    assert!(store.tell("lico:a", &about).unwrap());
    let before = changes();
    assert!(store.tell("lico:a", &about).unwrap());
    assert_eq!(changes(), before);
    say(&store, "lico:a", &[line(1, 1, true, "more")]);
    store.set_aside("lico:a").unwrap();
    assert_eq!(store.known().unwrap(), HashMap::from([("lico:a".to_string(), about.clone())]));
    let gone = About { gone: true, sub: false, ..about };
    assert!(store.tell("lico:a", &gone).unwrap());
    assert_eq!(found(&store, "hello")["lico:a"].sort, Sort::Main, "also of what is aside");
    drop(store);
    assert_eq!(f.open().known().unwrap()["lico:a"], gone);
}

#[test]
fn a_store_that_was_there_with_wider_modes_is_closed_to_others() {
    let f = Folder::new("modes");
    let store = f.open();
    say(&store, "lico:a", &(0..40).map(|n| line(n, n, false, &"y ".repeat(4000))).collect::<Vec<_>>());
    tend_all(&store);
    let dir = folder(&f.0);
    let set = |path: &Path, mode: u32| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    std::fs::write(dir.join("said.sqlite-journal"), "").unwrap(); // whatever is there
    let files = || std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let there = files(); // with the log, for the store is in use
    assert!(there.len() >= 4, "{there:?}");
    there.iter().for_each(|file| set(file, 0o644));
    set(&dir, 0o755);
    let second = f.open();
    assert_eq!(mode(&dir), 0o700);
    for file in files() {
        assert_eq!(mode(&file), 0o600, "{file:?}");
    }
    drop((store, second));
}

#[test]
fn cache_size_is_capped_at_one_mib_and_shrink_memory_is_non_blocking_and_preserves_data() {
    let f = Folder::new("shrink-mem");
    let store = f.open();
    let writer_cache: i64 = locked(&store.write).pragma_query_value(None, "cache_size", |r| r.get(0)).unwrap();
    assert_eq!(writer_cache, -1024);
    say(&store, "lico:m", &[line(0, 0, true, "keep me safe")]);
    let reader_cache: i64 = store.with_reader(|c| Ok(c.pragma_query_value(None, "cache_size", |r| r.get(0))?)).unwrap();
    assert_eq!(reader_cache, -1024);
    // Holding the writer lock must not deadlock shrink_memory().
    let held = store.write.lock().unwrap();
    store.shrink_memory();
    drop(held);
    store.shrink_memory();
    assert_eq!(found(&store, "keep me safe")["lico:m"].text, "keep me safe");
}
