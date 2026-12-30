//! What agy is told when its conversation is short, or could not be made short, whenever that becomes known (M36-P08).

use super::*;
use crate::ipc::smooth;
use crate::test_shared::{world, World, ONE};

/// agy that is there, holds something, and is given nothing by this test but what `shortened` answers.
struct Agy;

impl lico_driver::Link for Agy {
    fn send_input(&mut self, _: &str, _: &str) -> Result<(), &'static str> { Ok(()) }
    fn stand(&self) -> lico_driver::Stand { lico_driver::Stand { holds: true, runs: true, ..Default::default() } }
    fn stop(&mut self) {}
    fn purge(&mut self) {}
}

fn said(s: &mut Session, lines: &[&str]) { lines.iter().for_each(|line| s.append(line.as_bytes().to_vec())); }

/// A session of agy with words that wait on the disk, of which the program is asked now.
fn asked(open: bool) -> World {
    let w = world(&[ONE]);
    w.with(ONE, |s| { (s.provider, s.agent_pid, s.codex_thread) = ("agy", 7, Some("c1".into())); s.driver = Some(Box::new(Agy)); s.set_state(State::Running); });
    presses(&w, open);
    w
}

fn presses(w: &World, open: bool) {
    let known = w.with(ONE, |s| { said(s, &["[person]", ">> before the press"]); s.set_busy(open); s.last_seq() });
    let words = smooth::made(&w.shared, ONE, known, "for a later one\n").unwrap();
    w.with(ONE, |s| {
        words.stands(s).unwrap();
        smooth::for_the_same(&w.shared, s, "for this one\n");
        s.emptying = Some(known);
    });
}

fn told(w: &World, done: bool, open: bool) -> Option<String> { w.with(ONE, |s| shortened(&w.shared, s, done, open)).map(|(_, text)| text) }

/// The turn of agy is not ended for the change, so what was said in it has no end in the record yet, and what it was given is not given again: all that is in the hand-over or nowhere.
#[test]
fn what_a_turn_that_runs_on_heard_said_and_did_since_the_words_is_told_to_it() {
    let w = asked(true);
    w.with(ONE, |s| {
        said(s, &["[person]", ">> the answer is blue", "I take blue.", "$ make parts", "> 412 parts", "[person]", ">> this one waits"]);
        assert!(s.wait("r1", "this one waits".into()));
        s.cut = true;
    });
    let lead = told(&w, true, true).unwrap();
    assert!(lead.starts_with("for this one\n") && lead.contains("The person:\n  the answer is blue\nYou:\n  I take blue.\n") && lead.contains("  $ make parts\n  > 412 parts\n"), "{lead}");
    assert!(!lead.contains("this one waits") && !lead.contains("before the press") && !lead.contains("came to its end") && lead.ends_with("Go on with the work from where it stopped."), "{lead}");
    // one that ended, and another that runs: the end of the first is no end of the second
    presses(&w, true);
    w.with(ONE, |s| { s.waiting.clear(); said(s, &["Blue is done.", "[turn completed]", "[person]", ">> and now red", "I begin with red."]); });
    let lead = told(&w, true, true).unwrap();
    assert!(lead.contains("I begin with red.") && lead.contains("and now red") && !lead.contains("its work is done"), "{lead}");
}

#[test]
fn of_the_steps_the_end_is_told_when_they_gave_much() {
    let lines: Vec<(i64, Vec<u8>)> = std::iter::once("$ make all".to_string()).chain((0..400).map(|n| format!("> line {n}"))).chain([">".into(), "words".into()]).enumerate().map(|(at, line)| (at as i64, line.into_bytes())).collect();
    let told = steps(&lines).unwrap();
    assert!(told.len() < STEPS + 1_000 && told.contains("(more before it is in the record)") && told.ends_with("  > line 399\n") && !told.contains("line 1\n") && !told.contains("words"), "{told}");
    assert!(steps(&lines[401..]).is_none());
}

/// agy makes up for a summary that had failed when it goes on by itself: the words that were put away come then, with what was said meanwhile, and the turn is nobody's that waits.
#[test]
fn a_shortening_that_failed_and_comes_later_brings_the_words_of_the_press() {
    let w = asked(false);
    assert_eq!(told(&w, false, false), None);
    w.with(ONE, |s| assert!(s.emptying.is_none() && !s.busy && s.window_after(-1).iter().any(|(_, line)| line == crate::tokens::NOT_COMPACTED.as_bytes())));
    assert!(!smooth::waiting(&w.shared, ONE), "its conversation is as it was");
    w.with(ONE, |s| { said(s, &["⚠ agent executor error: no summary", "[after the summary] Continued.", "The parts are made."]); s.peer_turn.begin_call("other", Some("call-1".into()), 1); s.peer_turn.on_record_question(); s.wait("r1", "a question of another session".into()); });
    w.with(ONE, |s| assert!(s.peer_turn.turns.len() == 1 && s.peer_turn.is_answering("other")));
    let lead = told(&w, true, true).unwrap();
    assert!(lead.starts_with("for this one\n") && lead.contains("You:\n  The parts are made.\n") && !lead.contains("Continued.") && !lead.contains("executor error"), "{lead}");
    w.with(ONE, |s| {
        assert!(s.busy && s.peer_turn.turns.len() == 2, "the turn that agy began by itself, and the one of the question: {}", s.peer_turn.turns.len());
        assert!(!s.peer_turn.is_answering("other"), "what agy says in its own turn is no answer to who waits");
    });
    // a sign with no press before it (agy did it at its own limit) has no words to bring
    w.with(ONE, |s| { s.set_busy(false); s.begins_anew = false; });
    smooth::removed(&w.shared, ONE);
    assert!(told(&w, true, true).is_some_and(|lead| !lead.contains("for this one")));
}
