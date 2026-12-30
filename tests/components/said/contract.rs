//! The contract of `lico-said` from outside, by its public names alone (`SPEC.md`).

use lico_said::{folder, to_recover, About, Error, Found, Hit, Line, Reached, Size, Sort, Sorts, Store, SEALED, TAIL};
use lico_search::bot_find::Terms;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let at = std::env::temp_dir().join(format!("lico-said-contract-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        Place(at)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn line(seq: i64, saying: i64, person: bool, text: &str) -> Line {
    Line { seq, saying, at: 100 + seq, person, between: false, text: text.into() }
}

fn find(store: &Store, query: &str) -> Found {
    store.find(&Terms::parse(query).unwrap(), Sorts::ALL, Instant::now() + Duration::from_secs(10)).unwrap()
}

#[test]
fn what_is_added_is_found_by_the_words_of_one_saying_and_what_is_forgotten_is_not() {
    let place = Place::new("found");
    assert_eq!(folder(Path::new("/state")), Path::new("/state/said"));
    let store = Store::open(&folder(&place.0)).unwrap();
    let reached = Reached { next: 40, note: "a word of the reader".into() };
    store.add("claude:a", &reached, &[line(0, 1, true, "기차표는 어디에"), line(10, 2, false, "in the blue"), line(10, 2, false, "Binder")]).unwrap();
    store.add("codex:b", &Reached::default(), &[line(0, 1, true, "a binder")]).unwrap();
    assert_eq!(store.reached("claude:a").unwrap(), Some(reached));
    let mut known: Vec<String> = store.known().unwrap().into_keys().collect();
    known.sort();
    assert_eq!((store.reached("agy:c").unwrap(), known), (None, vec!["claude:a".to_string(), "codex:b".to_string()]));

    let both = find(&store, "blue binder");
    assert!(both.whole && both.hits.len() == 1);
    assert_eq!(both.hits["claude:a"], Hit { seq: 10, at: 110, person: false, sort: Sort::Main, text: "in the blue\nBinder".into() });
    assert_eq!(find(&store, "binder").hits.len(), 2);
    assert_eq!(find(&store, "표").hits.len(), 1, "one letter");
    assert!(find(&store, "차표 binder").hits.is_empty(), "two sayings");

    assert!(store.forget("claude:a").unwrap() && !store.forget("claude:a").unwrap());
    assert!(find(&store, "blue").hits.is_empty() && store.reached("claude:a").unwrap().is_none());
}

#[test]
fn the_tail_becomes_a_unit_and_the_answers_stay_and_a_search_whose_time_is_up_says_so() {
    assert_eq!((TAIL, SEALED), (256 << 10, 32 << 20));
    let place = Place::new("tail");
    let store = Store::open(&folder(&place.0)).unwrap();
    let lines: Vec<Line> = (0..4000).map(|n| line(n, n + 1, n % 2 == 0, &format!("saying {n} of the lighthouse {}", "x".repeat(60)))).collect();
    store.add("claude:a", &Reached::default(), &lines).unwrap();
    assert!(store.tail() >= TAIL);
    while store.tend().unwrap() {}
    assert_eq!(store.size().unwrap(), Size { talks: 1, lines: 4000, units: 1, tail: 0 });
    assert_eq!(find(&store, "saying 1234").hits["claude:a"].seq, 1234);
    let late = store.find(&Terms::parse("lighthouse").unwrap(), Sorts::ALL, Instant::now()).unwrap();
    assert!(!late.whole);
}

#[test]
fn a_search_asks_for_the_sorts_it_wants_and_what_a_conversation_is_is_told() {
    let place = Place::new("sorts");
    let store = Store::open(&folder(&place.0)).unwrap();
    store.add("claude:a", &Reached::default(), &[line(0, 1, true, "a harbour"), Line { between: true, ..line(1, 2, true, "a harbour") }]).unwrap();
    store.add("claude:s", &Reached::default(), &[line(0, 1, true, "a harbour")]).unwrap();
    let about = About { sub: true, parent: "claude:a".into(), title: "a title".into(), folder: "a folder".into(), at: 9, gone: true, begun: true };
    assert!(store.tell("claude:s", &about).unwrap() && !store.tell("claude:none", &about).unwrap());
    let known = store.known().unwrap();
    assert_eq!((known.len(), &known["claude:a"], &known["claude:s"]), (2, &About::default(), &about));
    let sorts = |sorts: Sorts| {
        let found = store.find(&Terms::parse("harbour").unwrap(), sorts, Instant::now() + Duration::from_secs(10)).unwrap();
        let mut hits: Vec<(String, Sort)> = found.hits.into_iter().map(|(talk, hit)| (talk, hit.sort)).collect();
        hits.sort();
        hits
    };
    assert_eq!(Sorts::default(), Sorts::ALL);
    assert!(Sorts::ALL.has(Sort::Main) && !Sorts { sub: false, ..Sorts::ALL }.has(Sort::Sub));
    assert_eq!(sorts(Sorts::ALL), [("claude:a".to_string(), Sort::Between), ("claude:s".to_string(), Sort::Sub)]);
    assert_eq!(sorts(Sorts { main: true, between: false, sub: false }), [("claude:a".to_string(), Sort::Main)]);
}

#[test]
fn nothing_is_lost_when_a_record_is_read_anew() {
    let place = Place::new("anew");
    let store = Store::open(&folder(&place.0)).unwrap();
    store.add("agy:a", &Reached { next: 9, note: "n".into() }, &[line(0, 1, true, "kept once"), line(1, 2, false, "only before")]).unwrap();
    store.set_aside("agy:a").unwrap();
    assert_eq!(store.reached("agy:a").unwrap(), Some(Reached::default()));
    assert_eq!(find(&store, "before").hits["agy:a"].seq, 1);
    store.add("agy:a", &Reached { next: 5, note: String::new() }, &[line(4, 1, true, "kept once")]).unwrap();
    assert!(store.settle("agy:a", || ()).unwrap() && !store.settle("agy:a", || ()).unwrap());
    while store.tend().unwrap() {}
    assert_eq!((store.size().unwrap().talks, store.size().unwrap().lines), (1, 2));
    assert_eq!((find(&store, "kept").hits["agy:a"].seq, find(&store, "before").hits["agy:a"].seq), (4, 1));
}

#[test]
fn a_damaged_store_is_named_and_put_aside() {
    let place = Place::new("damaged");
    let at = folder(&place.0);
    drop(Store::open(&at).unwrap());
    std::fs::write(at.join("said.sqlite"), "no store ".repeat(1000)).unwrap();
    assert_eq!(Store::open(&at).err(), Some(Error::Damaged));
    Store::put_aside(&at).unwrap();
    let store = Store::open(&at).unwrap();
    assert!(!store.is_damaged() && store.known().unwrap().is_empty());
    let beside: Vec<String> = std::fs::read_dir(&place.0).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|name| name.starts_with("said.damaged-")).collect();
    assert_eq!(beside.len(), 1, "it is not deleted");
}

#[test]
fn what_can_still_be_read_of_a_damaged_store_is_taken_into_the_new_one() {
    let place = Place::new("recover");
    let at = folder(&place.0);
    let store = Store::open(&at).unwrap();
    store.add("claude:a", &Reached { next: 9, note: "n".into() }, &[line(3, 1, true, "said before"), line(4, 2, false, "and answered")]).unwrap();
    let about = About { title: "a title".into(), gone: true, ..About::default() };
    store.tell("claude:a", &about).unwrap();
    drop(store);
    let mut bytes = std::fs::read(at.join("said.sqlite")).unwrap();
    bytes[..4096].fill(7); // sqlite can read nothing of it now
    std::fs::write(at.join("said.sqlite"), bytes).unwrap();
    assert_eq!(Store::open(&at).err(), Some(Error::Damaged));
    assert!(to_recover(&at).is_empty());
    Store::put_aside(&at).unwrap();
    let store = Store::open(&at).unwrap();
    let from = to_recover(&at);
    assert_eq!(from.len(), 1);
    assert_eq!(store.recover(&from[0], || ()).unwrap(), 1);
    assert_eq!((find(&store, "before").hits["claude:a"].seq, &store.known().unwrap()["claude:a"]), (3, &about));
    assert_eq!((store.reached("claude:a").unwrap(), to_recover(&at).len()), (Some(Reached::default()), 0));
    store.add("claude:a", &Reached::default(), &[line(8, 1, true, "said before")]).unwrap();
    assert!(store.settle("claude:a", || ()).unwrap() && !store.settle("claude:a", || ()).unwrap());
    assert_eq!((store.size().unwrap().lines, store.recover(&from[0], || ()).unwrap()), (2, 0), "each saying is there once");
}
