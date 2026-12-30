//! A record that is read anew: what is aside, what `settle` takes out of it, and the searches meanwhile.

use super::tests::{found, found_in, line, names, say, tend_all, Folder};
use super::*;
use lico_search::bot_find::Terms;
use std::time::{Duration, Instant};

#[test]
fn what_was_said_is_found_while_its_record_is_read_anew_and_stays_when_the_new_one_has_it_not() {
    let f = Folder::new("anew");
    let store = f.open();
    store.set_aside("lico:a").unwrap();
    assert!(store.known().unwrap().is_empty() && !store.settle("lico:a", || ()).unwrap());
    say(&store, "lico:a", &[line(0, 0, true, "alpha"), line(1, 1, false, "beta"), line(2, 1, false, "gamma"), line(3, 2, true, "only before"), line(4, 3, true, "delta")]);
    for _ in 0..2 { // a second time before anything was read changes nothing
        store.set_aside("lico:a").unwrap();
        assert_eq!(store.reached("lico:a").unwrap(), Some(Reached::default()));
        assert_eq!(store.size().unwrap(), Size { talks: 1, lines: 5, units: 0, tail: 30 });
    }
    assert_eq!(found(&store, "beta gamma")["lico:a"].text, "beta\ngamma");
    say(&store, "lico:a", &[line(10, 0, true, "alpha"), line(11, 1, false, "beta"), line(12, 1, false, "gamma"), line(13, 2, false, "delta")]);
    assert_eq!(found(&store, "alpha")["lico:a"].seq, 10, "what is read now is the newer one");
    assert!(store.settle("lico:a", || ()).unwrap());
    assert_eq!(store.size().unwrap(), Size { talks: 1, lines: 6, units: 0, tail: 35 }, "of the other side, or not there again: it stays");
    assert_eq!(found(&store, "only before")["lico:a"].seq, 3);
    assert!(!store.settle("lico:a", || ()).unwrap());
    say(&store, "lico:a", &[line(14, 3, true, "only before"), line(15, 4, true, "delta")]);
    assert!(store.settle("lico:a", || ()).unwrap());
    assert_eq!(locked(&store.write).query_row("SELECT count(*) FROM talk", [], |r| r.get::<_, i64>(0)).unwrap(), 1, "nothing is aside any more");
    store.set_aside("lico:a").unwrap();
    assert!(store.forget("lico:a").unwrap());
    assert_eq!((store.size().unwrap(), store.known().unwrap().len()), (Size::default(), 0), "a deletion takes what is aside too");
}

#[test]
fn no_search_misses_a_saying_while_its_conversation_is_set_aside_read_and_settled() {
    let f = Folder::new("race");
    let store = f.open();
    let lines: Vec<Line> = (0..300).map(|n| line(n, n, true, &format!("lantern number{n}. {}", "x ".repeat(500)))).collect();
    say(&store, "lico:a", &lines);
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let searches: Vec<_> = (0..2).map(|_| scope.spawn(|| {
            let mut n = 0;
            while !over.load(Ordering::Relaxed) || n == 0 {
                assert_eq!(names(&store, ["number7.", "number222.", "lantern"][n % 3]), ["lico:a"]);
                n += 1;
            }
        })).collect();
        for _ in 0..15 {
            store.set_aside("lico:a").unwrap();
            lines.chunks(100).for_each(|page| say(&store, "lico:a", page));
            assert!(store.settle("lico:a", || ()).unwrap());
            tend_all(&store);
        }
        over.store(true, Ordering::Relaxed);
        searches.into_iter().for_each(|search| search.join().unwrap());
    });
    assert_eq!(store.size().unwrap().lines, 300);
}

/// `cargo test --release -p lico-said -- --ignored --nocapture`: how long a large conversation takes to settle, how long a writer waits meanwhile, a search with a sort left out, and how long it takes to take it back from a damaged store.
#[test]
#[ignore]
fn measure_a_large_conversation_that_is_read_anew() {
    let f = Folder::new("large");
    let store = f.open();
    let filler = "ordinary words of a long day at the lighthouse ".repeat(6);
    let lines: Vec<Line> = (0..100_000).map(|n| line(n, n, n % 2 == 0, &format!("lantern number{n}. {filler}"))).collect();
    say(&store, "lico:sub", &lines);
    store.tell("lico:sub", &About { sub: true, ..About::default() }).unwrap();
    say(&store, "lico:main", &[line(0, 0, true, "lantern")]);
    tend_all(&store);
    for (name, sorts) in [("all", Sorts::ALL), ("no sub", Sorts { sub: false, ..Sorts::ALL })] {
        let began = Instant::now();
        let hits = found_in(&store, "lantern", sorts).len();
        println!("a word in every line, {name}: {hits} hits, {:?}", began.elapsed());
    }
    let began = Instant::now();
    store.set_aside("lico:sub").unwrap();
    println!("set aside: {:?}", began.elapsed());
    say(&store, "lico:sub", &lines);
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let (mut longest, mut n) = (Duration::ZERO, 0);
            while !over.load(Ordering::Relaxed) {
                let began = Instant::now();
                say(&store, "lico:other", &[line(n, n, true, "a word meanwhile")]);
                (longest, n) = (longest.max(began.elapsed()), n + 1);
                std::thread::sleep(Duration::from_millis(1));
            }
            (longest, n)
        });
        let began = Instant::now();
        assert!(store.settle("lico:sub", || ()).unwrap());
        println!("settled: {:?}", began.elapsed());
        over.store(true, Ordering::Relaxed);
        println!("the longest wait of a writer, and how often it wrote: {:?}", writer.join().unwrap());
    });
    let began = Instant::now();
    println!("tended {} times: {:?}, {:?}", tend_all(&store), began.elapsed(), store.size().unwrap());
    drop(store);
    Store::put_aside(&folder(&f.0)).unwrap();
    let (store, began, mut asked, mut free) = (f.open(), Instant::now(), 0, Instant::now());
    let mut longest = Duration::ZERO;
    let taken = store.recover(&to_recover(&folder(&f.0))[0], || {
        longest = longest.max(free.elapsed()); // (from one pass to the next: longer than any one is held, but for the first, before which the file is read)
        if asked == 0 { longest = Duration::ZERO; }
        (asked, free) = (asked + 1, Instant::now());
    }).unwrap();
    println!("recovered {taken} conversations: {:?}, {asked} passes, at most {longest:?} from one to the next, {:?}", began.elapsed(), store.size().unwrap());
}

/// Asks for the words with a clock that says that the time is up from the question `after` on, and tells how often it was asked. `then` is told each question.
fn with_a_clock(store: &Store, query: &str, after: usize, then: impl Fn(usize)) -> (Found, usize) {
    let asked = std::cell::Cell::new(0);
    let all = || {
        asked.set(asked.get() + 1);
        then(asked.get());
        asked.get() >= after
    };
    let found = store.find_in(&Terms::parse(query).unwrap(), Sorts::ALL, find::Time { choice: &|| false, all: &all }).unwrap();
    (found, asked.get())
}

#[test]
fn what_a_search_found_before_it_had_to_begin_again_is_not_lost_when_the_time_is_up() {
    let f = Folder::new("again");
    let store = f.open();
    for talk in ["lico:a", "lico:b", "lico:c"] {
        say(&store, talk, &[line(0, 0, true, "lantern")]);
    }
    let (whole, calm) = with_a_clock(&store, "lantern", usize::MAX, |_| ());
    assert!(whole.whole && whole.hits.len() == 3);
    let settles = |n: usize| {
        if n == 1 { // while the first look goes on, another conversation is settled
            say(&store, "lico:other", &[line(0, 0, true, "a word")]);
            store.set_aside("lico:other").unwrap();
            say(&store, "lico:other", &[line(0, 0, true, "a word")]);
            assert!(store.settle("lico:other", || ()).unwrap());
        }
        if n == calm + 1 {
            assert!(store.forget("lico:b").unwrap());
        }
    };
    let (found, asked) = with_a_clock(&store, "lantern", calm + 1, settles);
    assert_eq!(asked, calm + 1, "the second look was cut off at once");
    let mut names: Vec<_> = found.hits.keys().cloned().collect();
    names.sort();
    assert_eq!((names, found.whole), (vec!["lico:a".to_string(), "lico:c".to_string()], false), "all that was found and was not forgotten since, and not for the whole answer");
}

#[test]
fn the_time_is_looked_at_while_the_index_is_asked() {
    let f = Folder::new("clock");
    let store = f.open();
    say(&store, "lico:old", &(0..8000).map(|n| line(n, n, true, &format!("lantern number{n}. of many words in a line"))).collect::<Vec<_>>());
    assert_eq!(tend_all(&store), 1);
    say(&store, "lico:new", &[line(0, 0, true, "the lantern of the tail")]);
    let (found, calm) = with_a_clock(&store, "lantern", usize::MAX, |_| ());
    assert!(found.whole && found.hits.len() == 2);
    assert!(calm >= 2 * 8000 / 64, "in the walk over the places, and over the lines: {calm}");
    let (found, asked) = with_a_clock(&store, "lantern", 4, |_| ());
    assert_eq!((asked, found.whole, found.hits.into_keys().collect::<Vec<_>>()), (4, false, vec!["lico:new".to_string()]), "it ends in the walk, with what the tail had");
    // the choice of the word has its own part of the time: when that is up, the lines are read all the same
    let asked = std::cell::Cell::new(0);
    for (after, hits) in [(0, 2), (1, 2), (2, 2)] {
        asked.set(0);
        let choice = || asked.replace(asked.get() + 1) >= after;
        let found = store.find_in(&Terms::parse("lantern of").unwrap(), Sorts::ALL, find::Time { choice: &choice, all: &|| false }).unwrap();
        assert_eq!((found.whole, found.hits.len(), asked.get()), (true, hits, 2.min(after + 1)), "{after}");
    }
}

#[test]
fn a_settle_that_was_cut_short_is_finished_by_the_next_and_costs_no_pass_when_nothing_is_to_write() {
    let f = Folder::new("cut-short");
    let lines: Vec<Line> = (0..9000).map(|n| line(n, n, true, &format!("number{n}."))).collect();
    let store = f.open();
    let asked = std::cell::Cell::new(0);
    let count = || asked.set(asked.get() + 1);
    say(&store, "lico:a", &lines);
    assert!(!store.settle("lico:a", count).unwrap());
    store.set_aside("lico:a").unwrap();
    assert!(!store.settle("lico:a", count).unwrap());
    assert_eq!(asked.get(), 0, "nothing is doubled: the comparison needs no leave");
    say(&store, "lico:a", &lines);
    drop(store);
    for (after, left) in [(1, 9000 + 9000 - 4096), (2, 9000), (0, 9000)] { // the host is killed after so many pieces; the last one when only the empty row is left
        let store = f.open();
        let mut n = 0;
        let killed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| store.settle("lico:a", || {
            n += 1;
            assert!(n <= after, "killed");
        })));
        assert!(killed.is_err());
        assert_eq!(store.size().unwrap().lines, left);
    }
    let store = f.open();
    let rows = || locked(&store.write).query_row("SELECT count(*) FROM talk", [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(rows(), 2);
    assert!(store.settle("lico:a", count).unwrap());
    assert_eq!((rows(), asked.get()), (1, 1), "the row that was left empty goes too");
    assert!(!store.settle("lico:a", count).unwrap());
    assert_eq!(asked.get(), 1);
}
