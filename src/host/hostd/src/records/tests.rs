//! The tests of the adapters of the programs' own records (`M25-P20`): small invented records of the measured layouts (the oldest, a middle and the newest version of each program) and the
//! stores `tests/fixtures/agy_store/make.py` writes with the real SQLite library; never a file of the owner's.

use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::*;
use crate::handoff::Scratch;

pub(super) const ID: &str = "0f3a9c52-1111-4222-8333-444455556666";
const MEASURED: &[u8] = include_bytes!("../../../../../tests/fixtures/agy_store/measured.db");
const LAYOUT: &[u8] = include_bytes!("../../../../../tests/fixtures/agy_store/layout.db");
const FORMAT: &[u8] = include_bytes!("../../../../../tests/fixtures/agy_store/format.db");
const PAGED: &[u8] = include_bytes!("../../../../../tests/fixtures/agy_store/paged.db");
const OTHER: &[u8] = include_bytes!("../../../../../tests/fixtures/agy_store/other.db");

fn claude(kind: &str, version: &str, at: &str, content: Value) -> String {
    json!({"type": kind, "version": version, "timestamp": at, "cwd": "/work/proj", "message": {"role": kind, "content": content}}).to_string()
}

fn lines(docs: &[String]) -> Cursor<Vec<u8>> {
    Cursor::new(docs.iter().map(|d| format!("{d}\n")).collect::<String>().into_bytes())
}

pub(super) fn said(found: &Found) -> Vec<(bool, &str)> {
    found.said.iter().map(|s| (s.user, s.text.as_str())).collect()
}

pub(super) fn put(dir: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    path
}

fn claude_home(dir: &Scratch, body: &[String]) -> PathBuf {
    put(&dir.0, &format!("projects/-work-proj/{ID}.jsonl"), body.iter().map(|d| format!("{d}\n")).collect::<String>().as_bytes());
    dir.0.clone()
}

// ------------------------------------------------------------------------------ Claude
#[test]
fn claude_says_what_was_said_in_order_with_the_time_the_title_and_the_folder_across_the_measured_versions() {
    let record = [
        claude("user", "2.1.231", "2026-11-01T10:00:00Z", json!("first question")),
        claude("assistant", "2.1.296", "2026-11-01T10:00:05Z", json!([{"type": "thinking", "thinking": "THINKING never said"}, {"type": "text", "text": "first answer"}, {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "ls"}}])),
        claude("user", "2.1.296", "2026-11-01T10:00:06Z", json!([{"type": "tool_result", "tool_use_id": "t1", "content": "TOOL OUTPUT never said"}])),
        claude("user", "2.1.332", "2026-11-01T10:01:00Z", json!([{"type": "text", "text": "second question"}])),
        claude("assistant", "2.1.332", "2026-11-01T10:01:09Z", json!([{"type": "text", "text": "second answer"}])),
        json!({"type": "ai-title", "aiTitle": "A made title"}).to_string(),
        json!({"type": "attachment", "attachment": {"type": "hook_success"}}).to_string(),
    ];
    let found = claude::parse(lines(&record), ID, 1 << 20).unwrap();
    assert_eq!(said(&found), [(true, "first question"), (false, "first answer"), (true, "second question"), (false, "second answer")]);
    assert_eq!(found.versions, ["2.1.231", "2.1.296", "2.1.332"]);
    assert_eq!((found.folder.as_deref(), found.title.as_deref(), found.left_out, found.skipped), (Some("/work/proj"), Some("A made title"), 0, 0));
    let at: Vec<u64> = found.said.iter().map(|s| s.at.unwrap()).collect();
    assert_eq!((at[1] - at[0], at[2] - at[1], at[3] - at[2]), (5, 55, 9));
}

#[test]
fn claude_the_folder_is_the_first_one_the_record_names_not_a_later_one() {
    let at = |kind: &str, cwd: &str, text: &str| json!({"type": kind, "version": "2.1.332", "timestamp": "2026-11-01T10:00:00Z", "cwd": cwd, "message": {"role": kind, "content": text}}).to_string();
    let record = [at("user", "/work/first", "one"), at("assistant", "/work/second", "two"), at("user", "/work/third", "three")];
    assert_eq!(claude::parse(lines(&record), ID, 1 << 20).unwrap().folder.as_deref(), Some("/work/first"), "the program may move to another folder in a conversation; the one it began in is the folder");
    let late = [at("user", "relative/not-a-folder", "one"), at("assistant", "/work/second", "two")];
    assert_eq!(claude::parse(lines(&late), ID, 1 << 20).unwrap().folder.as_deref(), Some("/work/second"), "a first line without a usable folder leaves the choice to the next that has one");
}

#[test]
fn claude_a_custom_title_beats_the_made_one_and_the_sidechain_and_the_meta_lines_are_not_said() {
    let mut side = json!({"type": "assistant", "version": "2.1.330", "isSidechain": true, "message": {"role": "assistant", "content": "SIDECHAIN never said"}});
    let meta = json!({"type": "user", "version": "2.1.330", "isMeta": true, "message": {"role": "user", "content": "META never said"}});
    side["timestamp"] = json!("2026-11-01T10:00:00Z");
    let record = [json!({"type": "ai-title", "aiTitle": "made"}).to_string(), json!({"type": "custom-title", "customTitle": "the person's own"}).to_string(), side.to_string(), meta.to_string(), claude("user", "2.1.330", "2026-11-01T10:00:00Z", json!("a question"))];
    let found = claude::parse(lines(&record), ID, 1 << 20).unwrap();
    assert_eq!(said(&found), [(true, "a question")]);
    assert_eq!(found.title.as_deref(), Some("the person's own"));
}

#[test]
fn claude_a_version_that_was_not_measured_is_refused_by_name_whichever_line_names_it() {
    for (kind, version) in [("user", "2.1.999"), ("assistant", "2.1.333"), ("user", "")] {
        let record = [claude("user", "2.1.330", "2026-11-01T10:00:00Z", json!("fine")), claude(kind, version, "2026-11-01T10:00:01Z", json!("x"))];
        let refused = claude::parse(lines(&record), ID, 1 << 20).unwrap_err();
        assert_eq!(refused, Refusal::UnknownVersion { program: "Claude", version: version.to_string() });
        assert_eq!(refused.code(), "unknown_record_version");
    }
    let mut no_version = json!({"type": "user", "message": {"role": "user", "content": "x"}});
    assert!(matches!(claude::parse(lines(&[no_version.to_string()]), ID, 1 << 20), Err(Refusal::UnknownVersion { version, .. }) if version.is_empty()));
    no_version["version"] = json!("2.1.330\u{1b}[31m evil\nline");
    let Err(Refusal::UnknownVersion { version, .. }) = claude::parse(lines(&[no_version.to_string()]), ID, 1 << 20) else { panic!("a hostile version string must be refused") };
    assert!(version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | '?')) && version.len() <= 40, "{version}");
}

#[test]
fn claude_a_file_of_two_versions_needs_both_known_and_names_both_when_they_are() {
    let two = [claude("user", "2.1.296", "2026-11-01T10:00:00Z", json!("a")), claude("assistant", "2.1.330", "2026-11-01T10:00:01Z", json!("b"))];
    assert_eq!(claude::parse(lines(&two), ID, 1 << 20).unwrap().versions, ["2.1.296", "2.1.330"]);
    let one_unknown = [two[0].clone(), claude("assistant", "2.1.400", "2026-11-01T10:00:01Z", json!("b"))];
    assert!(matches!(claude::parse(lines(&one_unknown), ID, 1 << 20), Err(Refusal::UnknownVersion { .. })));
}

#[test]
fn claude_a_line_over_the_bound_a_broken_line_and_a_cut_last_line_are_read_past_and_counted() {
    let mut text = String::new();
    text += &(claude("user", "2.1.330", "2026-11-01T10:00:00Z", json!("before")) + "\n");
    text += &format!("{{\"type\":\"attachment\",\"pad\":[{}0]}}\n", "1,".repeat(crate::provider_record::MAX_LINE / 2 + 10)); // many small values: nothing in it can be cut to fit
    text += "this is not json\n";
    text += &(claude("assistant", "2.1.330", "2026-11-01T10:00:02Z", json!("after")) + "\n");
    text += "{\"type\":\"user\",\"version\":\"2.1.330\",\"message\":{\"content\":\"cut off"; // the program is writing it
    let found = claude::parse(Cursor::new(text.into_bytes()), ID, 1 << 20).unwrap();
    assert_eq!(said(&found), [(true, "before"), (false, "after")]);
    assert_eq!(found.skipped, 3);
}

#[test]
fn claude_only_the_newest_part_within_the_bound_is_kept_and_the_older_is_counted() {
    let record: Vec<String> = (0..10).map(|k| claude(if k % 2 == 0 { "user" } else { "assistant" }, "2.1.330", "2026-11-01T10:00:00Z", json!(format!("saying {k} {}", "x".repeat(90))))).collect();
    let found = claude::parse(lines(&record), ID, 450).unwrap();
    assert_eq!(found.said.len(), 4, "about 100 bytes each within 450");
    assert!(found.said[0].text.starts_with("saying 6") && found.said[3].text.starts_with("saying 9"));
    assert_eq!(found.left_out, 6);
}

#[test]
fn claude_a_record_is_found_by_its_id_and_a_link_two_files_a_missing_one_and_an_odd_id_are_refused() {
    let scratch = Scratch::new("records-claude-find");
    let record = [claude("user", "2.1.330", "2026-11-01T10:00:00Z", json!("hello")), claude("assistant", "2.1.330", "2026-11-01T10:00:01Z", json!("hi"))];
    let home = claude_home(&scratch, &record);
    assert_eq!(read("claude", &home, ID, 1 << 20).unwrap().said.len(), 2);
    assert_eq!(read("claude", &home, "no-such-id", 1 << 20).unwrap_err(), Refusal::NotFound);
    assert_eq!(read("claude", &home, "../etc/passwd", 1 << 20).unwrap_err(), Refusal::NotFound);
    put(&scratch.0, &format!("projects/-other/{ID}.jsonl"), b"{}\n");
    assert_eq!(read("claude", &home, ID, 1 << 20).unwrap_err(), Refusal::Ambiguous);
    // a link in place of the file is no file
    let linked = Scratch::new("records-claude-link");
    let real = put(&linked.0, "elsewhere/real.jsonl", record.join("\n").as_bytes());
    std::fs::create_dir_all(linked.0.join("projects/-work-proj")).unwrap();
    std::os::unix::fs::symlink(&real, linked.0.join(format!("projects/-work-proj/{ID}.jsonl"))).unwrap();
    assert_eq!(read("claude", &linked.0, ID, 1 << 20).unwrap_err(), Refusal::NotFound);
}

#[test]
fn a_record_that_holds_nothing_said_is_empty_and_not_a_conversation() {
    let scratch = Scratch::new("records-empty");
    let home = claude_home(&scratch, &[json!({"type": "ai-title", "aiTitle": "nothing yet"}).to_string()]);
    let refused = read("claude", &home, ID, 1 << 20).unwrap_err();
    assert_eq!((&refused, refused.code()), (&Refusal::Empty, "no_conversation_yet"));
}

// ------------------------------------------------------------------------------ Codex
pub(super) fn meta(version: &str) -> String {
    json!({"timestamp": "2026-11-01T10:00:00Z", "type": "session_meta", "payload": {"id": ID, "cli_version": version, "cwd": "/work/proj", "originator": "codex-tui"}}).to_string()
}

pub(super) fn message(role: &str, kind: &str, text: &str, at: &str) -> String {
    json!({"timestamp": at, "type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}}).to_string()
}

fn event(kind: &str, text: &str, at: &str) -> String {
    json!({"timestamp": at, "type": "event_msg", "payload": {"type": kind, "message": text}}).to_string()
}

#[test]
fn codex_says_what_the_messages_say_and_not_the_tools_the_instructions_or_the_thinking() {
    let record = [
        meta("0.151.0"),
        message("developer", "input_text", "DEVELOPER never said", "2026-11-01T10:00:00Z"),
        message("user", "input_text", "<environment_context>cwd</environment_context>", "2026-11-01T10:00:00Z"),
        message("user", "input_text", "a question", "2026-11-01T10:00:01Z"),
        json!({"timestamp": "2026-11-01T10:00:02Z", "type": "response_item", "payload": {"type": "reasoning", "summary": [{"text": "REASONING never said"}]}}).to_string(),
        json!({"timestamp": "2026-11-01T10:00:03Z", "type": "response_item", "payload": {"type": "function_call_output", "output": "TOOL OUTPUT never said"}}).to_string(),
        message("assistant", "output_text", "an answer", "2026-11-01T10:00:09Z"),
        event("agent_message", "the same answer as an event is not said twice", "2026-11-01T10:00:09Z"),
    ];
    let found = codex::parse(lines(&record), ID, 1 << 20).unwrap();
    assert_eq!(said(&found), [(true, "a question"), (false, "an answer")]);
    assert_eq!((found.versions.as_slice(), found.folder.as_deref(), found.title), (["0.151.0".to_string()].as_slice(), Some("/work/proj"), None));
    assert_eq!(found.said[1].at.unwrap() - found.said[0].at.unwrap(), 8);
}

#[test]
fn codex_a_record_with_no_message_of_its_own_is_read_from_its_events() {
    let record = [meta("0.172.0"), event("user_message", "asked", "2026-11-01T10:00:01Z"), event("agent_message", "answered", "2026-11-01T10:00:02Z"), event("task_complete", "not a saying", "2026-11-01T10:00:03Z")];
    let found = codex::parse(lines(&record), ID, 1 << 20).unwrap();
    assert_eq!(said(&found), [(true, "asked"), (false, "answered")]);
}

#[test]
fn codex_a_version_that_was_not_measured_or_not_named_is_refused_by_name_and_a_resumed_record_needs_both() {
    assert_eq!(codex::parse(lines(&[meta("0.173.0"), message("user", "input_text", "x", "2026-11-01T10:00:00Z")]), ID, 1 << 20).unwrap_err(), Refusal::UnknownVersion { program: "Codex", version: "0.173.0".into() });
    assert_eq!(codex::parse(lines(&[message("user", "input_text", "x", "2026-11-01T10:00:00Z")]), ID, 1 << 20).unwrap_err(), Refusal::UnknownVersion { program: "Codex", version: String::new() });
    let resumed = [meta("0.159.0"), message("user", "input_text", "x", "2026-11-01T10:00:00Z"), meta("0.172.0"), message("assistant", "output_text", "y", "2026-11-01T10:00:01Z")];
    assert_eq!(codex::parse(lines(&resumed), ID, 1 << 20).unwrap().versions, ["0.159.0", "0.172.0"]);
    let half = [meta("0.159.0"), meta("0.159.1")];
    assert!(matches!(codex::parse(lines(&half), ID, 1 << 20), Err(Refusal::UnknownVersion { .. })));
    assert!(versions::known("codex", "0.151.0-alpha.7.2") && !versions::known("codex", "0.151.0-alpha"));
}

#[test]
fn codex_a_record_is_found_below_the_dated_folders_and_one_that_is_not_there_or_only_ends_alike_is_not_this_one() {
    let scratch = Scratch::new("records-codex-find");
    let body = [meta("0.167.0"), message("user", "input_text", "hello", "2026-11-01T10:00:00Z")].join("\n");
    put(&scratch.0, &format!("sessions/2026/11/01/rollout-2026-11-01T10-00-00-{ID}.jsonl"), body.as_bytes());
    assert_eq!(read("codex", &scratch.0, ID, 1 << 20).unwrap().said.len(), 1);
    put(&scratch.0, &format!("sessions/2026/09/01/rollout-2026-09-01T10-00-00-{ID}.jsonl.zst"), b"x");
    assert_eq!(read("codex", &scratch.0, ID, 1 << 20).unwrap_err(), Refusal::Ambiguous, "the same id in two places is not guessed between");
    assert_eq!(read("codex", &scratch.0, "other-id-0000", 1 << 20).unwrap_err(), Refusal::NotFound);
    let wrongly_named = Scratch::new("records-codex-name");
    put(&wrongly_named.0, &format!("sessions/2026/11/01/rollout-x-{ID}9.jsonl"), body.as_bytes()); // an id that only ends alike is not this one
    assert_eq!(read("codex", &wrongly_named.0, ID, 1 << 20).unwrap_err(), Refusal::NotFound);
}

// ------------------------------------------------------------------------------ agy
fn store(scratch: &Scratch, bytes: &[u8]) -> PathBuf {
    put(&scratch.0, &format!(".gemini/antigravity-cli/conversations/{ID}.db"), bytes);
    scratch.0.clone()
}

#[test]
fn agy_says_the_words_of_the_person_and_the_program_with_their_times_and_never_a_tool_or_the_thinking() {
    let scratch = Scratch::new("records-agy");
    let found = read("agy", &store(&scratch, MEASURED), ID, 1 << 20).unwrap();
    assert_eq!(said(&found), [(true, "first question"), (false, "first answer"), (true, "second question\nin two lines"), (false, "second answer"), (false, "an answer with no time")]);
    let at: Vec<Option<u64>> = found.said.iter().map(|s| s.at).collect();
    assert_eq!(at, [Some(1_764_200_005), Some(1_764_200_010), Some(1_764_200_030), Some(1_764_200_055), None]);
    assert!(found.said.iter().all(|s| !s.text.contains("never said")) && found.versions.is_empty() && found.left_out == 0);
}

#[test]
fn agy_a_store_of_another_layout_is_refused_by_name_before_anything_is_read() {
    for (bytes, what) in [(PAGED, "user_version"), (OTHER, "user_version"), (LAYOUT, "table of steps")] {
        let scratch = Scratch::new("records-agy-layout");
        let refused = read("agy", &store(&scratch, bytes), ID, 1 << 20).unwrap_err();
        assert_eq!(refused, Refusal::Layout { program: "agy", what });
        assert_eq!(refused.code(), "unknown_record_version");
    }
    let scratch = Scratch::new("records-agy-format");
    let refused = read("agy", &store(&scratch, FORMAT), ID, 1 << 20).unwrap_err();
    assert_eq!(refused, Refusal::Layout { program: "agy", what: "step_format" }, "a saying of a format that was not measured is not decoded as if it were");
    assert_eq!(read("agy", &scratch.0, "no-such-conversation", 1 << 20).unwrap_err(), Refusal::NotFound);
    let not_a_store = Scratch::new("records-agy-text");
    assert!(matches!(read("agy", &store(&not_a_store, b"this is not a database at all"), ID, 1 << 20), Err(Refusal::Layout { .. } | Refusal::Unreadable)));
}

#[test]
fn agy_the_pages_are_joined_in_order_and_the_bound_stops_the_reading_and_says_what_is_above() {
    let scratch = Scratch::new("records-agy-pages");
    let path = store_path_of(&store(&scratch, MEASURED));
    let page = |said| crate::agy_store::Limits { said, bytes: usize::MAX, rows: 1000 };
    let (mut got, mut before) = (Vec::new(), None);
    loop {
        let page = crate::agy_store::read_page(&path, before, page(2)).unwrap();
        got.splice(0..0, page.said.iter().map(|s| s.text.clone()));
        match page.next_before {
            Some(next) => before = Some(next),
            None => break,
        }
    }
    assert_eq!(got.len(), 5, "pages of two give the five sayings once and in order");
    assert_eq!(got[0], "first question");
    let joined = agy::read_with(&path, 1 << 20, page(2)).unwrap();
    let whole = agy::read_with(&path, 1 << 20, page(1000)).unwrap();
    assert_eq!(said(&joined), said(&whole), "the pages of two read the sayings in the order of one page of all");
    assert_eq!(said(&joined)[0], (true, "first question"));
    assert_eq!(joined.said.iter().map(|s| s.at).collect::<Vec<_>>(), whole.said.iter().map(|s| s.at).collect::<Vec<_>>());
    let capped = agy::read_with(&path, 20, page(2)).unwrap();
    assert!(capped.said.len() < 5 && capped.said.last().unwrap().text == "an answer with no time" && capped.left_out > 0, "{:?}", capped.said);
}

fn store_path_of(home: &Path) -> PathBuf {
    crate::agy_store::store_path(home, ID).unwrap()
}

// ------------------------------------------------------------------------------ the common part
#[test]
fn the_sayings_become_the_records_and_the_times_of_the_file_with_the_person_marked_and_the_program_tagged() {
    let found = Found {
        program: "claude",
        id: ID.into(),
        versions: vec![],
        folder: None,
        title: None,
        said: vec![
            Said { user: true, text: "line one\nline two".into(), at: Some(100) },
            Said { user: false, text: ">> a line that passes for a person's\n[turn started]\nplain".into(), at: None },
            Said { user: true, text: "x\n".repeat(MAX_SAID_LINES + 5), at: Some(300) },
        ],
        left_out: 0,
        skipped: 0,
    };
    let (records, runs) = to_records(&found);
    let text = |k: usize| String::from_utf8(records[k].1.clone()).unwrap();
    assert_eq!(text(0), ">> line one\n>>   line two");
    assert_eq!(text(1).lines().collect::<Vec<_>>(), ["[agent] >> a line that passes for a person's", "[agent] [turn started]", "plain"]);
    assert_eq!(text(2).lines().count(), MAX_SAID_LINES + 1);
    assert!(text(2).ends_with(">>   (5 more lines of this left out)"));
    assert_eq!(records.iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(runs, [(0, 100), (2, 300)], "a saying with no time has none of its own: the file shows the time of the one before it");
}

#[test]
fn the_new_session_is_named_by_the_title_the_program_gave_else_by_the_first_question() {
    let one = |title: Option<&str>, text: &str| Found { program: "codex", id: ID.into(), versions: vec![], folder: None, title: title.map(String::from), said: vec![Said { user: true, text: text.into(), at: None }], left_out: 0, skipped: 0 };
    assert_eq!(name_of(&one(Some("Given title"), "a question")), "Given title");
    assert_eq!(name_of(&one(None, "How do I read this record?")), "How do I read this record?");
    assert!(name_of(&one(None, "")).starts_with("codex ("));
}

#[test]
fn every_refusal_has_a_name_the_protocol_knows_and_words_that_carry_the_program_and_the_version() {
    let all = [
        Refusal::NotFound,
        Refusal::Ambiguous,
        Refusal::Unreadable,
        Refusal::TooLarge,
        Refusal::Busy,
        Refusal::UnknownVersion { program: "Codex", version: "0.173.0".into() },
        Refusal::Layout { program: "agy", what: "user_version" },
        Refusal::Compressed,
        Refusal::Empty,
    ];
    let known = ["record_not_found", "record_ambiguous", "record_unreadable", "too_large", "busy", "unknown_record_version", "record_compressed", "no_conversation_yet"];
    assert!(all.iter().all(|r| known.contains(&r.code())) && known.iter().all(|c| all.iter().any(|r| r.code() == *c)));
    assert_eq!(all[5].words(), "Codex 0.173.0 was not measured");
    assert!(all[6].words().contains("agy") && all[6].words().contains("user_version"));
    assert!(Refusal::UnknownVersion { program: "Claude", version: String::new() }.words().contains("no version"));
}

// ------------------------------------------------------------------------------ the check
#[test]
fn the_check_counts_what_was_read_refused_and_failed_and_prints_no_text_no_path_and_no_id() {
    let dir = Scratch::new("records-check");
    let good = [claude("user", "2.1.330", "2026-11-01T10:00:00Z", json!("a secret question")), claude("assistant", "2.1.332", "2026-11-01T10:00:01Z", json!("a secret answer"))];
    let body = |docs: &[String]| docs.iter().map(|d| format!("{d}\n")).collect::<String>();
    put(&dir.0, "claude/projects/-work-proj/aaaa-1.jsonl", body(&good).as_bytes());
    put(&dir.0, "claude/projects/-work-proj/aaaa-2.jsonl", body(&[claude("user", "2.1.999", "2026-11-01T10:00:00Z", json!("x"))]).as_bytes());
    put(&dir.0, "claude/projects/-work-proj/aaaa-3.jsonl", body(&[json!({"type": "ai-title", "aiTitle": "nothing said"}).to_string()]).as_bytes());
    put(&dir.0, "claude/projects/-work-proj/not an id.jsonl", b"{}\n");
    put(&dir.0, "codex/sessions/2026/11/01/rollout-2026-11-01T10-00-00-0f3a9c52-1111-4222-8333-444455556666.jsonl", body(&[meta("0.167.0"), message("user", "input_text", "a secret question", "2026-11-01T10:00:00Z")]).as_bytes());
    put(&dir.0, "codex/sessions/2026/09/01/rollout-2026-09-01T10-00-00-1f3a9c52-1111-4222-8333-444455556666.jsonl.zst", &lico_zstd::testing::needs_a_dictionary());
    put(&dir.0, "codex/sessions/2026/09/02/rollout-2026-09-02T10-00-00-2f3a9c52-1111-4222-8333-444455556666.jsonl.zst", lico_zstd::testing::fixture("codex_one"));
    put(&dir.0, &format!("agy/.gemini/antigravity-cli/conversations/{ID}.db"), MEASURED);
    put(&dir.0, "agy/.gemini/antigravity-cli/conversations/layout-1.db", LAYOUT);
    let homes = check::Homes { claude: Some(dir.0.join("claude")), codex: Some(dir.0.join("codex")), agy: Some(dir.0.join("agy")) };
    let mut out = Vec::new();
    let code = check::run_in(&["check".to_string(), "--versions".to_string()], &homes, &mut out);
    let text = String::from_utf8(out).unwrap();
    assert_eq!(code, 3, "something was refused by name");
    assert!(text.contains("claude: 3 conversations: read 1, nothing said 1, refused by name 1, failed 0\n"), "{text}");
    assert!(text.contains("  refused: Claude 2.1.999 was not measured: 1\n") && text.contains("  versions read: 2.1.330 1, 2.1.332 1\n"), "{text}");
    assert!(text.contains("codex: 3 conversations: read 2, nothing said 0, refused by name 1, failed 0\n") && text.contains("  refused: a compressed record that Lico does not decode: 1\n"), "{text}");
    assert!(text.contains("agy: 2 conversations: read 1, nothing said 0, refused by name 1, failed 0\n") && text.contains("a store of agy whose table of steps is not the measured one: 1"), "{text}");
    for hidden in ["secret", "aaaa-1", ID, "0f3a9c52", "work-proj", dir.0.to_str().unwrap()] {
        assert!(!text.contains(hidden), "the check prints counts only: {hidden}");
    }
    let mut again = Vec::new();
    assert_eq!(check::run_in(&["check".into(), "codex".into()], &homes, &mut again), 3);
    assert!(String::from_utf8(again).unwrap().starts_with("codex: "));
    for bad in [vec![], vec!["check".to_string(), "gemini".to_string()], vec!["list".to_string()], vec!["check".to_string(), "claude".to_string(), "x".to_string()]] {
        assert_eq!(check::run_in(&bad, &homes, &mut Vec::new()), 1, "{bad:?}");
    }
}

#[test]
fn the_chats_count_says_how_many_cards_each_home_shows_compressed_ones_and_sub_agents_included_and_prints_counts_only() {
    let dir = Scratch::new("records-chats");
    let body = |docs: &[String]| docs.iter().map(|d| format!("{d}\n")).collect::<String>();
    put(&dir.0, "claude/projects/-work-proj/aaaa-1.jsonl", body(&[claude("user", "2.1.330", "2026-11-01T10:00:00Z", json!("a secret question"))]).as_bytes());
    put(&dir.0, "codex/sessions/2026/11/01/rollout-2026-11-01T10-00-00-1f3a9c52-1111-4222-8333-444455556666.jsonl", body(&[meta("0.167.0"), message("user", "input_text", "a plain question", "2026-11-01T10:00:00Z")]).as_bytes());
    put(&dir.0, "codex/sessions/2026/09/02/rollout-2026-09-02T10-00-00-2f3a9c52-1111-4222-8333-444455556666.jsonl.zst", lico_zstd::testing::fixture("codex_one"));
    put(&dir.0, "codex/sessions/2026/09/03/rollout-2026-09-03T10-00-00-3f3a9c52-1111-4222-8333-444455556666.jsonl.zst", b"this is no compressed record");
    let sub = json!({"timestamp": "2026-11-01T10:00:00Z", "type": "session_meta", "payload": {"id": "4f3a9c52-1111-4222-8333-444455556666", "cwd": "/work/proj", "source": {"subagent": {"thread_spawn": {"parent_thread_id": "1f3a9c52-1111-4222-8333-444455556666"}}}}}).to_string();
    put(&dir.0, "codex/sessions/2026/11/02/rollout-2026-11-02T10-00-00-4f3a9c52-1111-4222-8333-444455556666.jsonl", body(&[sub, message("user", "input_text", "a task", "2026-11-01T10:00:00Z")]).as_bytes());
    let homes = check::Homes { claude: Some(dir.0.join("claude")), codex: Some(dir.0.join("codex")), agy: None };
    let mut out = Vec::new();
    assert_eq!(check::run_in(&["chats".to_string()], &homes, &mut out), 0);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("claude: Chats list: 1 cards, 0 records of sub-agents (no card), older left out: no; first listing "), "{text}");
    assert!(text.contains("codex: Chats list: 2 cards, 1 records of sub-agents (no card), older left out: no; first listing "), "a plain one and a compressed one are cards, the sub-agent is none, the broken file is nothing: {text}");
    for hidden in ["secret", "plain question", "aaaa-1", "0f3a9c52", "work", dir.0.to_str().unwrap()] {
        assert!(!text.contains(hidden), "the count prints counts only: {hidden}");
    }
    let mut one = Vec::new();
    assert_eq!(check::run_in(&["chats".into(), "codex".into()], &homes, &mut one), 0);
    assert!(String::from_utf8(one).unwrap().starts_with("codex: Chats list: 2 cards"));
    for bad in [vec!["chats".to_string(), "agy".to_string()], vec!["chats".to_string(), "codex".to_string(), "x".to_string()]] {
        assert_eq!(check::run_in(&bad, &homes, &mut Vec::new()), 1, "{bad:?}");
    }
}

#[test]
fn the_check_counts_a_folder_that_is_a_link_as_one_failure_by_name_and_lists_nothing_behind_it() {
    let dir = Scratch::new("records-check-link");
    let good = [claude("user", "2.1.330", "2026-11-01T10:00:00Z", json!("a question")), claude("assistant", "2.1.332", "2026-11-01T10:00:01Z", json!("an answer"))];
    let body: String = good.iter().map(|d| format!("{d}\n")).collect();
    put(&dir.0, "elsewhere/projects/-work-proj/bbbb-1.jsonl", body.as_bytes());
    std::fs::create_dir_all(dir.0.join("claude")).unwrap();
    std::os::unix::fs::symlink(dir.0.join("elsewhere/projects"), dir.0.join("claude/projects")).unwrap();
    let tally = check::check("claude", &dir.0.join("claude"));
    assert_eq!((tally.listed, tally.read), (0, 0), "the readers do not follow the link, so nothing is listed behind it");
    assert_eq!(tally.failed.get("folder_is_a_link"), Some(&1));
    assert_eq!(check::check("claude", &dir.0.join("elsewhere")).read, 1, "the folder itself is read as it was");
    assert!(check::check("claude", &dir.0.join("nothing-here")).failed.is_empty(), "a program that is not installed is not a failure");
}

#[test]
fn a_record_over_the_bound_is_refused_as_too_large_before_a_line_of_it_is_read() {
    let dir = Scratch::new("records-too-large");
    for path in ["claude/projects/-work-proj/cccc-1.jsonl", "codex/sessions/2026/11/01/rollout-2026-11-01T10-00-00-2f3a9c52-1111-4222-8333-444455556666.jsonl"] {
        let full = dir.0.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        let file = std::fs::File::create(&full).unwrap();
        file.set_len(MAX_RECORD + 1).unwrap(); // a hole: no bytes are written
    }
    assert_eq!(read("claude", &dir.0.join("claude"), "cccc-1", 1 << 20).unwrap_err(), Refusal::TooLarge);
    assert_eq!(read("codex", &dir.0.join("codex"), "2f3a9c52-1111-4222-8333-444455556666", 1 << 20).unwrap_err(), Refusal::TooLarge);
}
