use super::*;

const AT: &str = "2026-12-27T03:04:05.678Z";

#[test]
fn an_answer_of_claude_is_counted_and_a_line_that_is_none_is_not() {
    let line = format!(r#"{{"type":"assistant","timestamp":"{AT}","message":{{"id":"msg_1","usage":{{"input_tokens":3,"cache_creation_input_tokens":40,"cache_read_input_tokens":500,"output_tokens":7}}}}}}"#);
    let said = claude_line(line.as_bytes()).unwrap();
    assert_eq!((said.used, said.at), (Used { fresh: 43, again: 500, out: 7, cache_write: 40 }, 1_798_340_645));
    assert_eq!(said.used.uncached_read(), 3);
    assert_eq!(claude_line(line.replace("msg_1", "msg_2").as_bytes()).unwrap().used, said.used);
    assert_ne!(claude_line(line.replace("msg_1", "msg_2").as_bytes()).unwrap().mark, said.mark, "another answer");
    assert_eq!(claude_line(line.replace("\"assistant\"", "\"user\"").as_bytes()), None, "words that quote a record");
    assert_eq!(claude_line(line.replace("2026-12-27T", "").as_bytes()), None, "no time, no day");
    assert_eq!(claude_line(&line.as_bytes()[..60]), None);
    assert_eq!(claude_line(br#"{"type":"assistant","message":{"usage":{}}}"#), None);
    assert_eq!(claude_line(line.replace(":3,", ":0,").replace(":40,", ":0,").replace(":500,", ":0,").replace(":7}", ":0}").as_bytes()), None, "nothing used");
}

#[test]
fn codex_says_the_sum_and_what_was_added_is_counted_once() {
    let line = |input: u64, cached: u64, out: u64| {
        format!(r#"{{"timestamp":"{AT}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{out}}}}}}}}}"#).into_bytes()
    };
    let (first, sum) = codex_line(&line(100, 40, 5), Used::default()).unwrap();
    assert_eq!((first.used, sum), (Used { fresh: 60, again: 40, out: 5, cache_write: 0 }, Used { fresh: 60, again: 40, out: 5, cache_write: 0 }));
    assert_eq!(codex_line(&line(100, 40, 5), sum), None, "the same sum again");
    let (second, sum) = codex_line(&line(250, 140, 9), sum).unwrap();
    assert_eq!(second.used, Used { fresh: 50, again: 100, out: 4, cache_write: 0 });
    assert_eq!(codex_line(&line(30, 0, 1), sum).unwrap().0.used, Used { fresh: 30, again: 0, out: 1, cache_write: 0 }, "a sum that began anew");
    assert_eq!(codex_line(br#"{"type":"event_msg","payload":{"type":"token_count","info":null}}"#, sum), None);
    assert_eq!(codex_line(br#"{"payload":{"type":"agent_message","message":"\"token_count\""}}"#, sum), None);
}
