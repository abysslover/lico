//! The tests of `kin.rs` (`M25-P27`): what a record says of the sub-agents around it, the tally of a home, the card of the Deleted ones. The records are made here, in a private folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{json, Value};

use super::super::index;
use super::*;

struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("lico_kin_{tag}_{}", lico_util::random::random_hex(6)));
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn at(path: &Path, secs: u64) {
    fs::File::options().write(true).open(path).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
}

/// A Codex record: the `session_meta` line (with the `source` given), `filler` lines of `fill` kilobytes of the program's instructions, then the first question.
fn codex(home: &Path, sid: &str, cwd: &str, source: Value, fill: &[usize], question: &str, mtime: u64) -> PathBuf {
    let dir = home.join("sessions/2026/11/12");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("rollout-2026-11-12T10-00-00-{sid}.jsonl"));
    let mut lines = vec![json!({"type": "session_meta", "payload": {"id": sid, "cwd": cwd, "source": source}}).to_string()];
    for kb in fill {
        let text = "x".repeat(kb * 1024);
        lines.push(json!({"type": "response_item", "payload": {"type": "message", "role": "developer", "content": [{"type": "input_text", "text": text}]}}).to_string());
    }
    lines.push(json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": question}]}}).to_string());
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    at(&path, mtime);
    path
}

fn spawned(parent: &str) -> Value {
    json!({"subagent": {"thread_spawn": {"parent_thread_id": parent, "depth": 1}}})
}

fn claude(home: &Path, sid: &str, cwd: &str, mtime: u64) -> PathBuf {
    let dir = home.join("projects/p1");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{sid}.jsonl"));
    fs::write(&path, format!("{{\"type\":\"user\",\"cwd\":\"{cwd}\",\"message\":{{\"role\":\"user\",\"content\":\"a question\"}}}}\n")).unwrap();
    at(&path, mtime);
    path
}

fn rec(id: &str, cwd: &str, mtime: u64, kin: Kin) -> Scanned {
    (id.into(), cwd.into(), format!("title {id}"), mtime, PathBuf::from(format!("/r/{id}")), kin)
}

fn sub(parent: &str) -> Kin {
    Kin { sub: true, parent: Some(parent.into()), own: 0 }
}

#[test]
fn a_codex_thread_is_a_sub_agent_when_its_first_line_says_so_and_it_names_the_thread_that_started_it() {
    let one = |source: Value| of_codex_meta(&json!({"id": "t", "source": source}));
    assert_eq!(one(spawned("th-parent")), Kin { sub: true, parent: Some("th-parent".into()), own: 0 });
    assert_eq!(one(json!("cli")), Kin::default(), "an ordinary thread names its program");
    assert_eq!(of_codex_meta(&json!({"id": "t"})), Kin::default(), "no source: an ordinary thread");
    assert_eq!(one(json!({"subagent": "review"})), Kin { sub: true, parent: None, own: 0 }, "a sub-agent that does not say whose it is: no card, and counted nowhere");
    assert_eq!(one(spawned("../etc")).parent, None, "an id that is no session id names nobody");
    assert_eq!(one(spawned("")).parent, None);
}

#[test]
fn the_sub_agents_of_a_claude_conversation_are_the_regular_jsonl_files_of_its_own_folder() {
    let home = scratch("files");
    let record = claude(&home, "cl-1", "/w", 10);
    assert_eq!(claude_files(&record, "cl-1"), 0, "no folder, none");
    let dir = home.join("projects/p1/cl-1/subagents");
    fs::create_dir_all(dir.join("folder.jsonl")).unwrap();
    for name in ["agent-a.jsonl", "agent-b.jsonl", "agent-c.jsonl", "notes.txt", "agent-d.jsonl.tmp"] {
        fs::write(dir.join(name), "{}\n").unwrap();
    }
    lico_os::unix::fs::symlink(dir.join("agent-a.jsonl"), dir.join("linked.jsonl")).unwrap();
    assert_eq!(claude_files(&record, "cl-1"), 3, "a folder, a link and a file of another kind are no sub-agents");
    assert_eq!(claude_files(&record, "cl-other"), 0, "another conversation has its own folder");
}

#[test]
fn the_head_of_a_codex_record_reaches_the_first_question_past_the_programs_long_instructions() {
    let home = scratch("head");
    let long = codex(&home, "th-long", "/w", json!("cli"), &[70, 40, 120], "fix the sidebar width", 10); // the question stands at about 230 KiB
    let found = index::codex_home(&home).found;
    let title = &found.iter().find(|r| r.0 == "th-long").unwrap().2;
    assert!(title.starts_with("fix the sidebar width"), "the question is the title, not `codex (th-long)`: {title}");
    fs::remove_file(long).unwrap();
    codex(&home, "th-far", "/w", json!("cli"), &[200, 200, 200], "never reached", 20); // past the bound of 512 KiB
    let again = index::codex_home(&home).found;
    assert_eq!(again.iter().find(|r| r.0 == "th-far").unwrap().2, "codex (th-far)", "the head is read to its bound and no further: the id stands for the title");
}

#[test]
fn a_sub_agent_record_carries_its_mark_and_its_parent_and_a_conversation_carries_the_files_of_its_own() {
    let home = scratch("heads");
    codex(&home, "th-main", "/w", json!("cli"), &[], "the main question", 10);
    codex(&home, "th-helper", "/w", spawned("th-main"), &[], "a helper's task", 11);
    let found = index::codex_home(&home).found;
    let kin = |id: &str| found.iter().find(|r| r.0 == id).unwrap().5.clone();
    assert_eq!(kin("th-main"), Kin::default());
    assert_eq!(kin("th-helper"), Kin { sub: true, parent: Some("th-main".into()), own: 0 });

    let claude_home = scratch("heads_claude");
    claude(&claude_home, "cl-main", "/w", 10);
    let dir = claude_home.join("projects/p1/cl-main/subagents");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("agent-1.jsonl"), "{}\n").unwrap();
    fs::write(dir.join("agent-2.jsonl"), "{}\n").unwrap();
    let found = index::claude_home(&claude_home).found;
    assert_eq!(found.len(), 1, "the files of the sub-agents are not records of the list");
    assert_eq!(found[0].5, Kin { sub: false, parent: None, own: 2 });
}

#[test]
fn a_conversation_counts_every_descendant_a_helper_of_a_helper_counts_for_the_conversation_it_came_from() {
    let found = vec![
        rec("root", "/w", 10, Kin::default()),
        rec("a", "/w", 11, sub("root")),
        rec("b", "/elsewhere", 12, sub("root")),
        rec("c", "/w", 13, sub("a")),
        rec("d", "/w", 14, sub("c")),
        rec("lone", "/w", 15, Kin::default()),
    ];
    let t = tally(&found, true);
    assert_eq!(t.counts.get("root"), Some(&4), "a, b, c and d");
    assert_eq!((t.counts.get("a"), t.counts.get("c"), t.counts.get("lone")), (None, None, None), "a helper is counted for no helper, a conversation without any has no number");
    assert!(t.orphans.is_empty());
}

#[test]
fn the_sub_agents_whose_conversation_is_gone_are_one_card_dated_by_the_newest_and_in_its_folder() {
    let found = vec![
        rec("x1", "/old", 100, sub("gone")),
        rec("x2", "/new", 300, sub("gone")),
        rec("x3", "/mid", 200, sub("x1")), // a helper of a helper: the same missing conversation
        rec("y1", "/w", 250, sub("other-gone")),
        rec("kept", "/w", 50, Kin::default()),
        rec("k1", "/w", 60, sub("kept")),
    ];
    let t = tally(&found, true);
    assert_eq!(
        t.orphans,
        [
            Orphans { id: "gone".into(), cwd: "/new".into(), updated: 300, count: 3 },
            Orphans { id: "other-gone".into(), cwd: "/w".into(), updated: 250, count: 1 },
        ],
        "one card for each missing conversation, the newest first, in the folder and at the date of its newest sub-agent"
    );
    assert_eq!(t.counts.get("kept"), Some(&1), "a conversation that is there keeps its own");
    assert_eq!(t.counts.get("gone"), None, "the Deleted card has the number, the tally of the live ones does not");
}

#[test]
fn a_home_that_left_older_records_out_makes_no_card_of_a_missing_parent_but_counts_the_ones_it_has() {
    let found = vec![rec("root", "/w", 10, Kin::default()), rec("a", "/w", 11, sub("root")), rec("b", "/w", 12, sub("older-than-the-index"))];
    let t = tally(&found, false);
    assert!(t.orphans.is_empty(), "the parent may be one of the records left out: it is not known to be gone");
    assert_eq!(t.counts.get("root"), Some(&1));
}

#[test]
fn a_ring_of_sub_agents_a_chain_that_is_too_long_and_a_sub_agent_of_nobody_are_counted_nowhere_and_end() {
    let mut found = vec![rec("r1", "/w", 1, sub("r2")), rec("r2", "/w", 2, sub("r1")), rec("self", "/w", 3, sub("self")), rec("nobody", "/w", 4, Kin { sub: true, parent: None, own: 0 }), rec("under", "/w", 5, sub("nobody"))];
    let t = tally(&found, true);
    assert!(t.counts.is_empty() && t.orphans.is_empty(), "{t:?}");
    // a chain of MAX_DEPTH + 1 helpers ends at the conversation, one step too far
    found = vec![rec("root", "/w", 1, Kin::default())];
    for n in 0..=MAX_DEPTH {
        found.push(rec(&format!("h{n}"), "/w", 2 + n as u64, sub(&if n == 0 { "root".to_string() } else { format!("h{}", n - 1) })));
    }
    let t = tally(&found, true);
    assert_eq!(t.counts.get("root"), Some(&(MAX_DEPTH as u32)), "the helper at the end of a chain longer than the bound is the one that is not counted");
}

#[test]
fn what_a_conversation_keeps_in_files_of_its_own_is_its_number_and_adds_to_the_helpers_that_name_it() {
    let found = vec![rec("cl", "/w", 10, Kin { sub: false, parent: None, own: 5 }), rec("cx", "/w", 11, Kin::default()), rec("h", "/w", 12, sub("cx"))];
    let t = tally(&found, true);
    assert_eq!((t.counts.get("cl"), t.counts.get("cx")), (Some(&5), Some(&1)));
    let both = vec![rec("m", "/w", 10, Kin { sub: false, parent: None, own: 2 }), rec("h", "/w", 12, sub("m"))];
    assert_eq!(tally(&both, true).counts.get("m"), Some(&3), "the two ways of keeping them add up");
}

#[test]
fn the_chats_a_home_holds_are_its_records_without_the_sub_agents() {
    let home = scratch("count");
    codex(&home, "th-main", "/w", json!("cli"), &[], "the main question", 10);
    codex(&home, "th-a", "/w", spawned("th-main"), &[], "a helper's task", 11);
    codex(&home, "th-b", "/w", spawned("th-main"), &[], "another helper's task", 12);
    let found = index::codex_home(&home).found;
    assert_eq!((found.len(), index::chats_among(&found)), (3, 1), "the account card says how many chats there are, not how many records");
}

#[test]
fn the_card_of_the_deleted_ones_has_nothing_to_open_nothing_recorded_and_the_title_every_wordless_card_has() {
    let o = Orphans { id: "019a7654-1234-7000-8000-abcdef123456".into(), cwd: "/w".into(), updated: 42, count: 3 };
    let card = deleted_card("codex", ("acc-1", "Work"), o, Some("/w".into()), false);
    assert_eq!((card.provider.as_str(), card.title.as_str(), card.updated_at, card.subagents, card.deleted), ("codex", "codex (019a7654)", 42, 3, true));
    assert_eq!((card.open_session, card.file, card.turns, card.recorded, card.live), (None, None, None, false, None), "it is never the chat to resume");
    assert_eq!((card.account.as_deref(), card.account_label.as_deref(), card.cwd.as_deref(), card.global), (Some("acc-1"), Some("Work"), Some("/w"), false));
}
