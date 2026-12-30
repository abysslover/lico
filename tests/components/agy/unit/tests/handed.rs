//! A conversation that goes on in another build of the host (M31-P12): the words of it, and what comes next is what would have come.

use super::*;

pub(super) fn pipes() -> lico_procs::Pipes {
    let (output, input) = std::io::pipe().unwrap();
    lico_procs::pipes(input, output).0
}

fn say(text: &str) -> Value {
    json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}})
}

#[test]
fn a_conversation_said_in_words_goes_on_in_the_middle_of_its_turn() {
    let now = Instant::now();
    let mut one = Conn::new("/w".into(), None, true);
    assert!(one.said().is_none(), "nothing is open");
    ready(&mut one, now);
    let first = sent(&one.join("r1", "one", Vec::new()))[0]["id"].clone();
    one.agent(now, &say("a line\n"), false);
    let asks = one.agent(now, &ask_with(json!("p1"), json!([{"optionId": "a", "name": "Yes", "kind": "allow_once"}]))["msg"], false);
    assert!(asks.iter().any(|e| matches!(e, Effect::Approval(_))));
    one.agent(now, &say("half "), false);
    one.input("r2", "two");
    one.join("r3", "three", Vec::new());
    let words = one.said().unwrap();
    let mut two = Conn::of(&words).unwrap();
    assert_eq!(two.said().unwrap(), words);
    // the same things said to both have the same effects, to the end of the turn and into the next one
    let ends = reply(&first, json!({"stopReason": "end_turn"}));
    let mut both = |step: &dyn Fn(&mut Conn) -> Vec<Effect>| {
        let (a, b) = (step(&mut one), step(&mut two));
        assert_eq!(a, b);
        a
    };
    let answered = both(&|conn| conn.answer(&json!("p1"), true));
    assert_eq!(sent(&answered)[0]["result"]["outcome"]["optionId"], "a");
    assert_eq!(lines_of(&both(&|conn| conn.agent(now, &say("and half\n"), false))), ["half and half"]);
    assert!(both(&|conn| conn.agent(now, &ends, false)).contains(&Effect::Joined), "the words that joined are in the turn");
    assert!(Conn::of(&json!({"cwd": "/w"})).is_none());
}
