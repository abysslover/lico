//! Words that join the turn that runs (M31-P07u). Measured with the real program (agy 1.6.4) and a stand-in model on 2026-12-26: a prompt sent while another is open is given to the model at once, the
//! earlier prompt is answered `end_turn`, the background work of the turn lives on, and the turn ends with the later prompt; a prompt sent while a permission waits is refused (`-32603`), and two
//! sent before the first was taken up reach the model in any order.

use super::*;
use lico_driver::InputImage;

fn say(text: &str) -> Value {
    json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}})
}

/// The words of the prompts among the effects.
fn prompts(effects: &[Effect]) -> Vec<String> {
    sent(effects).iter().filter(|m| m["method"] == "session/prompt").map(|m| m["params"]["prompt"][0]["text"].as_str().unwrap().to_string()).collect()
}

/// A conversation whose first turn runs and was taken up, and the id of its prompt.
fn running(now: Instant) -> (Conn, Value) {
    let mut conn = Conn::new("/w".into(), None, true);
    ready(&mut conn, now);
    let first = sent(&conn.join("r1", "one", Vec::new())).remove(0);
    conn.agent(now, &say("I wait"), false);
    (conn, first["id"].clone())
}

#[test]
fn the_persons_words_go_into_the_turn_that_runs_which_ends_once_with_the_later_prompt() {
    let now = Instant::now();
    let (mut conn, first) = running(now);
    let joined = conn.join("r2", "two", Vec::new());
    assert_eq!((prompts(&joined), joined.contains(&Effect::Submitted("r2".into()))), (vec!["two".to_string()], true), "at once, not at the end of the turn");
    let second = sent(&joined)[0]["id"].clone();
    assert!(prompts(&conn.join("r3", "three", Vec::new())).is_empty(), "one at a time: the program keeps their order only then");
    let still = conn.agent(now, &say("ing\n"), false);
    assert_eq!((lines_of(&still), still.iter().any(|e| matches!(e, Effect::Observed(_)))), (vec!["I waiting".to_string()], false), "what is said while two are open may be of the earlier one");
    conn.agent(now, &say("half a line"), false);
    let closed = conn.agent(now, &reply(&first, json!({"stopReason": "end_turn"})), false);
    assert_eq!(lines_of(&closed), ["half a line"], "no line says that the turn ended");
    assert!(closed.contains(&Effect::Observed("r2".into())) && closed.contains(&Effect::Joined) && !closed.iter().any(|e| matches!(e, Effect::Turn { .. })));
    assert_eq!(prompts(&closed), ["three"], "the next goes in as soon as the one before was taken");
    let third = sent(&closed)[0]["id"].clone();
    assert!(conn.agent(now, &reply(&second, json!({"stopReason": "end_turn"})), false).contains(&Effect::Joined));
    let ended = conn.agent(now, &reply(&third, json!({"stopReason": "end_turn"})), false);
    assert_eq!((lines_of(&ended), ended.contains(&Effect::Turn { ok: true, more: false })), (vec!["[turn completed]".to_string()], true));
}

#[test]
fn words_wait_until_the_prompt_before_was_taken_up_and_an_input_that_is_a_turn_of_its_own_waits_for_the_end() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    ready(&mut conn, now);
    let first = sent(&conn.join("r1", "one", Vec::new())).remove(0);
    assert!(prompts(&conn.input("p1", "of a session")).is_empty() && prompts(&conn.join("r2", "two", Vec::new())).is_empty(), "nothing shows yet that the program took the first");
    let heard = conn.agent(now, &say("hi\n"), false);
    assert_eq!(prompts(&heard), ["two"], "the person's words, before the ones that are a turn of their own");
    let second = sent(&heard)[0]["id"].clone();
    let closed = conn.agent(now, &reply(&first["id"], json!({"stopReason": "end_turn"})), false);
    assert!(prompts(&closed).is_empty(), "the other one still waits");
    let ended = conn.agent(now, &reply(&second, json!({"stopReason": "end_turn"})), false);
    assert_eq!((prompts(&ended), ended.contains(&Effect::Turn { ok: true, more: true })), (vec!["of a session".to_string()], true));
}

#[test]
fn words_wait_for_the_answer_to_a_permission_and_go_right_after_it() {
    let now = Instant::now();
    let (mut conn, _) = running(now);
    conn.agent(now, &ask(json!(100))["msg"], false);
    assert!(prompts(&conn.join("r2", "two", Vec::new())).is_empty(), "the program refuses words while a permission waits");
    let answered = sent(&conn.answer(&json!(100), true));
    assert_eq!((answered[0]["id"].clone(), answered[1]["method"].clone()), (json!(100), json!("session/prompt")), "the answer first: {answered:?}");
}

#[test]
fn words_the_program_refuses_are_not_lost_and_are_sent_again_when_it_goes_on_or_when_its_turn_ends() {
    let now = Instant::now();
    let (mut conn, first) = running(now);
    let second = sent(&conn.join("r2", "two", Vec::new())).remove(0);
    let refused = conn.agent(now, &failure(&second["id"], -32603, "Can't add this prompt"), false);
    assert!(refused.is_empty(), "no line, no failed input and no end of a turn: {refused:?}");
    assert!(prompts(&conn.join("r3", "three", Vec::new())).is_empty(), "not before the program goes on");
    let on = conn.agent(now, &say("on\n"), false);
    assert_eq!(prompts(&on), ["two"], "again, and in order");
    let again = sent(&on)[0]["id"].clone();
    conn.agent(now, &failure(&again, -32603, "Can't add this prompt"), false);
    let ended = conn.agent(now, &reply(&first, json!({"stopReason": "end_turn"})), false);
    assert_eq!((prompts(&ended), ended.contains(&Effect::Turn { ok: true, more: true })), (vec!["two".to_string()], true), "at the latest they are the next turn");
}

#[test]
fn a_turn_that_fails_while_words_join_it_is_said_and_the_words_go_on() {
    let now = Instant::now();
    let (mut conn, first) = running(now);
    let second = sent(&conn.join("r2", "two", Vec::new())).remove(0);
    let failed = conn.agent(now, &failure(&first, -32603, "no quota"), false);
    assert_eq!(lines_of(&failed), ["I wait", "[turn failed]", "[error] no quota"]);
    assert!(failed.contains(&Effect::Joined) && !failed.iter().any(|e| matches!(e, Effect::Turn { .. })));
    let stopped = conn.interrupt();
    assert_eq!(sent(&stopped)[0]["method"], "session/cancel", "a turn still runs");
    let ended = conn.agent(now, &reply(&second["id"], json!({"stopReason": "cancelled"})), false);
    assert!(ended.contains(&Effect::Turn { ok: false, more: false }) && lines_of(&ended) == ["[turn stopped]"]);
}

fn picture(data: &str) -> InputImage {
    InputImage { mime: "image/png".into(), data: data.into(), size: 3 }
}

#[test]
fn pictures_go_before_the_words_into_the_turn_that_runs_and_are_sent_again_when_the_program_refused_them() {
    let now = Instant::now();
    let (mut conn, first) = running(now);
    let joined = conn.join("r2", "look", vec![picture("QQ=="), picture("Qg==")]);
    let with = json!([{"type": "image", "mimeType": "image/png", "data": "QQ=="}, {"type": "image", "mimeType": "image/png", "data": "Qg=="}, {"type": "text", "text": "look"}]);
    assert_eq!(sent(&joined)[0]["params"]["prompt"], with);
    conn.agent(now, &failure(&sent(&joined)[0]["id"], -32603, "a permission waits"), false);
    let ended = conn.agent(now, &reply(&first, json!({"stopReason": "end_turn"})), false);
    assert_eq!(sent(&ended)[0]["params"]["prompt"], with, "the same again, with its pictures");
}

#[test]
fn pictures_that_wait_go_over_to_the_next_host_and_a_line_of_an_earlier_one_has_none() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    ready(&mut conn, now);
    let first = sent(&conn.join("r1", "one", Vec::new())).remove(0);
    conn.join("r2", "look", vec![picture("QQ==")]);
    let mut words = conn.said().unwrap();
    let ends = reply(&first["id"], json!({"stopReason": "end_turn"}));
    let next = Conn::of(&words).unwrap().agent(now, &ends, false);
    assert_eq!(sent(&next)[0]["params"]["prompt"][0]["data"], "QQ==");
    for new in ["pictures", "can_see"] {
        words.as_object_mut().unwrap().remove(new);
    }
    let next = Conn::of(&words).unwrap().agent(now, &ends, false);
    assert_eq!(sent(&next)[0]["params"]["prompt"], json!([{"type": "text", "text": "look"}]));
}

#[test]
fn an_agy_that_takes_no_picture_is_told_that_one_came() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    let init = sent(&conn.start(now)).remove(0);
    let open = sent(&conn.agent(now, &reply(&init["id"], json!({"protocolVersion": PROTOCOL, "agentCapabilities": {"loadSession": true}})), false)).remove(0);
    conn.agent(now, &reply(&open["id"], opened_new()), false);
    let words = prompts(&conn.join("r1", "look", vec![picture("QQ==")])).remove(0);
    assert!(words.starts_with("look\n[1 picture(s) came with this"), "{words}");
}

#[test]
fn what_waited_for_the_end_of_the_turn_goes_in_when_the_agent_only_waits_for_its_own_work_and_a_shortening_still_waits() {
    let now = Instant::now();
    let (mut conn, first) = running(now);
    for (id, text) in [("p0", "/compact"), ("p1", "of a session"), ("p2", "of another")] {
        assert!(prompts(&conn.input(id, text)).is_empty(), "the agent works");
    }
    let begin = json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": {"sessionUpdate": "tool_call", "toolCallId": "b", "kind": "other", "title": "schedule", "status": "in_progress"}}});
    let usage = json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": {"sessionUpdate": "usage_update", "used": 13, "size": 100}}});
    assert!(prompts(&conn.agent(now, &begin, false)).is_empty() && prompts(&conn.agent(now, &say("Later."), false)).is_empty());
    let rests = conn.agent(now, &usage, false);
    let at = |wanted: fn(&Effect) -> bool| rests.iter().position(wanted).unwrap();
    assert_eq!(prompts(&rests), ["of a session"]);
    assert!(at(|e| matches!(e, Effect::Rests(calls) if !calls.is_empty())) < at(|e| matches!(e, Effect::Submitted(_))), "that it rests is said first");
    let second = sent(&rests)[0]["id"].clone();
    let closed = conn.agent(now, &reply(&first, json!({"stopReason": "end_turn"})), false);
    assert_eq!(prompts(&closed), ["of another"], "one after the other, in their order");
    let third = sent(&closed)[0]["id"].clone();
    conn.agent(now, &reply(&second, json!({"stopReason": "end_turn"})), false);
    assert_eq!(prompts(&conn.agent(now, &reply(&third, json!({"stopReason": "end_turn"})), false)), ["/compact"], "a turn of its own");
}
