//! The words that wait for the next program or for the one that runs, and what stands beside them (M36-P02).

use super::*;
use crate::test_shared::{world, World, ONE};

/// The line of a new context.
const BEGINS: &str = "[new context] The conversation goes on from here with an empty context; its last turns were handed over.";

fn names(place: &Path) -> Vec<String> {
    let mut all: Vec<_> = std::fs::read_dir(place.parent().unwrap()).into_iter().flatten().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    all.sort();
    all
}

/// Words that a press or an end of an answer puts there.
fn waits(w: &World, known: i64, text: &str) {
    let words = made(&w.shared, ONE, known, text).unwrap();
    w.with(ONE, |s| words.stands(s)).unwrap();
}

fn put_back(w: &World) { w.with(ONE, |s| super::put_back(&w.shared, s)) }

fn given(w: &World) { w.with(ONE, |s| super::given(&w.shared, s)) }

/// The session with the program `pid`.
fn runs(w: &World, pid: u32) { w.with(ONE, |s| { s.set_state(State::Running); s.agent_pid = pid; }) }

/// What the program `pid` would be told.
fn told(w: &World, pid: u32) -> Option<String> {
    let at = place(&w.shared, ONE).unwrap();
    w.with(ONE, |s| { let was = std::mem::replace(&mut s.agent_pid, pid); let words = words_for(&at, s); s.agent_pid = was; words })
}

fn said(w: &World, lines: &[&str]) -> i64 {
    w.with(ONE, |s| { lines.iter().for_each(|line| s.append(line.as_bytes().to_vec())); s.last_seq() })
}

/// The program is gone, and another one is about to be started: whether it begins the new conversation, and how many lines of one stand in the record.
fn starts(w: &World) -> (bool, usize) {
    w.with(ONE, |s| {
        s.set_state(State::Disconnected);
        starts_again(&w.shared, s);
        (s.begins_anew, s.window_after(-1).iter().filter(|(_, line)| crate::contexts::begun_by(line).is_some()).count())
    })
}

#[test]
fn a_change_that_comes_to_nothing_leaves_the_words_as_they_were_with_all_that_stands_beside_them() {
    let w = world(&[ONE]);
    let at = place(&w.shared, ONE).unwrap();
    runs(&w, 7);
    waits(&w, 12, "for a later one");
    w.with(ONE, |s| for_the_same(&w.shared, s, "for the one\nthat runs"));
    let before = names(&at);
    waits(&w, 20, "another");
    assert_eq!((told(&w, 7).as_deref(), known(&w.shared, ONE)), (Some("another"), Some(20)));
    // one that is asked for while the last one is not confirmed: that one came to nothing, and the first words are the ones that are kept
    w.with(ONE, |s| s.emptying = Some(20));
    waits(&w, 21, "and another");
    assert_eq!(told(&w, 7).as_deref(), Some("and another"));
    w.with(ONE, |s| s.emptying = None);
    put_back(&w);
    assert_eq!(names(&at), before);
    assert_eq!((told(&w, 7).as_deref(), told(&w, 8).as_deref(), known(&w.shared, ONE)), (Some("for the one\nthat runs"), Some("for a later one"), Some(12)));
    // the same when they were given already
    given(&w);
    waits(&w, 20, "another");
    assert!(!has(&at, 7), "the new words were given to nobody");
    put_back(&w);
    assert_eq!((told(&w, 7).as_deref(), told(&w, 8).as_deref(), has(&at, 7), has(&at, 8)), (Some("for the one\nthat runs"), Some("for a later one"), true, false), "its own words stay with it until a turn of it has begun");
    // and with nothing there before
    remove(&at);
    assert!(names(&at).is_empty(), "{:?}", names(&at));
    waits(&w, 20, "words");
    put_back(&w);
    assert!(!waiting(&w.shared, ONE) && names(&at).is_empty(), "{:?}", names(&at));
}

/// A press makes its words while the program says that it is empty: until the press takes its step nothing of it stands there, whatever comes of it.
#[test]
fn words_that_are_made_beside_the_word_of_the_program_change_nothing_until_they_stand() {
    let w = world(&[ONE]);
    let at = place(&w.shared, ONE).unwrap();
    runs(&w, 7);
    waits(&w, 3, "of the late one");
    let before = names(&at);
    let (second, third) = (made(&w.shared, ONE, 5, "of the second press").unwrap(), made(&w.shared, ONE, 5, "of an end of an answer").unwrap());
    given(&w); // (the late word came just now)
    assert_eq!((told(&w, 7).as_deref(), has(&at, 7), known(&w.shared, ONE)), (Some("of the late one"), true, Some(3)));
    drop(second); // (the press is refused)
    assert_eq!((told(&w, 7).as_deref(), has(&at, 7)), (Some("of the late one"), true), "the program has them, and is told nothing else");
    w.with(ONE, |s| third.stands(s)).unwrap();
    assert!(!has(&at, 7) && told(&w, 7).as_deref() == Some("of an end of an answer"));
    put_back(&w);
    assert_eq!((told(&w, 7).as_deref(), has(&at, 7)), (Some("of the late one"), true));
    given(&w);
    assert_eq!(names(&at).len(), before.len() + 1, "the words and who has them: {:?}", names(&at));
    std::fs::write(at.with_extension("new9"), "of a host that ended").unwrap();
    removed(&w.shared, ONE);
    assert!(names(&at).is_empty(), "{:?}", names(&at));
}

/// The first turn has begun: the conversation has the words and is the one a later start takes up; before that, a start begins it again.
#[test]
fn a_session_begins_its_new_conversation_again_until_a_turn_of_it_has_begun() {
    let w = world(&[ONE]);
    let last = said(&w, &["[person]", ">> before"]);
    assert_eq!(starts(&w), (false, 0), "no words, no new conversation");
    waits(&w, last, "words");
    assert_eq!((starts(&w), starts(&w)), ((true, 1), (true, 1)), "with one line, however often it is started");
    runs(&w, 7);
    turn_began(&w.shared, ONE);
    assert!(waiting(&w.shared, ONE), "a turn that has not the words is none of the new conversation");
    given(&w);
    turn_began(&w.shared, ONE);
    assert!(!waiting(&w.shared, ONE) && !w.with(ONE, |s| s.begins_anew));
    assert_eq!(starts(&w), (false, 1), "it is taken up from now on");
    // whatever the session was left with, the words that stand decide
    w.with(ONE, |s| s.begins_anew = true);
    assert_eq!(starts(&w), (false, 1));
}

/// The conversation that the words were given to begins its turn while the next emptying is not confirmed.
#[test]
fn a_turn_of_the_conversation_before_takes_the_words_of_that_one_and_not_the_ones_for_the_next() {
    let w = world(&[ONE]);
    runs(&w, 7);
    waits(&w, 3, "of the first");
    given(&w);
    waits(&w, 5, "of the second");
    w.with(ONE, |s| (s.emptying, s.begins_anew) = (Some(5), true));
    turn_began(&w.shared, ONE);
    assert!(waiting(&w.shared, ONE) && !w.with(ONE, |s| s.begins_anew), "the program holds the first one, and the words for the second wait");
    put_back(&w);
    assert!(!waiting(&w.shared, ONE), "when the second does not come, the first has its words already");
}

/// Each new conversation has its line, also when the first turn of the one before had begun and did not end.
#[test]
fn the_second_new_conversation_has_a_line_of_its_own() {
    let w = world(&[ONE]);
    let last = said(&w, &["[person]", ">> before", "[turn completed]"]);
    waits(&w, last, "of the first");
    assert_eq!(starts(&w), (true, 1));
    runs(&w, 7);
    given(&w);
    turn_began(&w.shared, ONE);
    let last = said(&w, &["[person]", ">> a long one", "[turn started]"]);
    waits(&w, last, "of the second");
    assert_eq!((starts(&w), starts(&w)), ((true, 2), (true, 2)));
    // words of a build that did not say what they know: only an answer behind the line tells that a new one is due
    let at = place(&w.shared, ONE).unwrap();
    std::fs::write(&at, "of a build before").unwrap();
    assert_eq!(starts(&w), (true, 2));
    said(&w, &["[person]", ">> another", "[turn completed]"]);
    assert_eq!((starts(&w), told(&w, 8).as_deref()), ((true, 3), Some("of a build before")));
}

#[test]
fn what_was_said_after_the_words_is_told_to_a_later_program_unless_it_comes_as_an_input() {
    let w = world(&[ONE]);
    let end = |lines: &[&str]| {
        let known = said(&w, &["[person]", ">> before", "It is known."]);
        waits(&w, known, "the words\n");
        said(&w, lines);
        told(&w, 7).unwrap()
    };
    let line = " | since then]";
    assert_eq!(end(&[]), "the words\n", "nothing was said");
    let done = end(&["[person]", ">> while it was late", "I do it.", "[turn completed]"]);
    assert!(done.starts_with("the words\n[from lico | ") && done.matches(line).count() == 1 && done.contains("The person:\n  while it was late\nYou:\n  I do it.\n") && done.ends_with("its work is done.\n") && !done.contains("before"), "{done}");
    let stopped = end(&["[person]", ">> another", "[turn stopped]"]);
    assert!(stopped.ends_with("The person stopped that turn: its work is not to be gone on with.\n"), "{stopped}");
    let open = end(&["[person]", ">> the last", "I begin."]);
    assert!(open.ends_with("That turn did not come to its end: its work is not done.\n"), "{open}");
    // a notice of the host was given as an input and is told by nobody again: the answer to a decision card, before and after the program said something to it
    let notice = ["[host notice]", ">> [from lico | 10:00 | decision 5]", ">> The person chose B."];
    let decided = end(&notice);
    assert!(decided.contains("The person:\n  [from lico | 10:00 | decision 5]\n  The person chose B.\n") && decided.ends_with("its work is not done.\n"), "{decided}");
    let decided = end(&[&notice[..], &["I take B.", "[turn completed]"]].concat());
    assert!(decided.contains("  The person chose B.\nYou:\n  I take B.\n") && decided.ends_with("its work is done.\n"), "{decided}");
    // what the new conversation holds of its own is not said once more
    let begun = end(&["[person]", ">> the last", BEGINS, "a word of the new one"]);
    assert!(begun.contains("the last") && !begun.contains("a word of the new one"), "{begun}");
    // a message that waits comes by itself; once it was let go of, only the words can tell it. Another one that stands beside it is told either way
    let lines = ["[person]", ">> the first", "[person]", ">> mend the parser", ">> and its tests"];
    w.with(ONE, |s| assert!(s.wait("r2", "mend the parser\nand its tests".into())));
    let waits = end(&lines);
    assert!(waits.contains("The person:\n  the first\n") && !waits.contains("mend the parser") && !waits.contains("and its tests"), "{waits}");
    w.with(ONE, |s| s.drop_waiting());
    let dropped = told(&w, 7).unwrap();
    assert!(dropped.contains("The person:\n  mend the parser\n  and its tests\n"), "{dropped}");
    // and none is pushed out by what the program said since
    let long = "a long answer ".repeat(2_000);
    let long = end(&["[person]", ">> mend the parser", &long, &long, "[person]", ">> ok"]);
    assert!(long.contains("  mend the parser\n") && long.contains("  ok\n") && long.len() < 12_000, "{} {long}", long.len());
}

/// A program that was given the words with the first input that waits, and ended before a turn of it began, is followed by one that gets the same input: the words stand in it once.
#[test]
fn an_input_that_goes_again_has_the_words_once() {
    let w = world(&[ONE]);
    waits(&w, 3, "the words");
    w.with(ONE, |s| assert!(s.wait("r1", "written meanwhile".into())));
    for pid in [7, 8] {
        runs(&w, pid);
        w.with(ONE, |s| { to_the_first_that_waits(&w.shared, s); assert_eq!(s.waiting[0].1, "the words\nwritten meanwhile"); });
        assert!(has(&place(&w.shared, ONE).unwrap(), pid));
    }
}

fn starts_the_program(w: &World, provider: &'static str) {
    w.with(ONE, |s| {
        (s.provider, s.agent_pid) = (provider, 7);
        s.set_state(State::Running);
        if provider == "codex" { s.codex = Some(Box::new(0u8)) } else { s.claude = Some(Box::new(0u8)) }
    });
}

/// An input that is refused takes the hand-over with it to nobody: it stands before the next one, and is the program's from the one that was taken.
#[test]
fn an_input_that_is_refused_leaves_the_hand_over_for_the_next_one() {
    use crate::session::Origin;
    let w = world(&[ONE]);
    let at = place(&w.shared, ONE).unwrap();
    waits(&w, 3, "the words");
    let ((), said) = crate::program_calls_tests::asked(|_| {
        starts_the_program(&w, "claude");
        let send = |id: &str, generation: Option<i64>, picture: Option<&str>| crate::input::send(&w.shared, ONE, generation, id, "go on", Origin::Person, picture);
        assert_eq!(send("r1", Some(99), None).unwrap_err(), "stale_generation");
        assert!(!has(&at, 7), "it was given to nobody");
        assert_eq!(send("r2", None, Some("no-such-picture.png")).unwrap_err(), "attachment_gone");
        assert!(!has(&at, 7), "it was given to nobody");
        send("r3", None, None).unwrap();
        assert!(has(&at, 7));
        send("r4", None, None).unwrap();
    });
    assert_eq!(said, ["claude send r3 the words\ngo on picture=false", "claude send r4 go on picture=false"], "once, with the first one that was taken");
}

/// The closing and the opening of the session fall into the moment in which the registry is written: the words are for the program that was started just now.
#[test]
fn a_turn_that_began_takes_no_words_from_a_program_that_was_started_since() {
    let w = world(&[ONE]);
    let at = place(&w.shared, ONE).unwrap();
    let begun = || { // (as far as `turn_began` comes before it lets the session go)
        let known = said(&w, &["[person]", ">> before", "[turn completed]"]);
        waits(&w, known, "the words");
        runs(&w, 7);
        given(&w);
        w.with(ONE, |s| s.begins_anew = false);
    };
    begun();
    assert!(starts(&w).0);
    runs(&w, 8);
    w.with(ONE, |s| lets_go(&at, s, 7));
    assert!(waiting(&w.shared, ONE) && w.with(ONE, |s| opening(&w.shared, s, "go on")).is_some_and(|words| words.starts_with("the words")), "the new program is told them");
    // closed and not opened yet: the conversation whose turn began is the one that is opened
    begun();
    w.with(ONE, |s| { s.set_state(State::Disconnected); s.agent_pid = 0; lets_go(&at, s, 7); });
    assert!(!starts(&w).0);
}

/// A conversation that is begun again holds nothing yet, whatever the one before it held.
#[test]
fn a_new_conversation_that_a_later_start_begins_holds_nothing_yet() {
    const OTHER: &str = "s0f111000f1110000"; // (the figures are kept by the session in one place of the process)
    let w = world(&[OTHER]);
    crate::tokens::observe_fill(OTHER, 301_000, 1_050_000);
    let again = || w.with(OTHER, |s| { s.set_state(State::Disconnected); starts_again(&w.shared, s); });
    again();
    assert_eq!(crate::tokens::fill(OTHER).map(|(used, _)| used), Some(301_000), "it goes on in the one it holds");
    let words = made(&w.shared, OTHER, 3, "the words").unwrap();
    w.with(OTHER, |s| words.stands(s)).unwrap();
    again();
    assert_eq!(crate::tokens::fill(OTHER), None);
}

/// A program had the words and a message, and is gone before a turn of it began: the next one is told both.
#[test]
fn a_message_whose_turn_did_not_begin_is_told_to_the_next_program() {
    let w = world(&[ONE]);
    let known = said(&w, &["[person]", ">> before", "[turn completed]"]);
    waits(&w, known, "the words\n");
    assert_eq!(starts(&w), (true, 1));
    runs(&w, 7);
    given(&w);
    said(&w, &["[person]", ">> mend the parser"]);
    assert_eq!(starts(&w), (true, 1));
    let words = told(&w, 8).unwrap();
    assert!(words.starts_with("the words\n[from lico | ") && words.contains("The person:\n  mend the parser\n") && !words.contains("before") && !words.contains("[new context]") && words.ends_with("its work is not done.\n"), "{words}");
    // one that waits still comes by itself
    w.with(ONE, |s| assert!(s.wait("r1", "mend the parser".into())));
    assert!(!told(&w, 8).unwrap().contains("mend the parser"));
}

/// Pressed again before a turn of the first new conversation began: what waits with the words of the first one goes to the second with the new ones alone.
#[test]
fn an_input_that_waits_has_the_words_of_the_last_press_alone() {
    for in_place in [false, true] {
        let w = world(&[ONE]);
        waits(&w, 3, "the first words\n");
        w.with(ONE, |s| assert!(s.wait("r1", "written meanwhile".into())));
        runs(&w, 7);
        w.with(ONE, |s| to_the_first_that_waits(&w.shared, s));
        waits(&w, 5, "the second words\n");
        if in_place { given(&w) } else { runs(&w, 8); w.with(ONE, |s| to_the_first_that_waits(&w.shared, s)); }
        assert_eq!(w.with(ONE, |s| s.waiting[0].1.clone()), if in_place { "written meanwhile" } else { "the second words\n\nwritten meanwhile" });
    }
}

/// The words of a shortening that failed are kept for the program that was asked, and for no other, until they come or another hand-over is made (M36-P08).
#[test]
fn the_words_of_a_shortening_that_failed_come_when_the_same_program_makes_up_for_it() {
    let w = world(&[ONE]);
    let at = place(&w.shared, ONE).unwrap();
    let fails = || {
        runs(&w, 7);
        waits(&w, 12, "for a later one");
        w.with(ONE, |s| { for_the_same(&w.shared, s, "for the one\nthat runs"); late::keeps(&w.shared, s, 12); });
        put_back(&w);
        assert!(!waiting(&w.shared, ONE), "the conversation is as it was");
    };
    let comes = || w.with(ONE, |s| late::comes(&w.shared, s));
    fails();
    assert_eq!((comes(), told(&w, 7).as_deref(), told(&w, 8).as_deref()), (Some(12), Some("for the one\nthat runs"), Some("for a later one")));
    assert_eq!(comes(), None, "once");
    remove(&at);
    fails();
    runs(&w, 8);
    assert!(comes().is_none() && !waiting(&w.shared, ONE), "another program was asked nothing");
    runs(&w, 7);
    waits(&w, 13, "of another press");
    assert_eq!((comes(), told(&w, 7).as_deref()), (None, Some("of another press")));
    remove(&at);
    fails();
    removed(&w.shared, ONE);
    assert!(names(&at).is_empty(), "{:?}", names(&at));
}
