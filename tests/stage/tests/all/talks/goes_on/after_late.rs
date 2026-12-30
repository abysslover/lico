//! What becomes of a session of Claude whose program has not said yet that its conversation is empty (M36-P02), whichever way it goes on or ends: the program goes, another emptying is asked for, its work goes on
//! in another program, the host becomes its next build. The words on the disk decide what the next start begins, and nothing that was said to the session is forgotten.

use lico_stage::{lines, wait_until, wait_upto, Conn};
use serde_json::json;
use std::time::Duration;

use crate::shared::{older_build_with_hash, try_status};
use crate::talks::common::{begins_anew, kept_of, known, until_idle, until_said};
use super::stays::{words_of, Stays, LONG, SHORT};

/// How the program of the session is ended; the session is started again after it.
type End = fn(&mut Stays);

const ENDS: [(&str, End); 3] = [
    ("closed", |all| all.asks("session.close")),
    ("the host ends", |all| all.host_ends()),
    ("the program ends", |all| {
        all.sets("die_at_clear", "");
        all.takes_away("deaf");
        wait_until(|| all.now()["state"] == "disconnected");
        all.takes_away("die_at_clear");
        all.sets("deaf", "");
    }),
];

/// The hand-overs that the conversation which is there now was given: what the program was sent since it was started or emptied last.
fn hand_overs(all: &Stays) -> Vec<String> {
    let received = all.received();
    let from = received.iter().rposition(|line| line.starts_with("ARGV ") || line.contains("\"text\":\"/clear\"")).unwrap();
    let sent = received[from..].iter().filter_map(|line| serde_json::from_str(line).ok()).map(|m| words_of(&m));
    sent.filter(|words| words.contains("| new context]")).collect()
}

fn lines_of_new_ones(all: &Stays) -> usize { all.record().iter().filter(|line| begins_anew(line)).count() }

fn is_asked(all: &mut Stays, words: &str) {
    all.says(words);
    wait_until(|| !all.answered(words).is_empty());
    until_idle(&mut all.conn, &all.session);
}

#[test]
fn a_message_that_waits_behind_the_turn_that_runs_is_told_whichever_way_the_program_goes() {
    for (what, end) in ENDS {
        let mut all = Stays::with("bg:2", SHORT);
        assert_eq!(all.press_meanwhile(|_| ())["late"], true);
        all.gives("w0", "slow:40");
        until_said(&all.run.log, &all.session, "tick 1");
        all.gives("w1", "mend the parser");
        std::thread::sleep(Duration::from_millis(1200)); // (the registry is written once a second)
        assert!(!all.messages().iter().any(|m| words_of(m).contains("mend the parser")), "{what}: the program has one at a time");
        end(&mut all);
        all.takes_away("deaf");
        all.asks("session.resume");
        is_asked(&mut all, "what do you know");
        let told: Vec<_> = all.messages().iter().map(words_of).filter(|words| words.contains("mend the parser")).collect();
        assert_eq!((told.len(), hand_overs(&all).len(), lines_of_new_ones(&all)), (1, 1, 1), "{what}: {told:?}");
        for part in ["| since then]", "The person:\n  mend the parser\n", "  slow:40", "That turn did not come to its end: its work is not done."] { assert!(told[0].contains(part), "{what}: {part} in {}", told[0]); }
    }
}

#[test]
fn a_second_new_conversation_stands_below_a_line_of_its_own_also_when_the_first_was_in_its_first_turn() {
    for (what, end) in ENDS {
        let mut all = Stays::with("bg:2", SHORT);
        all.press();
        all.says("slow:900");
        all.new_says("tick 1");
        let second = known(&all.folder, &all.session);
        assert_eq!(all.press_meanwhile(|_| ())["late"], true);
        end(&mut all);
        all.takes_away("deaf");
        all.asks("session.resume");
        is_asked(&mut all, "what do you know");
        assert_ne!(known(&all.folder, &all.session), second, "{what}");
        assert_eq!((lines_of_new_ones(&all), hand_overs(&all).len()), (2, 1), "{what}: {:?}", all.record());
    }
}

#[test]
fn a_session_whose_work_goes_on_in_another_program_is_late_no_more_and_begins_with_the_hand_over() {
    let mut all = Stays::with("bg:2", SHORT);
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    is_said_late(&mut all, "said while late");
    let mut request = all.request();
    request["kind"] = json!("codex");
    let new = all.conn.ok(request)["session"].as_str().unwrap().to_string();
    all.takes_away("deaf");
    until_idle(&mut all.conn, &new);
    assert!(lines(&all.run.log, &new).join("\n").contains("said while late"));
    all.asks("session.resume");
    assert_ne!(all.renewal(), "late");
    is_asked(&mut all, "back again");
    let told = hand_overs(&all);
    assert!(told.len() == 1 && told[0].contains("| since then]") && told[0].contains("  said while late\n") && told[0].ends_with("back again"), "{told:?}");
    assert_eq!((lines_of_new_ones(&all), all.waits_on_the_disk(), all.renewal() == "late"), (1, false, false));
    assert_eq!(kept_of(&all.folder, &all.session).1, [("claude".to_string(), all.first.clone())]);
    // and it takes a command as ever
    all.gives("c1", "/compact");
    until_said(&all.run.log, &all.session, "[compacted]");
}

/// A turn in the late state: the program answers as ever.
fn is_said_late(all: &mut Stays, words: &str) {
    all.says(words);
    until_said(&all.run.log, &all.session, &format!("echo: {words}"));
    until_idle(&mut all.conn, &all.session);
}

/// Whatever the second press comes to, the conversation that is there is given one hand-over, and it is the one that was made for it. (The moment that matters is some milliseconds long: the words themselves are
/// held to it in `smooth_tests`.)
#[test]
fn a_press_in_the_moment_of_the_late_sign_gives_no_second_hand_over() {
    let presses = |wait: u64| {
        let mut all = Stays::with("bg:2", SHORT);
        assert_eq!(all.press_meanwhile(|_| ())["late"], true);
        is_said_late(&mut all, "the first");
        let (request, mut other) = (all.request(), all.run.conn());
        all.takes_away("deaf");
        std::thread::sleep(Duration::from_millis(wait));
        other.send(&request);
        let reply = other.read();
        wait_until(|| !all.new().is_empty() && all.now()["renewal"] != "late");
        is_asked(&mut all, "what do you know");
        let (told, runs) = (hand_overs(&all), all.now()["background"] == 2);
        assert_eq!(told.len(), 1, "{wait} {reply}: {told:?}");
        assert_eq!(told[0].contains("The program was started again"), !runs, "{wait} {reply}: {told:?}");
        assert!(!all.waits_on_the_disk(), "{wait} {reply}");
    };
    std::thread::scope(|scope| for wait in [3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 16] { let presses = &presses; scope.spawn(move || presses(wait)); });
}

/// The host does not wait so long for the change that its programs go over in the middle of it: the one that was asked says to the next build that its conversation is empty, and no second one is started.
#[test]
fn a_new_build_goes_on_with_a_change_that_still_waits_for_its_word() {
    let mut all = Stays::with_env("slow:900", LONG, &[("LICO_RENEW_CHANGES_MS", "2500")]);
    until_said(&all.run.log, &all.session, "tick 0");
    all.gives("w1", "the first");
    let (exe, build) = older_build_with_hash(&all.folder);
    let was = all.conn.ok(json!({"op": "status"}))["build"].clone();
    all.sets("deaf", "");
    let (request, mut other) = (all.request(), all.run.conn());
    other.send(&request);
    wait_until(|| all.messages().iter().any(|m| words_of(m) == "/clear"));
    all.gives("w2", "the second");
    assert_eq!(all.conn.call(json!({"op": "host.renew", "build": was, "exe": exe, "to": build}))["renewing"], true);
    wait_upto(Duration::from_secs(40), || try_status(&all.run.socket).is_some_and(|status| status["build"] == *build).then_some(()));
    all.conn = Conn::new(&all.run.socket);
    let row = all.now();
    assert!(row["state"] == "running" && all.starts() == 1, "{} {row}", all.starts());
    all.gives("w3", "the third");
    all.takes_away("deaf");
    all.answered_in_order(&["the first", "the second", "the third"]);
    assert_eq!(all.starts(), 1);
    all.is_well();
}
