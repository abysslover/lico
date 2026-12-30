use super::*;

#[test]
fn the_program_alone_asks_for_a_new_session() {
    assert_eq!(request("s1", &["codex"]).unwrap(), json!({"op": "session.continue", "session": "s1", "kind": "codex"}));
}

#[test]
fn again_names_the_session_to_send_to() {
    assert_eq!(request("s1", &["agy", "--again", "s9"]).unwrap(), json!({"op": "session.continue", "session": "s1", "kind": "agy", "again": "s9"}));
}

#[test]
fn a_missing_program_or_a_stray_word_is_a_usage_error() {
    let cases: [&[&str]; 5] = [&[], &["claude", "--again"], &["claude", "again", "s9"], &["claude", "--again", "s9", "x"], &["claude", "x"]];
    for args in cases {
        assert_eq!(request("s1", args), Err("usage"), "{args:?}");
    }
}

#[test]
fn a_conversation_of_a_programs_own_files_is_named_by_program_and_number() {
    assert_eq!(request("--conversation", &["claude:abc-1", "codex"]).unwrap(), json!({"op": "session.continue", "conversation": {"program": "claude", "id": "abc-1"}, "kind": "codex"}));
    let all = request("--conversation", &["agy:x9", "claude", "--account", "a1", "--folder", "/work/proj", "--name", "Old talk"]).unwrap();
    assert_eq!(all["conversation"], json!({"program": "agy", "id": "x9", "account": "a1", "folder": "/work/proj", "name": "Old talk"}));
    assert!(all.get("session").is_none() && all.get("again").is_none());
}

#[test]
fn a_conversation_with_a_missing_part_a_repeat_or_a_stray_word_is_a_usage_error() {
    let cases: [&[&str]; 8] = [&[], &["claude:a"], &["claude", "codex"], &["claude:a", "codex", "--again", "s1"], &["claude:a", "codex", "--folder"], &["claude:a", "codex", "--name", "a", "--name", "b"], &["claude:a", "codex", "x"], &["claude:a", "codex", "--folder", "/a", "x"]];
    for args in cases {
        assert_eq!(request("--conversation", args), Err("usage"), "{args:?}");
    }
}
