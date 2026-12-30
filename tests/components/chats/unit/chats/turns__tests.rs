    use super::*;

    fn lines(text: &str) -> std::io::Cursor<Vec<u8>> {
        std::io::Cursor::new(text.as_bytes().to_vec())
    }

    #[test]
    fn claude_counts_text_messages_and_not_tool_calls_or_tool_results_or_side_chains() {
        let text = r#"{"type":"user","message":{"role":"user","content":"q"}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"a"}]}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t","name":"Bash","input":{}}]}}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"ok"}]}}
{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"side"}]}}
not json at all
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"b"}]}}
"#;
        assert_eq!(count_lines("claude", lines(text)), Some(3));
    }

    #[test]
    fn a_command_without_words_its_output_and_orcas_wake_up_are_no_turn_and_a_command_with_words_is_one() {
        let text = r#"{"type":"user","message":{"role":"user","content":"<command-name>/model</command-name>\n<command-message>model</command-message>\n<command-args></command-args>"}}
{"type":"user","message":{"role":"user","content":"<local-command-stdout>Kept model as `Sonnet`</local-command-stdout>"}}
{"type":"user","message":{"role":"user","content":"You have 1 orchestration message. Run `orca orchestration check --terminal term_1`."}}
{"type":"user","message":{"role":"user","content":"<command-name>/orchestration</command-name>\n<command-args>fix the bug</command-args>"}}
{"type":"user","message":{"role":"user","content":"plan the release"}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}}
"#;
        assert_eq!(count_lines("claude", lines(text)), Some(3), "the command with words, the question and the answer");
    }

    #[test]
    fn codex_counts_messages_and_not_the_programs_own_context() {
        let text = r#"{"type":"session_meta","payload":{"id":"x","cwd":"/w"}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>\n<cwd>/w</cwd>"}]}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"q"}]}}
{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"a"}]}}
{"type":"response_item","payload":{"type":"function_call","name":"shell"}}
"#;
        assert_eq!(count_lines("codex", lines(text)), Some(2));
    }

    #[test]
    fn a_compressed_record_is_counted_as_its_plain_form_and_one_that_is_cut_off_or_holds_more_than_the_bound_has_no_count() {
        let dir = std::env::temp_dir().join(format!("lico_turns_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let whole = lico_zstd::testing::fixture("codex_400");
        let mut plain = Vec::new();
        lico_zstd::Frames::new(whole, u64::MAX).read_to_end(&mut plain).unwrap();
        assert_eq!(count_lines("codex", plain.as_slice()), Some(800), "400 questions and 400 answers");
        assert_eq!(count("codex", &put("a.jsonl.zst", whole)), Some(800), "the same count from the compressed record");
        assert_eq!(count("codex", &put("b.jsonl.zst", &whole[..whole.len() / 2])), None, "a record that is cut off has no count, not the count of its first half");
        assert_eq!(count("codex", &put("c.jsonl.zst", lico_zstd::testing::fixture("window_8m"))), None, "406 bytes that hold 12 MiB are over the bound of 8 MiB decoded");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_transcript_over_the_line_bound_has_no_count() {
        let one = "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"q\"}}\n";
        assert_eq!(count_lines("claude", lines(&one.repeat(MAX_LINES))), Some(MAX_LINES as u32));
        assert_eq!(count_lines("claude", lines(&one.repeat(MAX_LINES + 1))), None);
    }
