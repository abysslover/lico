use super::*;

struct TempRecord(std::path::PathBuf, std::path::PathBuf);

impl std::ops::Deref for TempRecord {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.1
    }
}

impl Drop for TempRecord {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn record(name: &str, lines: &[Value]) -> TempRecord {
    let dir = std::env::temp_dir().join(format!("lico_last_said_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    TempRecord(dir, path)
}

fn said(who: &str, text: &str) -> Value {
    json!({"type": who, "message": {"role": who, "content": [{"type": "text", "text": text}]}})
}

#[test]
fn the_last_words_of_both_are_given_in_their_order_and_nothing_that_a_program_said_for_the_person() {
    let tool = json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t", "content": "a file"}]}});
    let mut lines = vec![
        said("user", "an old question"), said("assistant", "an old answer"), said("user", "Build it\nand test it"), said("assistant", "It is **done**: `make` ran.\n\n- all\n- passed"), tool,
    ];
    lines.extend(["[from lico | 14:22 | new context]\nThis session", "[from session 'A' (s1) | 14:27 | message]\nhello", "<task-notification>x</task-notification>", "This session is being continued from a previous conversation that ran out of context."].map(|t| said("user", t)));
    let path = record("c.jsonl", &lines);
    assert_eq!(in_record("claude", &path).0, [(true, "Build it and test it".to_string()), (false, "It is done: make ran. all passed".to_string())]);
    lines.push(said("user", "Now the next one"));
    assert_eq!(in_record("claude", &record("d.jsonl", &lines)).0.last().unwrap(), &(true, "Now the next one".to_string()), "asked and not answered yet: the question stands last");
    assert!(in_record("claude", Path::new("/nowhere.jsonl")).0.is_empty());
}

#[test]
fn a_codex_record_is_read_too_and_a_long_saying_is_cut() {
    let turn = |who: &str, text: &str| json!({"type": "response_item", "payload": {"type": "message", "role": who, "content": [{"type": "input_text", "text": text}]}});
    let path = record("r.jsonl", &[turn("user", "<environment_context>x"), turn("user", "Look at it"), turn("assistant", &"word ".repeat(400))]);
    let last = in_record("codex", &path).0;
    assert_eq!(last[0], (true, "Look at it".to_string()));
    assert!(!last[1].0 && last[1].1.chars().count() == CHARS + 1 && last[1].1.ends_with('…'));
}
