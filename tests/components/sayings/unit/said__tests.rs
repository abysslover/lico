    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    /// What was said and by whom, without the times (those have their own test).
    fn said_in(provider: &str, reader: impl Read) -> Vec<(bool, String)> {
        read_turns(provider, reader, true).into_iter().map(|(user, text, _)| (user, text)).collect()
    }

    #[test]
    fn the_transcript_of_a_resumed_claude_chat_has_what_was_said_and_not_the_markup_of_a_command_or_orcas_wake_up() {
        let text = r#"{"type":"user","message":{"role":"user","content":"<command-name>/model</command-name>\n<command-message>model</command-message>\n<command-args></command-args>"}}
{"type":"user","message":{"role":"user","content":"<local-command-stdout>Kept model as `Sonnet`</local-command-stdout>"}}
{"type":"user","message":{"role":"user","content":"You have 1 orchestration message. Run `orca orchestration check --terminal term_1`."}}
{"type":"user","message":{"role":"user","content":"<command-name>/orchestration</command-name>\n<command-args>fix the bug</command-args>"}}
{"type":"user","message":{"role":"user","content":"plan the release"}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}}
"#;
        let turns = said_in("claude", Cursor::new(text.as_bytes().to_vec()));
        assert_eq!(turns, vec![(true, "/orchestration fix the bug".to_string()), (true, "plan the release".to_string()), (false, "done".to_string())]);
    }

    #[test]
    fn the_transcript_of_a_resumed_codex_chat_has_no_wake_up_sentence_either_as_a_record_or_as_an_event() {
        let wake_up = "You have 1 orchestration message. Run `orca orchestration check`.";
        let item = |text: &str| json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": text}]}}).to_string();
        let event = |text: &str| json!({"type": "event_msg", "payload": {"type": "user_message", "message": text}}).to_string();
        let both = [item(wake_up), item("fix the sidebar")].join("\n");
        assert_eq!(said_in("codex", Cursor::new(both.into_bytes())), vec![(true, "fix the sidebar".to_string())]);
        let events = [event(wake_up), event("fix the sidebar")].join("\n");
        assert_eq!(said_in("codex", Cursor::new(events.into_bytes())), vec![(true, "fix the sidebar".to_string())]);
    }

    #[test]
    fn each_saying_of_a_claude_or_codex_record_carries_the_time_of_its_line() {
        let claude = r#"{"type":"user","timestamp":"2026-11-27T23:29:05.123Z","message":{"role":"user","content":"first question"}}
{"type":"assistant","timestamp":"2026-11-27T23:29:40.000Z","message":{"role":"assistant","content":[{"type":"text","text":"first answer"}]}}
{"type":"user","message":{"role":"user","content":"a line with no time"}}
{"type":"user","timestamp":"not a time","message":{"role":"user","content":"a line with a bad time"}}
{"type":"user","timestamp":"2026-11-28T01:07:00+09:00","message":{"role":"user","content":"a line with an offset"}}
"#;
        let turns = read_turns("claude", Cursor::new(claude.as_bytes().to_vec()), true);
        assert_eq!(turns.iter().map(|t| t.2).collect::<Vec<_>>(), vec![Some(1_795_822_145), Some(1_795_822_180), None, None, Some(1_795_795_620)]);
        let codex = |at: &str, text: &str| json!({"timestamp": at, "type": "response_item", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": text}]}}).to_string();
        let turns = read_turns("codex", Cursor::new(codex("2026-11-28T00:00:00Z", "said").into_bytes()), true);
        assert_eq!(turns, vec![(false, "said".to_string(), Some(1_795_824_000))]);
        let event = json!({"timestamp": "2026-11-28T00:00:01Z", "type": "event_msg", "payload": {"type": "agent_message", "message": "by event"}}).to_string();
        assert_eq!(read_turns("codex", Cursor::new(event.into_bytes()), true), vec![(false, "by event".to_string(), Some(1_795_824_001))], "the fallback of events has the time too");
    }
