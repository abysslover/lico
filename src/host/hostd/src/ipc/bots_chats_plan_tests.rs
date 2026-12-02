//! The second file of the tests of the glue of the index of the conversations (`bots_chats.rs`): the plan of a search, the state of the index, when a build is wanted, a unit that cannot be used, and the gates and the threads of
//! the build and of the warm-up. It is a child module of `bots_chats_tests.rs` and uses its helpers. The model of the plan is written here from the rule of the index (a conversation whose text lacks a word is left out,
//! every other is kept) on plain strings; the answer of `plan` must be the model's, conversation for conversation.

use super::*;

#[test]
fn a_plan_leaves_out_names_or_leaves_alone_each_conversation_as_the_index_knows_it() {
    let state = State::new();
    let mut convs = [
        conv(0, &["alpha beta"]),
        conv(1, &["alpha"]),
        conv(2, &["beta gamma"]),
        conv(3, &["alpha", "beta"]),
        conv(4, &["nothing here"]),
        conv(5, &["alpha beta"]),
        conv(6, &["alpha beta"]),
    ];
    convs[4].how = How::Big;
    let built_from: Vec<Conv> = convs[..6].to_vec();
    let (manifest, _) = build(state.path(), NOW_NS, &built_from);
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let mine = [0, 1, 2, 3, 4, 6]; // the conversation 5 is held in another folder; the 6th is not in the index
    let made = plan(state.path(), &all, &mine, &terms("alpha beta"), far(), &tune(), (manifest.built + 10) * 1000);
    assert_eq!(made.ways, [Way::Deep, Way::Skip, Way::Skip, Way::Deep, Way::Plain, Way::Plain], "the words of a conversation may be in two sayings: it is named, the read says");
    assert_eq!(made.note, Note { state: "partial", covered: 5, uncovered: 1, unread: 2, unusable: 0, late: 0, failed: None });
    assert!(!made.build, "one new conversation is not enough, and the index is not old");
    assert!(!made.warm);
    assert!(plan(state.path(), &all, &mine, &terms("alpha beta"), far(), &tune(), (manifest.built + 101) * 1000).build, "one new conversation and an index of 101 seconds");
}

#[test]
fn a_search_reads_the_long_records_the_index_names_newest_first_up_to_its_budget_and_a_smaller_one_after_the_rest_still_fits() {
    let state = State::new();
    let mut convs: Vec<Conv> = (0..7).map(|k| conv(k, &[&format!("needle w{k}"), "tail"])).collect();
    // the newest first: 6 is a Codex rollout that weighs 80 MiB against the budget (`CODEX_WEIGHT` times its file), then 100, 200, 100, 300 and 20 MiB, and 0 is a short record
    for (k, mib) in [(1, 20u64), (2, 300), (3, 100), (4, 200), (5, 100)] {
        convs[k].how = How::Over;
        convs[k].size = mib << 20;
    }
    convs[6].how = How::Over;
    convs[6].size = (80 << 20) / CODEX_WEIGHT;
    convs[6].handle = "codex:c6".into();
    let (_, _) = build(state.path(), NOW_NS, &convs);
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let mine = [6, 5, 4, 3, 2, 1, 0];
    let ways = |tune: &Tuning, query: &str| plan(state.path(), &all, &mine, &terms(query), far(), tune, 0).ways;
    let tune = Tuning { huge_bytes: 512 << 20, ..tune() }; // the budget is set here, so that the sums below do not move with the default
    // 80 (the rollout) + 100 + 200 + 100 = 480 of the 512 MiB; the 300 does not fit and is left, the 20 after it still does
    assert_eq!(ways(&tune, "needle"), [Way::Huge, Way::Huge, Way::Huge, Way::Huge, Way::Spent, Way::Huge, Way::Deep]);
    assert_eq!(ways(&Tuning { huge_bytes: 0, ..tune }, "needle"), [Way::Spent, Way::Spent, Way::Spent, Way::Spent, Way::Spent, Way::Spent, Way::Deep], "no budget: every one that is named is left, counted");
    assert_eq!(ways(&tune, "w4"), [Way::Skip, Way::Skip, Way::Huge, Way::Skip, Way::Skip, Way::Skip, Way::Skip], "the words rule out the long records too, and a record that is ruled out costs no budget");
}

#[test]
fn the_state_of_the_index_is_none_fresh_partial_or_building() {
    let state = State::new();
    let convs = seven();
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let mine: Vec<usize> = (0..7).collect();
    let none = plan(state.path(), &all, &mine, &terms("common"), far(), &tune(), 0);
    assert_eq!((none.note.state, none.build, none.ways.as_slice()), ("none", true, &[Way::Plain; 7][..]), "no index: everything is read as before and a build is wanted");
    let nothing = plan(state.path(), &[], &[], &terms("common"), far(), &tune(), 0);
    assert_eq!((nothing.note.state, nothing.build), ("none", false), "no conversation, nothing to build");
    let unstamped = plan(state.path(), &[None, None], &[0, 1], &terms("common"), far(), &tune(), 0);
    assert_eq!((unstamped.note.state, unstamped.build), ("none", false), "conversations that cannot be in an index (held in no folder) are no reason to make one");

    build(state.path(), NOW_NS, &convs);
    let fresh = plan(state.path(), &all, &mine, &terms("common"), far(), &tune(), NOW_NS as u64 / 1_000_000);
    assert_eq!((fresh.note.state, fresh.build, fresh.note.covered, fresh.note.uncovered), ("fresh", false, 7, 0));
    let more: Vec<Option<Stamp>> = all.iter().cloned().chain([Some(stamp_of_conv(&conv(7, &[])))]).collect();
    let partial = plan(state.path(), &more, &mine, &terms("common"), far(), &tune(), NOW_NS as u64 / 1_000_000);
    assert_eq!(partial.note.state, "fresh", "a conversation of another folder does not change what the folder's index is");
    assert!(!partial.build, "and one new conversation of another folder is not enough to ask for a build (two are)");
    let two_more: Vec<Option<Stamp>> = more.iter().cloned().chain([Some(stamp_of_conv(&conv(8, &[])))]).collect();
    let elsewhere = plan(state.path(), &two_more, &mine, &terms("common"), far(), &tune(), NOW_NS as u64 / 1_000_000);
    assert_eq!((elsewhere.note.state, elsewhere.build), ("fresh", true), "the index is of the machine: two new conversations of other folders ask for a build, though the part of the folder is whole");
    let mine_more: Vec<usize> = (0..8).collect();
    let partial = plan(state.path(), &more, &mine_more, &terms("common"), far(), &tune(), NOW_NS as u64 / 1_000_000);
    assert_eq!((partial.note.state, partial.note.uncovered), ("partial", 1));

    let key = key_of(state.path());
    locked(&RUNNING).insert(key.clone());
    let _working = Working(&RUNNING, key);
    assert_eq!(plan(state.path(), &all, &mine, &terms("common"), far(), &tune(), 0).note.state, "building");
}

#[test]
fn a_build_is_wanted_when_there_is_none_when_enough_is_new_when_something_is_and_it_is_old_or_when_a_unit_is_lost() {
    let manifest = Manifest { built: 1_000, left: 2, units: Vec::new() };
    let tune = Tuning::default();
    let cases = [
        (None, 0, 0, 0, 5_000, false, "no conversation to put in one"),
        (None, 5, 5, 0, 5_000, true, "none, and something to put in it"),
        (Some(&manifest), 10, 2, 0, 1_010, false, "the two that a build had to leave out are not new"),
        (Some(&manifest), 10, 1, 0, 1_010, false, "fewer than the ones left out"),
        (Some(&manifest), 100, 33, 0, 1_010, false, "31 are new"),
        (Some(&manifest), 100, 34, 0, 1_010, true, "32 are new"),
        (Some(&manifest), 100, 3, 0, 4_599, false, "one is new and the index is 3,599 seconds old"),
        (Some(&manifest), 100, 3, 0, 4_600, true, "one is new and the index is an hour old"),
        (Some(&manifest), 100, 2, 0, 90_000, false, "nothing is new however old the index is"),
        (Some(&manifest), 100, 2, 1, 1_010, true, "a unit that holds conversations of the folder could not be used"),
        (Some(&manifest), 100, 0, 0, 1_010, false, "everything is in it"),
    ];
    for (manifest, total, uncovered, unusable, now, expected, why) in cases {
        assert_eq!(wants_build(manifest, total, uncovered, unusable, now, &tune), expected, "{why}");
    }
}

#[test]
fn a_unit_that_cannot_be_used_leaves_its_conversations_to_be_read_as_before_and_is_said_and_asks_for_a_build() {
    let state = State::new();
    let convs = seven();
    let (manifest, _) = build(state.path(), NOW_NS, &convs);
    std::fs::write(hist_corpus::dir(state.path()).join(&manifest.units[0].name), b"garbage").unwrap();
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let mine: Vec<usize> = (0..7).collect();
    let made = plan(state.path(), &all, &mine, &terms("word4"), far(), &tune(), NOW_NS as u64 / 1_000_000);
    assert_eq!(made.ways, [Way::Plain, Way::Plain, Way::Plain, Way::Skip, Way::Deep, Way::Skip, Way::Skip], "the three conversations of the unit that cannot be used are read as before, the others are told apart");
    assert_eq!((made.note.unusable, made.note.late, made.note.unread), (1, 0, 3));
    assert!(made.note.words().contains("; 1 of its parts could not be used"), "{}", made.note.words());
    assert!(made.build, "a unit that holds conversations of the folder could not be used: the next build makes it again");
}

#[test]
fn a_search_that_could_not_reach_every_unit_in_time_reads_as_before_and_asks_for_the_units_to_be_opened() {
    let state = State::new();
    let convs = seven();
    build(state.path(), NOW_NS, &convs);
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let mine: Vec<usize> = (0..7).collect();
    let late = plan(state.path(), &all, &mine, &terms("word1"), Instant::now(), &tune(), NOW_NS as u64 / 1_000_000);
    assert_eq!(late.ways, [Way::Plain; 7], "the deadline had passed: the index tells nothing");
    assert!(late.warm);
    assert_eq!((late.note.late, late.note.unread), (3, 0));
    let in_time = plan(state.path(), &all, &mine, &terms("word1"), far(), &tune(), NOW_NS as u64 / 1_000_000);
    assert!(!in_time.warm);
    assert_eq!(in_time.ways, [Way::Skip, Way::Deep, Way::Skip, Way::Skip, Way::Skip, Way::Skip, Way::Skip], "'word1' is in the conversation 1 and, as a part of a word, nowhere else");
}

/// A model of the words of a conversation as the index holds them: the sayings folded, one to a line.
fn doc_of(c: &Conv) -> String {
    String::from_utf8(text_of(c)).unwrap()
}

#[test]
fn the_plan_leaves_out_exactly_the_conversations_whose_text_lacks_a_word_and_never_one_that_says_them_all() {
    let vocabulary = ["alpha", "beta", "gamma", "delta", "kappa", "omega", "zeta", "sigma", "theta", "lambda", "tau", "rho"];
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let state = State::new();
    let mut convs: Vec<Conv> = Vec::new();
    for k in 0..40 {
        let sayings: Vec<String> = (0..1 + rng.below(5))
            .map(|_| {
                let words: Vec<String> = (0..1 + rng.below(4)).map(|_| if rng.below(5) == 0 { vocabulary[rng.below(12)].to_uppercase() } else { vocabulary[rng.below(12)].to_string() }).collect();
                words.join(" ")
            })
            .collect();
        let mut c = conv(k, &sayings.iter().map(String::as_str).collect::<Vec<_>>());
        if rng.below(8) == 0 {
            c.how = How::Big;
        }
        convs.push(c);
    }
    let built = 32; // the rest are not in the index
    let (manifest, _) = build(state.path(), NOW_NS, &convs[..built]);
    assert!(manifest.units.len() > 3, "the units are small, so that a search asks several");
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let (mut skipped, mut named) = (0usize, 0usize);
    for _ in 0..60 {
        let query: Vec<&str> = (0..1 + rng.below(3)).map(|_| vocabulary[rng.below(12)]).collect();
        let asked = terms(&query.join(" "));
        let mine: Vec<usize> = (0..convs.len()).filter(|_| rng.below(3) != 0).collect();
        let made = plan(state.path(), &all, &mine, &asked, far(), &tune(), NOW_NS as u64 / 1_000_000);
        for (k, way) in mine.iter().zip(&made.ways) {
            let c = &convs[*k];
            let in_index = *k < built && c.how == How::Fine;
            let doc = doc_of(c);
            let holds_all = asked.words().iter().all(|w| doc.contains(w.as_str()));
            let says_all = c.said.iter().any(|s| asked.in_all(&bot_find::redact(s)));
            assert_eq!(*way == Way::Skip, in_index && !holds_all, "conversation {k}, query {query:?}: {way:?}");
            assert_eq!(*way == Way::Deep, in_index && holds_all, "conversation {k}, query {query:?}: {way:?}");
            assert!(!says_all || *way != Way::Skip, "a conversation that says every word is never left out: {k} {query:?}");
            skipped += usize::from(*way == Way::Skip);
            named += usize::from(*way == Way::Deep);
        }
    }
    assert!(skipped > 100 && named > 30, "the run is not empty: {skipped} left out, {named} named");
}

#[test]
fn a_build_is_claimed_by_one_thread_at_a_time_and_not_twice_within_the_spacing() {
    let key = format!("claim-test-{}", std::process::id());
    let first = claim(&key, 1_000, 300).expect("the first claim is given");
    assert!(building(Path::new(&key)));
    assert!(claim(&key, 5_000, 300).is_none(), "one build runs for a state folder");
    drop(first);
    assert!(!building(Path::new(&key)), "the right is given back when the value goes");
    assert!(claim(&key, 1_299, 300).is_none(), "299 milliseconds after the start of the last build");
    drop(claim(&key, 1_300, 300).expect("300 milliseconds after it"));
    assert!(claim(&key, 900, 300).is_none(), "a clock that went back is not a reason to start");
    assert!(claim(&format!("{key}-other"), 1_000, 300).is_some(), "another state folder is its own");
}

#[test]
fn a_started_build_runs_on_a_thread_of_its_own_and_leaves_the_index_or_the_reason_it_could_not() {
    let state = State::new();
    let convs = Arc::new(seven());
    let reads = Arc::new(AtomicUsize::new(0));
    let nice = Arc::new(AtomicI32::new(-100)); // the value the thread of the build had when it read: none that a nice value can be, until it did
    let start_at = |now_ms: u64, spacing_ms: u64| {
        let tune = Tuning { spacing_ms, ..tune() };
        let (for_text, for_stamp, counted, niceness) = (convs.clone(), convs.clone(), reads.clone(), nice.clone());
        start_with(
            state.path(),
            &tune,
            now_ms,
            candidates_of(&convs),
            move |k| {
                counted.fetch_add(1, Ordering::Relaxed);
                niceness.store(nice_of_this_thread(), Ordering::Relaxed);
                Read::Text(text_of(&for_text[*k]))
            },
            move |k| Some(stamp_of_conv(&for_stamp[*k])),
        )
    };
    assert!(start_at(10_000, 60_000), "the first start");
    wait_until(|| !building(state.path()));
    let made = hist_corpus::load(state.path()).expect("the build left the index");
    assert_eq!((made.docs(), reads.load(Ordering::Relaxed)), (7, 7));
    assert_eq!(nice.load(Ordering::Relaxed), 19, "the thread of a build asks for the least share of the processor");
    assert_eq!(hist_corpus::opened_in(&hist_corpus::dir(state.path())), 3, "a build that ends well opens its units, so that the searches that follow find them ready");
    assert_eq!(locked(&LAST_FAILED).get(&key_of(state.path())), None);
    assert!(!start_at(10_000 + 59_999, 60_000), "within the spacing since the start of the last one");

    hist_corpus::forget(state.path());
    std::fs::write(hist_corpus::dir(state.path()), b"in the way").unwrap();
    assert!(start_at(100_000, 60_000));
    wait_until(|| !building(state.path()));
    assert_eq!(locked(&LAST_FAILED).get(&key_of(state.path())).copied(), Some("settings_failed"));
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let told = plan(state.path(), &all, &[0], &terms("word0"), far(), &tune(), 0);
    assert_eq!(told.note.failed, Some("settings_failed"));
    assert!(told.note.words().ends_with("the last build ended with settings_failed"));

    std::fs::remove_file(hist_corpus::dir(state.path())).unwrap();
    assert!(start_at(200_000, 60_000));
    wait_until(|| !building(state.path()));
    assert_eq!(locked(&LAST_FAILED).get(&key_of(state.path())), None, "a build that ends well takes the reason away");
    assert_eq!(hist_corpus::load(state.path()).map(|m| m.docs()), Some(7));
}

#[test]
fn the_units_are_opened_on_a_thread_of_its_own_and_for_one_state_folder_at_a_time() {
    let state = State::new();
    let key = key_of(state.path());
    locked(&WARMING).insert(key.clone());
    assert!(!warm(state.path()), "one is being done for this folder");
    locked(&WARMING).remove(&key);
    build(state.path(), NOW_NS, &seven());
    let dir = hist_corpus::dir(state.path());
    assert_eq!(hist_corpus::opened_in(&dir), 0, "a build that is made here opens no unit: what opens them below is the warm-up");
    assert!(warm(state.path()));
    wait_until(|| !locked(&WARMING).contains(&key));
    assert_eq!(hist_corpus::opened_in(&dir), 3, "every unit of the manifest is open when the warm-up has ended");
}

#[test]
fn the_thread_that_opens_the_units_asks_for_the_least_share_of_the_processor() {
    let state = State::new();
    let key = key_of(state.path());
    let nice = Arc::new(AtomicI32::new(-100));
    let seen = nice.clone();
    assert!(warm_with(state.path(), move || seen.store(nice_of_this_thread(), Ordering::Relaxed)));
    wait_until(|| !locked(&WARMING).contains(&key));
    assert_eq!(nice.load(Ordering::Relaxed), 19, "the work of the warm-up is done at the least share of the processor");
}

#[test]
fn a_search_has_a_build_and_a_warm_up_started_only_when_its_plan_wants_them() {
    let world = crate::transfer::tests::world(&[]);
    let state = State::new();
    build(state.path(), NOW_NS, &seven());
    let (dir, key) = (hist_corpus::dir(state.path()), key_of(state.path()));
    let plan_of = |build, warm| Plan { ways: Vec::new(), note: Note { state: "none", covered: 0, uncovered: 0, unread: 0, unusable: 0, late: 0, failed: None }, build, warm };
    let asked = Cell::new(0usize);
    let list = || {
        asked.set(asked.get() + 1);
        Vec::new()
    };

    assert_eq!(follow(&world.shared, state.path(), &tune(), 0, &plan_of(false, false), list), (false, false), "nothing is wanted: nothing starts");
    assert_eq!((asked.get(), hist_corpus::opened_in(&dir), building(state.path()), locked(&WARMING).contains(&key)), (0, 0, false, false), "and the list for a build is not made");

    assert_eq!(follow(&world.shared, state.path(), &tune(), 0, &plan_of(false, true), list), (false, true), "the units are wanted open: that starts, and a build does not");
    wait_until(|| !locked(&WARMING).contains(&key));
    assert_eq!((asked.get(), hist_corpus::opened_in(&dir)), (0, 3), "the units are open, and no list was made");

    let elsewhere = State::new();
    assert_eq!(follow(&world.shared, elsewhere.path(), &tune(), 0, &plan_of(true, false), list), (true, false), "a build is wanted: it starts, with the list that is made for it");
    wait_until(|| !building(elsewhere.path()));
    assert_eq!(asked.get(), 1);
    assert_eq!(hist_corpus::load(elsewhere.path()).map(|m| m.docs()), Some(0), "the build ran and left an index, of no conversation: the list was empty");
}
