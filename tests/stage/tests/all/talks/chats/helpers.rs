//! The helpers a conversation called are no chats of their own: its card counts them, and what is left of a conversation that is gone is one card that says so.

use lico_stage::{seeds, Folder};
use serde_json::{json, Value};
use std::path::Path;

use super::index::{indexed, Indexed, SMALL};
use crate::talks::common::{card, chats, ids, path, place, text};

pub const MAIN: &str = "019a1111-2222-7000-8000-00000000a001";
pub const HELPER: &str = "019a1111-2222-7000-8000-00000000a002";
pub const ITS_HELPER: &str = "019a1111-2222-7000-8000-00000000a003";
pub const GONE: &str = "019a2222-3333-7000-8000-00000000f001";
pub const LONG: &str = "019a3333-4444-7000-8000-00000000b001";
const AT: u64 = 1_760_000_000;

/// A conversation of Codex: the one that called it, when one did, and the sizes (KiB) of the instructions before its first question.
pub fn conversation(home: &Path, id: &str, cwd: &Path, asked: &str, at: u64, parent: Option<&str>, instructions: &[usize]) {
    let source = parent.map_or(json!("cli"), |parent| json!({"subagent": {"thread_spawn": {"parent_thread_id": parent, "depth": 1}}}));
    let mut lines = vec![json!({"type": "session_meta", "payload": {"id": id, "cwd": cwd, "source": source}})];
    lines.extend(instructions.iter().map(|size| seeds::codex_said("developer", &"x".repeat(size << 10))));
    lines.push(seeds::codex_said("user", asked));
    seeds::record(&seeds::codex_place(home, "2026-11-12", id), &lines, at);
}

#[test]
fn helpers_are_counted_on_the_card_of_the_conversation_that_called_them_and_the_ones_of_a_lost_one_are_one_card() {
    let folder = Folder::new();
    let (main, other) = (place(&folder, "proj-main"), place(&folder, "proj-other"));
    let Indexed { mut conn, claude, codex, run: _run } = indexed(&folder, Some(SMALL));
    conversation(&codex, MAIN, &main, "the main question", AT + 10, None, &[]);
    conversation(&codex, HELPER, &other, "a helper's task", AT + 20, Some(MAIN), &[]);
    conversation(&codex, ITS_HELPER, &other, "a helper of a helper", AT + 30, Some(HELPER), &[]);
    conversation(&codex, "019a2222-3333-7000-8000-00000000f002", &other, "orphan one", AT + 40, Some(GONE), &[]);
    conversation(&codex, "019a2222-3333-7000-8000-00000000f003", &main, "orphan two", AT + 50, Some(GONE), &[]);
    conversation(&codex, LONG, &main, "fix the sidebar width", AT + 5, None, &[70, 40, 120]);
    seeds::claude(&claude, "proj-main", "cl-main", path(&main), "claude question", "answer", AT + 15);
    for n in 0..3 {
        seeds::file(&claude.join(format!("projects/proj-main/cl-main/subagents/agent-{n}.jsonl")), b"{}\n", AT);
    }

    let all = chats(&mut conn, json!({"all": true, "offset": 0, "limit": 100}));
    let cards = [GONE, "cl-main", MAIN, LONG];
    assert_eq!(ids(&all), cards, "the card of the lost one stands where its newest helper would");
    for (id, helpers, deleted) in [(MAIN, 2, false), ("cl-main", 3, false), (LONG, 0, false), (GONE, 2, true)] {
        assert_eq!((&card(&all, id)["subagents"], &card(&all, id)["deleted"]), (&json!(helpers), &json!(deleted)), "{id}");
    }
    assert!(text(&card(&all, LONG)["title"]).starts_with("fix the sidebar width"), "the first question stands behind 230 KiB of instructions: {all}");
    let gone = card(&all, GONE);
    let seen = json!([gone["updated_at"], gone["cwd"], gone["title"], gone["open_session"], gone["turns"]]);
    assert_eq!(seen, json!([AT + 50, main, "codex (019a2222)", null, null]), "of the time and the folder of its newest helper");

    // in a folder: a helper counts wherever it worked
    let here = chats(&mut conn, json!({"cwd": main}));
    assert_eq!((ids(&here), &card(&here, MAIN)["subagents"]), (cards.to_vec(), &json!(2)));
    assert_eq!(ids(&chats(&mut conn, json!({"cwd": other}))), [""; 0]);
    let recorded = chats(&mut conn, json!({"all": true, "offset": 0, "limit": 100, "recorded": true}));
    assert_eq!(recorded["total"], 3, "a lost conversation is none that could go on");
}

#[test]
fn when_older_chats_were_left_out_no_conversation_is_said_to_be_lost() {
    let folder = Folder::new();
    let project = place(&folder, "proj-scale");
    let Indexed { mut conn, codex, run: _run, .. } = indexed(&folder, Some(SMALL));
    conversation(&codex, MAIN, &project, "the oldest conversation", AT + 1, None, &[]);
    for n in 0..SMALL + 100 {
        conversation(&codex, &format!("019a4444-5555-7000-8000-{n:012}"), &project, &format!("question {n}"), AT + 200 + n, None, &[]);
    }
    conversation(&codex, HELPER, &project, "a helper of the oldest", AT + 10_000, Some(MAIN), &[]);
    let all: Value = chats(&mut conn, json!({"all": true, "offset": 0, "limit": 100}));
    assert_eq!(all["truncated"], true);
    assert!(!ids(&all).contains(&MAIN) && !ids(&all).contains(&HELPER), "the oldest is left out, and its helper is no card");
    assert!(all["items"].as_array().unwrap().iter().all(|item| item["deleted"] == false), "{all}");
}
