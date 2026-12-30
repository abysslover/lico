//! A conversation that is made short in the program that runs (M36-P08), in the order that was measured with agy 1.6.5: a `/compact` is taken into the turn that is open, whose earlier prompt is answered at once; the sign
//! is written in the transcript; the end of the `/compact` prompt comes also when no summary could be made, and says nothing. The steps of the transcript are in the form of the real ones.

use super::*;
use crate::conn::{ALONE, ENDS, SETTLES, THINKS};
use crate::lives::Lives;
use crate::sign::Sign;
use lico_driver::Stand;
use std::io::Write;

const FINISHED: &str = "[turn completed]";

fn update(body: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": body}})
}

fn say(text: &str) -> Value {
    update(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}))
}

fn call(id: &str, title: &str) -> Value {
    update(json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": title, "kind": "execute", "status": "in_progress"}))
}

fn of_call(id: &str, status: &str) -> Value {
    update(json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": status}))
}

/// The words of the prompts among the effects, and the id of the last.
fn prompts(effects: &[Effect]) -> Vec<String> {
    sent(effects).iter().filter(|m| m["method"] == "session/prompt").map(|m| m["params"]["prompt"][0]["text"].as_str().unwrap().to_string()).collect()
}

fn id_of(effects: &[Effect]) -> Value {
    sent(effects).last().expect("something was sent")["id"].clone()
}

fn end(id: &Value) -> Value {
    reply(id, json!({"stopReason": "end_turn"}))
}

fn lead(text: &str) -> Option<(String, String)> {
    Some(("lead".into(), text.into()))
}

/// The effects without the messages and the lines.
fn told(effects: &[Effect]) -> Vec<Effect> {
    effects.iter().filter(|e| !matches!(e, Effect::Send(_) | Effect::Rec(_))).cloned().collect()
}

fn open(now: Instant) -> Conn {
    let mut conn = Conn::new("/w".into(), None, true);
    ready(&mut conn, now);
    conn
}

/// A turn with a command in the background, which the program waits for; the id of its prompt.
fn at_work(now: Instant) -> (Conn, Value) {
    let mut conn = open(now);
    let first = id_of(&conn.join("r1", "one", Vec::new()));
    conn.agent(now, &call("bg", "make all"), false);
    conn.agent(now, &say("I wait."), false);
    conn.agent(now, &update(json!({"sessionUpdate": "usage_update", "used": 13, "size": 100})), false);
    (conn, first)
}

#[test]
fn it_goes_into_the_open_turn_and_the_words_of_the_host_follow_on_the_sign_before_what_waited() {
    let now = Instant::now();
    let (mut conn, first) = at_work(now);
    assert_eq!(conn.stand(), Stand { holds: true, runs: true, asks: false, not_shortened: false });
    let out = conn.shorten();
    assert_eq!((prompts(&out), told(&out).len()), (vec![ALONE.to_string()], 0), "at once and alone; it is no input of anybody");
    assert!(conn.watches());
    let ours = id_of(&out);
    let closed = conn.agent(now, &end(&first), false);
    assert_eq!((told(&closed), lines_of(&closed)), (vec![Effect::Passed], vec![]), "no turn ended and nobody's words joined");
    assert!(told(&conn.input("r2", "two")).is_empty() && told(&conn.join("r3", "three", Vec::new())).is_empty(), "nothing else is sent until it is known how it went");
    assert!(told(&conn.input("r4", "/compact")).is_empty());
    let signed = conn.signed(now);
    assert_eq!(told(&signed), [Effect::Unsent("r4".into()), Effect::Shortened { done: true, open: true }], "a short conversation needs no /compact");
    assert!(prompts(&signed).is_empty(), "the host says first how it goes on");
    let goes = conn.goes_on(lead("the hand-over"));
    assert_eq!((prompts(&goes), told(&goes)), (vec!["the hand-over".to_string()], vec![Effect::Submitted("lead".into()), Effect::Rests(Vec::new())]));
    let closed = conn.agent(now, &end(&ours), false);
    assert_eq!(told(&closed)[..2], [Effect::Observed("lead".into()), Effect::Passed], "the hand-over settles nobody's answer");
    assert_eq!(prompts(&closed), ["three"], "then what was to go into the turn");
    let last = id_of(&closed);
    let joined = conn.agent(now, &end(&id_of(&goes)), false);
    assert!(joined.contains(&Effect::Joined) && !conn.stand().not_shortened);
    conn.agent(now, &of_call("bg", "completed"), false);
    let over = conn.agent(now, &end(&last), false);
    assert_eq!((lines_of(&over), over.contains(&Effect::Turn { ok: true, more: true }), prompts(&over)), (vec![FINISHED.to_string()], true, vec!["two".to_string()]), "one end of the turn, and the next in its order");
}

#[test]
fn the_end_of_its_prompt_is_no_sign_and_without_one_the_turn_goes_on_with_the_word_of_the_host() {
    let now = Instant::now();
    let (mut conn, first) = at_work(now);
    let ours = id_of(&conn.shorten());
    conn.agent(now, &end(&first), false);
    conn.agent(now, &say("\n⚠ agent executor error: pre-invocation hook: context summarization: Error 500\n"), false);
    let ended = conn.agent(now, &end(&ours), false);
    assert!(told(&ended).is_empty() && lines_of(&ended).is_empty(), "it is not known yet: {ended:?}");
    assert_eq!(conn.due(), Some(now + SETTLES));
    assert!(told(&conn.expired(now + SETTLES / 2)).is_empty());
    let failed = conn.expired(now + SETTLES);
    assert_eq!(told(&failed), [Effect::Passed, Effect::Shortened { done: false, open: true }]);
    assert!(conn.stand().not_shortened && conn.stand().runs);
    let goes = conn.goes_on(lead("go on"));
    assert_eq!(prompts(&goes), ["go on"], "the program closed the turn: it is a new prompt of the same turn");
    let answers = |conn: &mut Conn| {
        conn.agent(now, &say("I wait."), false);
        conn.agent(now, &update(json!({"sessionUpdate": "usage_update", "used": 13, "size": 100})), false);
    };
    answers(&mut conn);
    assert!(conn.stand().not_shortened, "the words of the host are no reason to try it again");
    let before = id_of(&goes);
    let goes = conn.join("r2", "two", Vec::new());
    assert!(conn.stand().not_shortened);
    conn.agent(now, &end(&before), false);
    answers(&mut conn);
    assert!(!conn.stand().not_shortened, "it has answered what was said to it since, and waits for its command again");
    let over = conn.agent(now, &end(&id_of(&goes)), false);
    assert!(over.contains(&Effect::Turn { ok: true, more: false }) && !conn.stand().not_shortened, "it may be tried again");
    // a sign that is a little late still counts
    let (mut conn, first) = at_work(now);
    let ours = id_of(&conn.shorten());
    conn.agent(now, &end(&first), false);
    conn.agent(now, &end(&ours), false);
    assert_eq!(told(&conn.signed(now + SETTLES / 2)), [Effect::Passed, Effect::Shortened { done: true, open: true }]);
    assert_eq!((prompts(&conn.goes_on(lead("the hand-over"))), conn.due()), (vec!["the hand-over".to_string()], None));
    // with nothing to say the turn is over
    let (mut conn, first) = at_work(now);
    let ours = id_of(&conn.shorten());
    conn.agent(now, &end(&first), false);
    conn.agent(now, &end(&ours), false);
    conn.expired(now + SETTLES);
    let over = conn.goes_on(None);
    assert_eq!((lines_of(&over), over.contains(&Effect::Turn { ok: true, more: false })), (vec![FINISHED.to_string()], true));
}

#[test]
fn a_turn_that_the_person_stops_is_not_gone_on_with() {
    let now = Instant::now();
    let (mut conn, first) = at_work(now);
    let ours = id_of(&conn.shorten());
    conn.agent(now, &end(&first), false);
    conn.input("r2", "two");
    conn.interrupt();
    conn.signed(now);
    assert!(prompts(&conn.goes_on(lead("the hand-over"))).is_empty(), "it stands before what waits, and that waits for the end of the turn");
    let over = conn.agent(now, &reply(&ours, json!({"stopReason": "cancelled"})), false);
    assert_eq!((over.contains(&Effect::Turn { ok: false, more: true }), prompts(&over)), (true, vec!["the hand-over\ntwo".to_string()]));
}

#[test]
fn with_no_turn_open_it_is_no_turn_and_the_host_is_told_when_its_prompt_is_answered() {
    let now = Instant::now();
    let mut conn = open(now);
    assert_eq!(conn.stand(), Stand::default(), "a program that was just started holds nothing");
    let first = id_of(&conn.join("r1", "one", Vec::new()));
    conn.agent(now, &call("d", "watcher --daemon"), false);
    conn.agent(now, &end(&first), false);
    assert_eq!(conn.stand(), Stand { holds: true, runs: true, ..Stand::default() }, "its call stays open when the turn has ended");
    let ours = id_of(&conn.shorten());
    assert!(told(&conn.signed(now)).is_empty());
    let done = conn.agent(now, &end(&ours), false);
    assert_eq!((told(&done), lines_of(&done)), (vec![Effect::Passed, Effect::Shortened { done: true, open: false }], vec![]), "no line and no end of a turn");
    assert!(conn.goes_on(None).is_empty());
    assert_eq!(prompts(&conn.join("r2", "two", Vec::new())), ["two"]);
    // nothing comes: it is a turn that is open
    let mut conn = open(now);
    conn.shorten();
    conn.signed(now);
    assert!(told(&conn.expired(now + SETTLES)).is_empty(), "the model thinks about its line");
    assert_eq!(told(&conn.expired(now + THINKS)), [Effect::Shortened { done: true, open: true }]);
    assert_eq!(prompts(&conn.goes_on(lead("the hand-over"))), ["the hand-over"]);
    // it fails: the conversation is as it was
    let mut conn = open(now);
    let ours = id_of(&conn.shorten());
    conn.agent(now, &end(&ours), false);
    assert_eq!(told(&conn.expired(now + SETTLES)), [Effect::Passed, Effect::Shortened { done: false, open: false }]);
    conn.goes_on(None);
    assert!(conn.stand().not_shortened);
    let next = id_of(&conn.join("r2", "two", Vec::new()));
    assert!(conn.stand().not_shortened);
    conn.agent(now, &end(&next), false);
    assert!(!conn.stand().not_shortened, "something was said to it since, and has its answer");
}

#[test]
fn a_compact_of_the_person_is_told_as_done_only_with_the_sign() {
    let now = Instant::now();
    for (sign, blind) in [(Some(true), false), (Some(false), false), (None, false), (None, true)] {
        let mut conn = open(now);
        conn.blind(blind);
        let id = id_of(&conn.input("r1", "/compact keep the names"));
        assert!(conn.watches());
        let mut all = Vec::new();
        if sign == Some(true) { all.extend(conn.signed(now)); } // (it is written before the answer comes)
        all.extend(conn.agent(now, &end(&id), false));
        if sign == Some(false) { all.extend(conn.signed(now)); }
        if sign.is_none() {
            assert!(told(&all).is_empty(), "nothing is said before it is known");
            all.extend(conn.expired(now + SETTLES));
        }
        let word = if sign.is_some() { Effect::Compacted } else { Effect::NotCompacted { blind } };
        assert_eq!(told(&all), [Effect::Observed("r1".into()), word, Effect::Turn { ok: true, more: false }]);
        assert_eq!((lines_of(&all), conn.stand().not_shortened), (vec![FINISHED.to_string()], sign.is_none()));
    }
    // one that fails says so itself, and nothing is claimed
    let mut conn = open(now);
    let id = id_of(&conn.input("r1", "/compact"));
    let failed = conn.agent(now, &failure(&id, -32603, "no"), false);
    assert_eq!(told(&failed), [Effect::Failed("r1".into()), Effect::Turn { ok: false, more: false }]);
    // the host asks while the one of the person runs: that one does it
    let mut conn = open(now);
    let id = id_of(&conn.input("r1", "/compact"));
    assert!(conn.shorten().is_empty());
    conn.agent(now, &end(&id), false);
    let done = conn.signed(now);
    assert_eq!(told(&done), [Effect::Observed("r1".into()), Effect::Compacted, Effect::Unsent(String::new()), Effect::Turn { ok: true, more: false }, Effect::Shortened { done: true, open: false }]);
    assert!(prompts(&conn.goes_on(None)).is_empty() && !conn.watches());
}

/// `k4.wait`, `k4.again`: the program answers the prompt of a `/compact` only when its command in the background has ended.
#[test]
fn a_compact_of_the_person_is_over_with_its_sign_and_words_go_into_its_turn_from_then_on() {
    let now = Instant::now();
    let mut conn = open(now);
    let first = id_of(&conn.join("r1", "one", Vec::new()));
    conn.agent(now, &call("bg", "make all"), false);
    conn.agent(now, &end(&first), false);
    let id = id_of(&conn.input("r2", "/compact"));
    assert!(prompts(&conn.join("r3", "three", Vec::new())).is_empty());
    let signed = conn.signed(now);
    assert_eq!((told(&signed), prompts(&signed)), (vec![Effect::Observed("r2".into()), Effect::Compacted, Effect::Submitted("r3".into())], vec!["three".to_string()]));
    conn.agent(now, &end(&id), false);
    conn.agent(now, &of_call("bg", "completed"), false);
    let over = conn.agent(now, &end(&id_of(&signed)), false);
    assert_eq!((told(&over), lines_of(&over)), (vec![Effect::Turn { ok: true, more: false }], vec![FINISHED.to_string()]), "it is said once that it was made short");
    // the host asks meanwhile: its words go into that turn, and nothing of its own is sent
    let mut conn = open(now);
    let id = id_of(&conn.input("r1", "/compact"));
    conn.shorten();
    let signed = conn.signed(now);
    assert_eq!(told(&signed), [Effect::Observed("r1".into()), Effect::Compacted, Effect::Unsent(String::new()), Effect::Shortened { done: true, open: true }]);
    let goes = conn.goes_on(lead("the hand-over"));
    assert_eq!(prompts(&goes), ["the hand-over"]);
    assert_eq!(told(&conn.agent(now, &end(&id), false)), [Effect::Observed("lead".into()), Effect::Passed], "nobody's words");
    assert_eq!(told(&conn.agent(now, &end(&id_of(&goes)), false)), [Effect::Turn { ok: true, more: false }]);
}

/// `k3.fail`: after a summary that failed the program asks for it again with its next question to the model.
#[test]
fn a_sign_that_comes_long_after_one_that_failed_is_told_too() {
    let now = Instant::now();
    let fails = |conn: &mut Conn| {
        let ours = id_of(&conn.shorten());
        conn.agent(now, &end(&ours), false);
        conn.expired(now + SETTLES);
        ours
    };
    let (mut conn, first) = at_work(now);
    let ours = id_of(&conn.shorten());
    conn.agent(now, &end(&first), false);
    conn.agent(now, &end(&ours), false);
    conn.expired(now + SETTLES);
    let goes = conn.goes_on(lead("go on"));
    assert!(conn.watches() && !conn.awaits(), "it is looked for, and nothing waits for it");
    let mut conn = Conn::of(&conn.said().unwrap()).unwrap();
    assert!(conn.watches() && !conn.awaits(), "in the next build of the host too");
    assert_eq!(told(&conn.signed(now)), [Effect::Shortened { done: true, open: true }]);
    assert!(!conn.watches() && !conn.stand().not_shortened);
    assert_eq!(prompts(&conn.join("r2", "two", Vec::new())), Vec::<String>::new(), "the words of the host come first");
    conn.agent(now, &say("on\n"), false);
    assert_eq!(prompts(&conn.goes_on(lead("the hand-over"))), ["the hand-over"]);
    assert!(conn.signed(now).is_empty() && conn.agent(now, &end(&id_of(&goes)), false).contains(&Effect::Passed), "nobody's words went into the turn");
    // no turn is open
    let mut conn = open(now);
    fails(&mut conn);
    conn.goes_on(None);
    assert_eq!(told(&conn.signed(now)), [Effect::Shortened { done: true, open: false }]);
    // the one of the person: it is said; and one that is sent again is the one that is looked for
    let mut conn = open(now);
    let id = id_of(&conn.input("r1", "/compact"));
    conn.agent(now, &end(&id), false);
    assert!(told(&conn.expired(now + SETTLES)).contains(&Effect::NotCompacted { blind: false }));
    assert_eq!((told(&conn.signed(now)), conn.watches()), (vec![Effect::Compacted], false));
    let mut conn = open(now);
    fails(&mut conn);
    conn.goes_on(None);
    conn.input("r1", "/compact");
    assert_eq!(told(&conn.signed(now)), [Effect::Observed("r1".into()), Effect::Compacted]);
}

/// The one line that the model says after the sign, as the program told it: in `k4.again` the count of the tokens came before the words, in other runs after them.
#[test]
fn with_no_turn_open_the_host_waits_for_the_line_that_the_model_says_after_the_sign() {
    let now = Instant::now();
    let used = update(json!({"sessionUpdate": "usage_update", "used": 13, "size": 100}));
    let at = |seconds: u64| now + Duration::from_secs(seconds);
    let short = || {
        let mut conn = open(now);
        let id = id_of(&conn.shorten());
        conn.signed(now);
        (conn, id)
    };
    let done = |open: bool| Effect::Shortened { done: true, open };
    // a slow line: the prompt is answered behind it, and no turn was open
    let (mut conn, id) = short();
    let line = conn.agent(at(8), &say("Continued by Lico\n"), false);
    assert_eq!(line.iter().filter(|e| matches!(e, Effect::Rec(Rec::Note(text)) if text == "[after the summary] Continued by Lico")).count(), 1, "in the record, and nobody's answer: {line:?}");
    conn.agent(at(8), &used, false);
    assert_eq!(told(&conn.agent(at(8), &end(&id), false)), [Effect::Passed, done(false)]);
    // it has said its line and waits for its command: a turn is open
    for order in [[used.clone(), say("On.")], [say("On."), used.clone()]] {
        let (mut conn, _) = short();
        order.iter().for_each(|message| assert!(!told(&conn.agent(at(8), message, false)).contains(&done(true))));
        assert!(conn.due() > Some(at(8)) && conn.due() < Some(at(12)), "{:?}", conn.due().map(|due| due - now));
        assert_eq!(told(&conn.expired(at(12))).last(), Some(&done(true)));
    }
    // it works on without the words of the host: they go in now
    let (mut conn, _) = short();
    assert_eq!(told(&conn.agent(at(8), &call("c", "make"), false)).last(), Some(&done(true)));
}

/// `k3.fail`: `⚠ agent executor error: ...` is a line of the program, and no answer to whoever asked in this turn.
#[test]
fn the_line_that_a_summary_failed_is_no_word_of_the_model() {
    let now = Instant::now();
    let (mut conn, first) = at_work(now);
    let ours = id_of(&conn.shorten());
    conn.agent(now, &end(&first), false);
    conn.agent(now, &say("my answer\n"), false).iter().for_each(|e| assert!(!matches!(e, Effect::Rec(Rec::Note(_)))));
    conn.agent(now, &say("\n⚠ agent executor error: pre-invocation hook: context summarization: Error 500, status: INTERNAL"), false);
    conn.agent(now, &end(&ours), false);
    let failed = conn.expired(now + SETTLES);
    let kinds: Vec<bool> = failed.iter().filter_map(|e| if let Effect::Rec(rec) = e { Some(matches!(rec, Rec::Note(_)) && rec.text().contains("executor error")) } else { None }).collect();
    assert_eq!(kinds, [true], "{failed:?}");
}

/// The step that runs is finished before the summary, and its end is on another way than the sign: what it gave is told first, also when the sign is read before it.
#[test]
fn a_sign_that_is_read_before_the_end_of_the_step_waits_for_it() {
    let now = Instant::now();
    let at_a_step = || {
        let mut conn = open(now);
        conn.join("r1", "one", Vec::new());
        conn.agent(now, &call("step", "make parts"), false);
        conn.shorten();
        assert!(!conn.is_due(now, None) && !conn.sees(now), "the step has not ended");
        conn
    };
    let mut conn = at_a_step();
    assert!(!conn.is_due(now, Some(&of_call("step", "completed"))), "its end was written before the sign");
    assert!(conn.said().and_then(|said| Conn::of(&said)).unwrap().is_due(now + ENDS * 2, None), "another build of the host does not look at that sign again");
    conn.agent(now, &of_call("step", "completed"), false);
    assert!(conn.is_due(now, None));
    assert_eq!(told(&conn.signed(now)), [Effect::Shortened { done: true, open: true }]);
    assert!(!conn.is_due(now + ENDS, None), "once");
    // what the model says and does is behind the sign, and an end that never comes is not waited for
    let conn = at_a_step();
    assert!(conn.is_due(now, Some(&say("I go on."))) && conn.is_due(now, Some(&call("next", "ls"))));
    assert!(conn.due() == Some(now + ENDS) && conn.is_due(now + ENDS, None));
    // a command in the background is no step: its turn only waits
    let (mut conn, _) = at_work(now);
    conn.shorten();
    assert!(conn.sees(now));
}

#[test]
fn a_question_that_was_asked_before_it_was_taken_up_is_answered_by_the_person_and_the_words_of_the_host_follow() {
    let now = Instant::now();
    for signed in [true, false] {
        let (mut conn, first) = at_work(now);
        let ours = id_of(&conn.shorten());
        conn.agent(now, &call("q", "Run ask_question"), false);
        conn.agent(now, &say("\nWhich way?\n- [1] left\n"), false);
        conn.agent(now, &end(&first), false);
        conn.agent(now, &end(&ours), false);
        let effects = if signed { conn.signed(now) } else { conn.expired(now + SETTLES) };
        assert!(told(&effects).contains(&Effect::Shortened { done: signed, open: true }) && conn.stand().asks);
        let goes = conn.goes_on(lead("the words of the host"));
        assert!(prompts(&goes).is_empty(), "they would be the answer");
        assert_eq!((goes.contains(&Effect::Turn { ok: true, more: false }), lines_of(&goes)), (true, vec![FINISHED.to_string()]), "nothing goes on before the person answers: {goes:?}");
        assert_eq!(goes.contains(&Effect::Unsent("lead".into())), !signed);
        let answer = conn.join("r2", "left", Vec::new());
        assert_eq!(prompts(&answer), ["left"], "alone");
        let behind = conn.agent(now, &of_call("q", "completed"), false);
        assert_eq!(prompts(&behind), if signed { vec!["the words of the host".to_string()] } else { Vec::new() });
    }
}

#[test]
fn a_turn_that_ended_with_a_question_goes_on_with_nothing_that_waits() {
    let now = Instant::now();
    let mut conn = open(now);
    let first = id_of(&conn.join("r1", "one", Vec::new()));
    conn.input("r2", "/compact");
    conn.agent(now, &call("q", "Run ask_question"), false);
    let over = conn.agent(now, &end(&first), false);
    assert!(over.contains(&Effect::Turn { ok: true, more: false }), "the session waits for the person: {over:?}");
}

/// The program refuses what comes while it asks: those words, and what the host names, were written before the question was seen.
#[test]
fn only_what_was_written_after_the_question_is_the_answer() {
    let now = Instant::now();
    for refused in [true, false] {
        let mut conn = open(now);
        let first = id_of(&conn.join("r1", "one", Vec::new()));
        conn.agent(now, &call("q", "Run ask_question"), false);
        if refused {
            let id = id_of(&conn.join("r2", "two", Vec::new()));
            conn.agent(now, &failure(&id, -32603, "the running prompt is waiting for a permission or question answer"), false);
        } else {
            conn.no_answers(vec!["r2".into()]);
        }
        let over = conn.agent(now, &end(&first), false);
        assert!(over.contains(&Effect::Turn { ok: true, more: false }) && prompts(&over).is_empty(), "{over:?}");
        let mut conn = Conn::of(&conn.said().unwrap()).unwrap();
        if !refused {
            assert!(prompts(&conn.join("r2", "two", Vec::new())).is_empty(), "it comes only now, and was written before");
        }
        let answer = conn.join("r3", "left", Vec::new());
        assert_eq!(prompts(&answer), ["left"]);
        assert_eq!(prompts(&conn.agent(now, &of_call("q", "completed"), false)), ["two"], "behind the answer");
    }
}

#[test]
fn the_compact_of_the_host_that_is_stopped_or_refused_with_no_turn_open_is_no_end_of_a_turn() {
    let now = Instant::now();
    for refused in [true, false] {
        let mut conn = open(now);
        let id = id_of(&conn.shorten());
        if !refused { conn.interrupt(); }
        let answer = if refused { failure(&id, -32603, "no") } else { reply(&id, json!({"stopReason": "cancelled"})) };
        let over = conn.agent(now, &answer, false);
        assert_eq!((told(&over), lines_of(&over)), (vec![Effect::Passed, Effect::Shortened { done: false, open: false }], vec![]), "nobody asked for a turn, and nobody is answered");
        conn.goes_on(None);
        assert_eq!((prompts(&conn.join("r1", "one", Vec::new())), conn.said().unwrap()["shorter"]["stops"].take()), (vec!["one".to_string()], json!(false)));
    }
}

#[test]
fn it_waits_for_the_answer_to_a_permission_and_is_sent_again_when_the_program_refused_it() {
    let now = Instant::now();
    let (mut conn, first) = at_work(now);
    conn.agent(now, &ask_with(json!("p1"), options())["msg"], false);
    assert!(conn.shorten().is_empty(), "the program would refuse it");
    let answered = conn.answer(&json!("p1"), true);
    assert_eq!(prompts(&answered), [ALONE]);
    // it asked just before: the prompt is refused, and goes when the program goes on
    let refused = conn.agent(now, &failure(&id_of(&answered), -32603, "the running prompt is waiting for a permission or question answer"), false);
    assert!(told(&refused).is_empty() && lines_of(&refused).is_empty() && !conn.watches());
    let again = conn.agent(now, &say("on\n"), false);
    assert_eq!(prompts(&again), [ALONE]);
    conn.agent(now, &end(&first), false);
    assert!(told(&conn.signed(now)).contains(&Effect::Shortened { done: true, open: true }));
}

#[test]
fn a_question_gets_the_words_of_the_person_and_never_a_compact() {
    let now = Instant::now();
    let mut conn = open(now);
    let first = id_of(&conn.join("r1", "one", Vec::new()));
    conn.agent(now, &call("q", "Run ask_question"), false);
    conn.agent(now, &of_call("q", "pending"), false);
    conn.agent(now, &say("\nWhich way?\n- [1] left\n- [2] right\n"), false);
    conn.agent(now, &end(&first), false);
    assert_eq!(conn.stand(), Stand { holds: true, runs: false, asks: true, not_shortened: false });
    assert!(conn.shorten().is_empty() && prompts(&conn.input("r2", "/compact")).is_empty());
    let answer = conn.join("r3", "left", Vec::new());
    assert_eq!(prompts(&answer), ["left"]);
    assert!(prompts(&conn.join("r4", "and quickly", Vec::new())).is_empty());
    conn.agent(now, &of_call("q", "in_progress"), false);
    let goes = conn.agent(now, &of_call("q", "completed"), false);
    assert_eq!((prompts(&goes), conn.stand().asks), (vec![ALONE.to_string()], false), "the question is answered");
    // without the wish of the host the one of the person is a turn of its own behind the answer
    let mut conn = open(now);
    let first = id_of(&conn.join("r1", "one", Vec::new()));
    conn.agent(now, &call("q", "Run ask_question"), false);
    conn.agent(now, &end(&first), false);
    conn.input("r2", "/compact");
    let answer = conn.join("r3", "left", Vec::new());
    conn.agent(now, &of_call("q", "completed"), false);
    assert_eq!((prompts(&answer), prompts(&conn.agent(now, &end(&id_of(&answer)), false))), (vec!["left".to_string()], vec!["/compact".to_string()]));
}

#[test]
fn a_turn_that_the_person_stops_meanwhile_is_stopped_and_nothing_was_made_short() {
    let now = Instant::now();
    let (mut conn, first) = at_work(now);
    let ours = id_of(&conn.shorten());
    conn.agent(now, &end(&first), false);
    conn.interrupt();
    let over = conn.agent(now, &reply(&ours, json!({"stopReason": "cancelled"})), false);
    assert_eq!((told(&over), lines_of(&over)), (vec![Effect::Turn { ok: false, more: false }, Effect::Shortened { done: false, open: false }], vec!["[turn stopped]".to_string()]));
    assert!(!conn.stand().runs, "the program ends what ran beside the turn");
    assert!(prompts(&conn.goes_on(None)).is_empty() && prompts(&conn.join("r2", "two", Vec::new())) == ["two"]);
}

#[test]
fn it_goes_over_to_another_build_of_the_host_at_any_moment_of_it() {
    let now = Instant::now();
    let over = |conn: &Conn| {
        let words = conn.said().unwrap();
        let next = Conn::of(&words).unwrap();
        assert_eq!((next.said().unwrap(), next.stand(), next.watches()), (words, conn.stand(), conn.watches()));
        next
    };
    let (mut conn, first) = at_work(now);
    conn.agent(now, &ask_with(json!("p1"), options())["msg"], false);
    conn.shorten();
    let mut conn = over(&conn);
    let ours = id_of(&conn.answer(&json!("p1"), true));
    let mut conn = over(&conn);
    assert_eq!(told(&conn.agent(now, &end(&first), false)), [Effect::Passed]);
    conn.agent(now, &end(&ours), false);
    let mut conn = over(&conn);
    assert!(conn.due().is_some());
    assert_eq!(told(&conn.signed(now)), [Effect::Passed, Effect::Shortened { done: true, open: true }]);
    // of a build that knew nothing of it: something may run, and a `/compact` that is out is watched
    let (conn, _) = at_work(now);
    let mut words = conn.said().unwrap();
    for name in ["lives", "shorter"] { words.as_object_mut().unwrap().remove(name); }
    assert!(Conn::of(&words).unwrap().stand().holds);
    let mut conn = open(now);
    conn.input("r1", "/compact");
    let mut words = conn.said().unwrap();
    words.as_object_mut().unwrap().remove("shorter");
    assert!(Conn::of(&words).unwrap().watches());
}

#[test]
fn what_would_end_with_the_program_is_known_from_its_calls_and_from_what_it_was_told() {
    let mut lives = Lives::default();
    assert!(!lives.holds());
    lives.hears(&of_call("x", "in_progress"));
    assert!(!lives.holds(), "a call nobody was told of");
    lives.hears(&call("t", "Run schedule"));
    assert!(lives.runs());
    lives.hears(&of_call("t", "completed"));
    assert!(!lives.holds() && !lives.runs());
    for title in ["Run invoke_subagent", "Run manage_subagents", "Run swarm"] {
        let mut lives = Lives::default();
        lives.hears(&call("h", title));
        lives.hears(&of_call("h", "completed"));
        lives.cancelled();
        assert!(lives.holds() && !lives.runs(), "{title}: the call ends and the helper lives");
        assert!(Lives::of(&lives.said()).holds());
    }
    for (text, holds) in [("/goal ship it", true), ("/swarm\n[from lico | 10:00 | new context]", true), ("look at /goal", false), ("/goals", false)] {
        let mut lives = Lives::default();
        lives.told(text);
        assert_eq!(lives.holds(), holds, "{text}");
    }
    let mut many = Lives::default();
    (0..300).for_each(|n| many.hears(&call(&format!("c{n}"), "sleep")));
    (0..300).for_each(|n| many.hears(&of_call(&format!("c{n}"), "completed")));
    assert!(many.holds(), "more than are kept: it holds something for good");
    assert!(Lives::of(&Value::Null).holds(), "nobody knows");
}

#[test]
fn only_a_step_that_was_written_after_the_prompt_is_the_sign() {
    let dir = std::env::temp_dir().join(format!("lico_agy_sign_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("transcript.jsonl");
    assert!(Sign::after(&path).is_none(), "nothing can be seen here");
    let checkpoint = json!({"step_index": 13, "source": "SYSTEM", "type": "CHECKPOINT", "status": "DONE", "created_at": "2026-12-29T08:40:02Z", "content": "# Resuming from a compaction"}).to_string();
    let person = json!({"step_index": 14, "source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE", "content": "what is a \"type\":\"CHECKPOINT\"?"}).to_string();
    std::fs::write(&path, format!("{checkpoint}\n")).unwrap();
    let mut sign = Sign::after(&path).unwrap();
    let write = |text: &str| std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(text.as_bytes()).unwrap();
    assert!(!sign.is_there(), "one of an earlier time");
    write(&format!("{person}\nno JSON CHECKPOINT\n"));
    assert!(!sign.is_there(), "the word alone is none");
    let (head, tail) = checkpoint.split_at(40);
    write(head);
    assert!(!sign.is_there(), "it is being written");
    write(&format!("{tail}\n{person}\n"));
    let mut next = Sign::from(&path, sign.at);
    assert!(sign.is_there() && next.is_there() && !sign.is_there(), "once, and for the next build of the host too");
    std::fs::write(&path, format!("{checkpoint}\n")).unwrap();
    assert!(!sign.is_there(), "another file in its place says nothing");
    std::fs::remove_dir_all(&dir).unwrap();
}
