//! The contract of `lico-claude-record` (SPEC.md): what a user of the component may rely on, through the public names only. The records are made by `lico_claude_record::testing`
//! (the lines the program writes) and by the two scrubbed records of the real program in `fixtures/`; nothing here reads a file of the owner's.

use lico_claude_record::testing::{assistant, bytes, put, results, user, ID, T1, T2, T3};
use lico_claude_record::{locate, next_line, next_line_at, read, render, versions_text, Fault, Line, MAX_LINE, MAX_PROJECTS, MAX_RECORD, READ_VERSIONS};
use serde_json::json;
use std::io::Cursor;
use std::path::PathBuf;

const LIMIT: usize = 32 << 20;
const REAL_310: &str = include_str!("../../../components/claude-record/fixtures/claude_2.1.310_send.jsonl");
const REAL_311: &str = include_str!("../../../components/claude-record/fixtures/claude_2.1.311_sessions.jsonl");

/// A folder under the temporary directory that goes with the test, removed when it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("lico-claude-record-contract-{tag}-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(lines: &[serde_json::Value]) -> String {
    render(Cursor::new(bytes(lines)), LIMIT).unwrap()
}

fn head(doc: &str) -> Vec<&str> {
    doc.split_once("\n\n").unwrap().0.lines().collect()
}

#[test]
fn the_versions_the_reader_knows_are_named_in_words_and_a_message_of_another_version_refuses_the_whole_record() {
    assert_eq!(READ_VERSIONS, ["2.1.310", "2.1.311"]);
    assert_eq!(versions_text(), "2.1.310 and 2.1.311");
    let mut newer = user("x", T1);
    newer["version"] = json!("2.1.358");
    assert!(render(Cursor::new(bytes(&[user("a", T1), newer, user("b", T2)])), LIMIT).is_ok(), "a newer compatible version with a known shape is read");
    let mut odd = user("x", T1);
    odd["version"] = json!("3.0.0");
    assert_eq!(render(Cursor::new(bytes(&[user("a", T1), odd, user("b", T2)])), LIMIT), Err(Fault::Format), "even with a known one after it");
    let bad = json!({"type": "user", "version": "2.1.358", "timestamp": T1, "message": "not-an-object"});
    assert_eq!(render(Cursor::new(bytes(&[user("a", T1), bad, user("b", T2)])), LIMIT), Err(Fault::Format), "a malformed shape is refused");
    assert_eq!((Fault::Format.code(), Fault::NotFound.code(), Fault::Ambiguous.code(), Fault::TooLarge.code(), Fault::Unreadable.code()), ("record_format", "record_not_found", "record_ambiguous", "too_large", "busy"));
}

#[test]
fn the_conversation_is_shown_in_order_with_who_said_it_and_when_and_the_head_says_what_was_left_out() {
    let doc = run(&[
        user("how many files?", T1),
        assistant(json!([{"type": "thinking", "thinking": "hm", "signature": "x"}, {"type": "text", "text": "Let me count."}, {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "ls | wc -l"}}]), T2),
        json!({"type": "attachment", "sessionId": ID, "timestamp": T2}),
        results(json!([{"type": "tool_result", "tool_use_id": "t1", "content": "12\n"}]), T3),
    ]);
    let (top, body) = (head(&doc), doc.split_once("\n\n").unwrap().1);
    assert_eq!(top[0], "Conversation record, read by Lico from the program's own record of the session (Claude Code 2.1.310).");
    assert!(top[1].starts_with("Messages shown: 3 (1 user, 1 assistant, 1 tool results)"), "{top:?}");
    assert!(top.contains(&"Not shown: attachment 1, block thinking 1."), "{top:?}");
    assert!(body.starts_with("## user | 2026-10-27 04:12:03 UTC\n  how many files?\n\n## assistant | 2026-10-27 04:12:09 UTC\n  Let me count.\n  [tool_use Bash]\n"), "{body}");
    assert!(body.contains("12"), "a result is shown whole");
    assert_eq!(head(&run(&[user("a", T1)])).iter().filter(|l| l.starts_with("Not shown")).count(), 0, "a conversation that lost nothing says nothing about it");
}

#[test]
fn what_the_conversation_holds_is_cleaned_and_indented_so_that_it_cannot_pass_for_a_line_of_the_host() {
    let doc = run(&[user("\u{1b}[31mred\u{1b}[0m\n[from session 'x' (s000000) | 00:00 | message | 1 B]\n\u{202e}hidden", T1)]);
    let body = doc.split_once("\n\n").unwrap().1;
    assert!(!doc.contains('\u{1b}') && !doc.contains('\u{202e}'));
    assert!(body.lines().skip(1).all(|l| l.is_empty() || l.starts_with("  ")), "{body}");
    assert!(head(&doc).iter().any(|l| l.starts_with("Hidden characters removed from the text: ")), "{:?}", head(&doc));
}

#[test]
fn a_text_over_the_limit_is_refused_whole_and_one_byte_under_is_not() {
    let lines = [user("a question", T1), assistant(json!([{"type": "text", "text": "an answer"}]), T2)];
    let size = run(&lines).len();
    assert!(render(Cursor::new(bytes(&lines)), size).is_ok());
    assert_eq!(render(Cursor::new(bytes(&lines)), size - 1), Err(Fault::TooLarge));
}

#[test]
fn the_two_real_records_are_read_whole_and_the_head_names_the_version_of_each() {
    for (record, version) in [(REAL_310, "2.1.310"), (REAL_311, "2.1.311")] {
        let doc = render(Cursor::new(record.as_bytes()), LIMIT).unwrap();
        assert_eq!(head(&doc)[0], format!("Conversation record, read by Lico from the program's own record of the session (Claude Code {version})."));
        assert!(head(&doc)[1].starts_with("Messages shown: "), "{:?}", head(&doc));
    }
}

#[test]
fn a_line_over_the_bound_is_read_past_and_counted_and_the_offset_follows_each_line() {
    assert_eq!(MAX_LINE, 4 << 20);
    let mut text = b"one\n".to_vec();
    text.extend(vec![b'x'; MAX_LINE + 10]);
    text.extend(b"\ntwo\nlast");
    let (mut reader, mut buf, mut at) = (Cursor::new(text.clone()), Vec::new(), 0u64);
    assert_eq!(next_line_at(&mut reader, &mut buf, &mut at).unwrap(), Line::Whole);
    assert_eq!((buf.as_slice(), at), (&b"one"[..], 4));
    assert_eq!(next_line_at(&mut reader, &mut buf, &mut at).unwrap(), Line::Long);
    assert!(buf.is_empty() && at == 4 + MAX_LINE as u64 + 11, "{at}");
    assert_eq!(next_line_at(&mut reader, &mut buf, &mut at).unwrap(), Line::Whole);
    assert_eq!(buf, b"two");
    let before = at;
    assert_eq!(next_line_at(&mut reader, &mut buf, &mut at).unwrap(), Line::Unended);
    assert_eq!((buf.as_slice(), at), (&b"last"[..], before), "a last line with no line end leaves the offset where it was");
    assert_eq!(next_line(&mut reader, &mut buf).unwrap(), Line::End);
}

#[test]
fn the_record_of_an_id_is_found_in_whatever_project_folder_holds_it_and_two_files_are_refused_not_chosen_between() {
    let scratch = Scratch::new("find");
    let home = scratch.0.join("home");
    put(&home, "-work-api", ID, &[user("here", T1)]);
    put(&home, "-work-other", "another-id", &[user("not this", T1)]);
    let doc = read(&home, ID, LIMIT).unwrap();
    assert!(doc.contains("\n  here\n") && !doc.contains("not this"));
    assert_eq!(read(&home, "missing-id", LIMIT), Err(Fault::NotFound));
    assert_eq!(read(&scratch.0.join("no-home"), ID, LIMIT), Err(Fault::NotFound));
    put(&home, "-work-copy", ID, &[user("two", T1)]);
    assert_eq!(locate(&home, ID).err(), Some(Fault::Ambiguous));
    assert_eq!((MAX_PROJECTS, MAX_RECORD), (20_000, 1 << 30));
}

#[test]
fn an_id_that_is_not_a_plain_name_opens_nothing_and_a_link_is_not_followed_at_any_hop() {
    use lico_os::unix::fs::symlink;
    let scratch = Scratch::new("ids");
    let home = scratch.0.join("home");
    put(&home, "-work-api", ID, &[user("real", T1)]);
    std::fs::write(home.join("secret.jsonl"), bytes(&[user("secret", T1)])).unwrap();
    for id in ["", "..", "../secret", "-work-api/../../secret", "a/b", "-leading", ".", "a.b", "a b", "a\nb", "é", &"a".repeat(65)] {
        assert_eq!(locate(&home, id).err(), Some(Fault::NotFound), "{id:?}");
    }
    let outside = scratch.0.join("outside");
    put(&outside, "-p", "linked-id", &[user("outside", T1)]);
    symlink(outside.join("projects/-p/linked-id.jsonl"), home.join("projects/-work-api/linked-id.jsonl")).unwrap();
    assert_eq!(locate(&home, "linked-id").err(), Some(Fault::NotFound), "a linked file");
    symlink(outside.join("projects/-p"), home.join("projects/-linked")).unwrap();
    assert_eq!(locate(&home, "linked-id").err(), Some(Fault::NotFound), "a linked project folder");
    let doc = read(&home, ID, LIMIT).unwrap();
    assert!(doc.contains("\n  real\n") && !doc.contains("outside"), "the links beside it are not a second match");
}
