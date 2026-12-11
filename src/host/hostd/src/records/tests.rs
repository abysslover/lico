//! The tests of what the host keeps of the records (`M25-P20`): the name of a new session, the counts of the command `records check` and `records chats`, and the SHA-256 of what each compressed
//! frame decodes to (the hash is the host's, `conv_archive::sha256`, until it is a component). The adapters are tested in the component `lico-records`; the records written here are the ones it
//! gives its tests (`lico_records::testing`), small and invented, never a file of the owner's.

use std::io::Read;

use lico_agy_store::testing::{LAYOUT, MEASURED};
use lico_records::testing::{claude, message, meta, put, ID};
use lico_records::{Found, Said};
use lico_zstd::testing::{fixture, made_of, FIXTURES, MANIFEST};
use lico_zstd::Frames;
use serde_json::json;

use super::*;
use crate::conv_archive::sha256::hex_of;
use crate::handoff::Scratch;

#[test]
fn the_new_session_is_named_by_the_title_the_program_gave_else_by_the_first_question() {
    let one = |title: Option<&str>, text: &str| Found { program: "codex", id: ID.into(), versions: vec![], folder: None, title: title.map(String::from), said: vec![Said { user: true, text: text.into(), at: None }], left_out: 0, skipped: 0 };
    assert_eq!(name_of(&one(Some("Given title"), "a question")), "Given title");
    assert_eq!(name_of(&one(None, "How do I read this record?")), "How do I read this record?");
    assert!(name_of(&one(None, "")).starts_with("codex ("));
}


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


fn decoded(bytes: &[u8], limit: u64) -> (std::io::Result<Vec<u8>>, Option<lico_zstd::Fault>) {
    let mut frames = Frames::new(bytes, limit);
    let mut out = Vec::new();
    let outcome = frames.read_to_end(&mut out).map(|_| out);
    (outcome, frames.fault())
}

#[test]
fn every_frame_that_the_real_program_made_decodes_to_the_sha256_it_was_made_from() {
    let mut checked = 0;
    for line in MANIFEST.lines() {
        let name = line.split(' ').next().unwrap();
        if matches!(name, "window_16m" | "window_128m" | "with_dictionary") {
            continue;
        }
        let (len, sha) = made_of(name);
        let out = decoded(fixture(name), 64 << 20).0.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!((out.len(), hex_of(&out)), (len, sha), "{name}");
        checked += 1;
    }
    assert_eq!(checked, 22, "a fixture that is not decoded here is not tested");
    assert_eq!(FIXTURES.len(), MANIFEST.lines().count(), "the files and the manifest agree");
}

