//! The note of the host to the program (M25-P39): the block of embedded context that goes in front of the words of the first prompt after a start, once, and only to a program that says it takes one.
//! The conversation is tried here without a process, as the rest of `tests.rs`; the real program was measured by `python -m lico_measure place-measure`.

use super::*;

fn the_note() -> Value {
    json!({"type": "resource", "resource": {"uri": "lico://note/place", "mimeType": "text/plain", "text": "Lico note: this session is in the Bots place."}})
}

#[test]
fn the_note_of_the_host_goes_once_with_the_first_prompt_in_front_of_the_words_of_the_person() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    conn.set_note(Some("Lico note: this session is in the Bots place.".into()));
    ready(&mut conn, now);
    let first = conn.input("r1", "hello");
    assert_eq!(sent(&first)[0]["params"]["prompt"], json!([the_note(), {"type": "text", "text": "hello"}]), "the block of embedded context first, then the words of the person, unchanged");
    let first_id = sent(&first)[0]["id"].clone();
    let ended = conn.agent(now, &reply(&first_id, json!({"stopReason": "end_turn"})), false);
    assert!(ended.contains(&Effect::Turn { ok: true, more: false }));
    let second = conn.input("r2", "again");
    assert_eq!(sent(&second)[0]["params"]["prompt"], json!([{"type": "text", "text": "again"}]), "the program has the note in its conversation: it is not given again");
}

#[test]
fn inputs_that_waited_for_the_conversation_to_open_give_the_note_to_the_first_only_and_a_stored_conversation_is_given_it_too() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    conn.set_note(Some("Lico note: this session is in the Bots place.".into()));
    assert!(conn.input("r1", "one").is_empty() && conn.input("r2", "two").is_empty());
    let opened = ready(&mut conn, now);
    let prompts: Vec<Value> = sent(&opened).into_iter().filter(|m| method_of(m) == "session/prompt").collect();
    assert_eq!(prompts.len(), 1, "one prompt is in flight");
    assert_eq!(prompts[0]["params"]["prompt"], json!([the_note(), {"type": "text", "text": "one"}]));
    let ended = conn.agent(now, &reply(&prompts[0]["id"], json!({"stopReason": "end_turn"})), false);
    assert_eq!(sent(&ended)[0]["params"]["prompt"], json!([{"type": "text", "text": "two"}]), "the next input in the queue has no note");
    // a conversation brought back (a move, a restart) is given the note of its new place with its first prompt
    let mut stored = Conn::new("/w".into(), Some("old-1".into()), true);
    stored.set_note(Some("Lico note: this session is in the Bots place.".into()));
    let (open, _) = after_initialize(&mut stored, now, true, true);
    assert_eq!(method_of(&open), "session/resume");
    stored.agent(now, &reply(&open["id"], Value::Null), false);
    let back = stored.input("r1", "again");
    assert_eq!((sent(&back)[0]["params"]["sessionId"].as_str(), &sent(&back)[0]["params"]["prompt"]), (Some("old-1"), &json!([the_note(), {"type": "text", "text": "again"}])));
    // no note, no block: what a session in a folder gets
    let mut plain = Conn::new("/w".into(), None, true);
    plain.set_note(None);
    ready(&mut plain, now);
    assert_eq!(sent(&plain.input("r1", "hi"))[0]["params"]["prompt"], json!([{"type": "text", "text": "hi"}]));
    // a program that does not say that it takes embedded context is sent none: its prompt stays plain words
    let mut bare = Conn::new("/w".into(), None, true);
    bare.set_note(Some("Lico note: this session is in the Bots place.".into()));
    let init = sent(&bare.start(now)).remove(0);
    let mut caps = initialized(true, true);
    caps["agentCapabilities"]["promptCapabilities"] = json!({"image": true});
    let open = sent(&bare.agent(now, &reply(&init["id"], caps), false)).remove(0);
    bare.agent(now, &reply(&open["id"], opened_new()), false);
    assert_eq!(sent(&bare.input("r1", "hi"))[0]["params"]["prompt"], json!([{"type": "text", "text": "hi"}]));
}

#[test]
fn a_prompt_the_program_refused_gives_the_note_back_and_one_it_took_up_does_not() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    conn.set_note(Some("Lico note: this session is in the Bots place.".into()));
    ready(&mut conn, now);
    let first = sent(&conn.input("r1", "one")).remove(0);
    let refused = conn.agent(now, &failure(&first["id"], -32000, "Authentication required"), false);
    assert!(refused.contains(&Effect::Failed("r1".into())), "the input was never taken up: {refused:?}");
    let second = conn.input("r2", "two");
    assert_eq!(sent(&second)[0]["params"]["prompt"], json!([the_note(), {"type": "text", "text": "two"}]), "the program never had the note, so the next prompt gives it");
    // a prompt the program took up (a word of the turn came) had the note in its conversation, whatever came after
    let id = sent(&second)[0]["id"].clone();
    let heard = conn.agent(now, &json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": {"sessionUpdate": "tool_call", "toolCallId": "c1", "status": "pending"}}}), false);
    assert!(heard.contains(&Effect::Observed("r2".into())), "the program took the second prompt up");
    conn.agent(now, &failure(&id, -32603, "internal"), false);
    assert_eq!(sent(&conn.input("r3", "three"))[0]["params"]["prompt"], json!([{"type": "text", "text": "three"}]), "a prompt that was taken up keeps its note in the conversation");
}
