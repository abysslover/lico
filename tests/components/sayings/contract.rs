//! The contract of `lico-sayings` (SPEC.md): what a saying is in a record of Claude Code or Codex, through the public names only. The lines are written here; no real conversation is read.

use lico_sayings::injected::{not_a_title_line, orchestration_wakeup, person_text};
use lico_sayings::{claude_msg_text, claude_update, codex_msg_text, is_codex_system_text, read_turns, Sayings, Turn};
use serde_json::{json, Value};
use std::io::Cursor;

fn claude(kind: &str, content: Value) -> Value {
    json!({"type": kind, "message": {"role": kind, "content": content}})
}

fn codex_item(role: &str, blocks: Value) -> Value {
    json!({"type": "response_item", "payload": {"type": "message", "role": role, "content": blocks}})
}

fn codex_event(kind: &str, text: &str) -> Value {
    json!({"type": "event_msg", "payload": {"type": kind, "message": text}})
}

fn lines(values: &[Value]) -> Cursor<Vec<u8>> {
    Cursor::new(values.iter().map(Value::to_string).collect::<Vec<_>>().join("\n").into_bytes())
}

#[test]
fn a_claude_line_says_what_was_typed_or_answered_and_a_sidechain_or_a_meta_line_says_nothing() {
    assert_eq!(claude_msg_text(&claude("user", json!("  indented words ")), true).as_deref(), Some("  indented words "), "the person's text is kept as typed");
    assert_eq!(claude_msg_text(&claude("assistant", json!([{"type": "text", "text": "a"}, {"type": "tool_use", "name": "x"}, {"type": "text", "text": "b"}])), false).as_deref(), Some("a\nb"), "the blocks of text are joined, a tool call says nothing");
    assert_eq!(claude_msg_text(&claude("assistant", json!([{"type": "tool_use", "name": "x"}, {"type": "thinking", "thinking": "..."}])), false), None, "no text, no saying");
    let update = |display: Value, words: &str| {
        let mut line = claude("assistant", json!([{"type": "thinking", "thinking": words}, {"type": "tool_use", "name": "x"}]));
        line["thinkingDisplay"] = display;
        line
    };
    assert_eq!(claude_msg_text(&update(json!("updates"), "I look at it now.\n\n"), false).as_deref(), Some("I look at it now."), "what it says before a tool, in a message whose thinking is shown as updates");
    for (display, words) in [(json!("updates"), ""), (json!("summarized"), "a thought"), (json!("omitted"), "a thought"), (Value::Null, "a thought")] {
        assert_eq!(claude_msg_text(&update(display.clone(), words), false), None, "{display} {words:?}: thinking is not said");
    }
    let block = json!({"type": "thinking", "thinking": " words "});
    assert_eq!(claude_update(&json!({"thinking_display": "updates"}), &block), Some("words"), "on the pipe the message names it with an underscore");
    assert_eq!(claude_update(&json!({"thinking_display": "updates"}), &json!({"type": "text", "text": "words"})), None, "a text is a text");
    assert_eq!(claude_msg_text(&claude("user", json!([{"type": "tool_result", "content": "out"}])), true), None, "the result of a tool is not what the person said");
    assert_eq!(claude_msg_text(&claude("user", json!([{"type": "tool_result", "content": "out"}, {"type": "image", "source": {}}])), true), None, "a picture is no words either");
    assert_eq!(claude_msg_text(&claude("user", json!([{"type": "text", "text": "  "}, {"type": "text", "text": "words"}])), true).as_deref(), Some("words"), "a block of white space is skipped");
    for empty in [json!(""), json!("   \n"), json!([]), json!(null), json!(5)] {
        assert_eq!(claude_msg_text(&claude("user", empty.clone()), true), None, "{empty}");
    }
    let mut side = claude("user", json!("said in a sidechain"));
    side["isSidechain"] = json!(true);
    assert_eq!(claude_msg_text(&side, true), None);
    let mut meta = claude("user", json!("a meta line"));
    meta["isMeta"] = json!(true);
    assert_eq!(claude_msg_text(&meta, true), None);
    side["isSidechain"] = json!(false);
    assert_eq!(claude_msg_text(&side, true).as_deref(), Some("said in a sidechain"), "false is not true");
    assert_eq!(claude_msg_text(&json!({"type": "user"}), true), None, "a line with no message");
}

#[test]
fn a_codex_message_is_a_response_item_of_the_person_or_the_agent_and_what_codex_wrote_for_itself_is_not() {
    assert_eq!(codex_msg_text(&codex_item("user", json!([{"type": "input_text", "text": "fix it"}]))), Some((true, "fix it".to_string())));
    assert_eq!(codex_msg_text(&codex_item("assistant", json!([{"type": "output_text", "text": "a"}, {"type": "text", "text": "b"}]))), Some((false, "a\nb".to_string())));
    assert_eq!(codex_msg_text(&codex_item("assistant", json!("plain string"))), Some((false, "plain string".to_string())), "the content may be a string");
    assert_eq!(codex_msg_text(&codex_item("user", json!([{"type": "input_text", "text": "<environment_context>x</environment_context>"}, {"type": "input_text", "text": "the real question"}]))), Some((true, "the real question".to_string())), "what Codex wrote for itself is dropped from a message, the rest stays");
    assert_eq!(codex_msg_text(&codex_item("user", json!([{"type": "input_text", "text": "<environment_context>x"}]))), None);
    assert_eq!(codex_msg_text(&codex_item("assistant", json!([{"type": "output_text", "text": "<environment_context>an agent may say it"}]))).map(|m| m.0), Some(false), "only a prompt of the person's side is judged");
    for no in [codex_item("developer", json!([{"type": "input_text", "text": "x"}])), codex_item("system", json!("x")), codex_item("user", json!([{"type": "input_text", "text": "  "}])), codex_item("user", json!([{"type": "image", "text": "x"}]))] {
        assert_eq!(codex_msg_text(&no), None, "{no}");
    }
    assert_eq!(codex_msg_text(&json!({"type": "response_item", "payload": {"type": "function_call", "name": "x"}})), None, "a call is not a message");
    assert_eq!(codex_msg_text(&codex_event("user_message", "x")), None, "an event is not a message of the record");
    assert_eq!(codex_msg_text(&json!({"payload": {}})), None, "a line with no type");
}

#[test]
fn what_codex_writes_for_itself_and_orcas_wake_up_are_told_by_their_beginning_and_not_by_a_word_inside() {
    for system in ["<environment_context>", "<permissions instructions>x", "<user_instructions>x", "<INSTRUCTIONS>x", "# AGENTS.md instructions for a folder", "  \n\t<environment_context>", "You have 2 orchestration messages. Run it."] {
        assert!(is_codex_system_text(system), "{system:?}");
    }
    for said in ["", "Fix pagination", "see <environment_context> in the log", "the # AGENTS.md instructions are long", "You have 3 apples", "<instructions>lower case is not the marker"] {
        assert!(!is_codex_system_text(said), "{said:?}");
    }
}

#[test]
fn the_words_of_the_person_are_told_from_what_a_program_wrote_and_a_title_never_begins_with_either() {
    assert!(orchestration_wakeup("You have 1 orchestration message.") && !orchestration_wakeup("You have 1 message."));
    assert_eq!(person_text("<local-command-stdout>Kept</local-command-stdout>"), None);
    assert_eq!(person_text("<command-name>/model</command-name><command-args>opus</command-args>").as_deref(), Some("/model opus"));
    assert_eq!(person_text("a question").as_deref(), Some("a question"));
    for line in ["/model", "[from session abc]", "[a long line 9 characters]", "<command-name>/x</command-name>", "<task-notification>x", "You have 5 orchestration messages."] {
        assert!(not_a_title_line(line), "{line}");
    }
    assert!(!not_a_title_line("the real question") && !not_a_title_line("a / b"));
}

#[test]
fn the_sayings_of_a_record_come_oldest_first_and_carry_whose_what_and_when() {
    let mut first = claude("user", json!("question"));
    first["timestamp"] = json!("2026-11-12T00:00:00Z");
    let mut second = claude("assistant", json!([{"type": "text", "text": "answer"}]));
    second["timestamp"] = json!("2026-11-12T00:00:30Z");
    let got: Vec<Turn> = read_turns("claude", lines(&[first, json!({"type": "summary", "summary": "x"}), second, claude("user", json!("no time"))]), true);
    assert_eq!(got, vec![(true, "question".to_string(), Some(1_794_441_600)), (false, "answer".to_string(), Some(1_794_441_630)), (true, "no time".to_string(), None)]);
}

#[test]
fn a_line_that_is_blank_or_not_json_is_passed_over_and_a_line_of_the_other_program_says_nothing() {
    let text = format!("\n   \nnot json at all\n{{\"half\":\n{}\n{}\n", claude("user", json!("claude words")), codex_item("user", json!([{"type": "input_text", "text": "codex words"}])));
    let by_claude = read_turns("claude", Cursor::new(text.clone().into_bytes()), true);
    assert_eq!(by_claude.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["claude words"]);
    let by_codex = read_turns("codex", Cursor::new(text.into_bytes()), true);
    assert_eq!(by_codex.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["codex words"]);
    assert!(read_turns("claude", Cursor::new(Vec::new()), true).is_empty());
}

#[test]
fn a_record_with_no_message_of_its_own_is_read_from_its_events_when_asked_and_only_then() {
    let events = [codex_event("user_message", "<environment_context>x"), codex_event("user_message", "asked"), codex_event("agent_message", "replied"), codex_event("agent_message", "  "), codex_event("token_count", "ignored")];
    assert_eq!(read_turns("codex", lines(&events), true), vec![(true, "asked".to_string(), None), (false, "replied".to_string(), None)]);
    assert!(read_turns("codex", lines(&events), false).is_empty(), "a follower does not: a message and its event are two lines, and a thing said would be shown twice");
    let both = [codex_event("user_message", "asked"), codex_item("user", json!([{"type": "input_text", "text": "asked"}]))];
    assert_eq!(read_turns("codex", lines(&both), true), vec![(true, "asked".to_string(), None)], "the events are the fallback, never added to the messages");
}

#[test]
fn only_the_newest_bytes_are_kept_and_what_went_is_counted() {
    let mut said = Sayings::new("claude", 10);
    for n in 1..=5 {
        said.feed(&claude("user", json!(format!("t00{n}"))));
    }
    assert_eq!(said.dropped, 3, "four bytes each, ten kept: two stay");
    let kept = said.finish(false);
    assert_eq!(kept.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["t004", "t005"], "the oldest went first");
    let mut roomy = Sayings::new("claude", usize::MAX);
    for n in 1..=5 {
        roomy.feed(&claude("user", json!(format!("t00{n}"))));
    }
    assert_eq!(roomy.dropped, 0);
    assert_eq!(roomy.finish(false).len(), 5);
    let mut events = Sayings::new("codex", 8);
    for n in 1..=4 {
        events.feed(&codex_event("agent_message", &format!("e00{n}")));
    }
    assert_eq!(events.dropped, 2, "the events are bounded the same way");
    assert_eq!(events.finish(true).iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["e003", "e004"]);
}
