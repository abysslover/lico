//! Codex compresses a conversation that has been quiet for a week. Its card is like any other, and a click brings it back.

use lico_stage::accounts::account;
use lico_stage::{calls, seeds, wait_until, Folder};
use serde_json::{json, Value};
use std::path::Path;

use crate::talks::common::{card, chats, chats_host, home_of, ids, place, text, until_said, valid};

pub const PACKED: &str = "019a2222-3333-7000-8000-000000000001";
const PLAIN: &str = "019a2222-3333-7000-8000-000000000002";
const TWIN: &str = "019a2222-3333-7000-8000-000000000003";
const BROKEN: &str = "019a2222-3333-7000-8000-000000000004";

pub fn record(id: &str, cwd: &Path, asked: &str, answered: &str) -> Vec<u8> {
    let at = |second: u32, mut line: Value| {
        line["timestamp"] = format!("2026-10-01T10:00:{second:02}Z").into();
        format!("{line}\n")
    };
    let begins = json!({"type": "session_meta", "payload": {"id": id, "cli_version": "0.167.0", "cwd": cwd}});
    [at(0, begins), at(1, seeds::codex_said("user", asked)), at(9, seeds::codex_said("assistant", answered))].concat().into_bytes()
}

#[test]
fn a_compressed_conversation_has_one_card_a_broken_one_has_none_and_a_click_opens_it_with_what_was_said() {
    let folder = Folder::new();
    let project = place(&folder, "proj");
    let run = chats_host(&folder, vec![]);
    let mut conn = run.conn();
    let codex = account(&mut conn, "codex", "X");
    let home = home_of(&folder, &codex, "codex");
    let at = 1_760_000_000;
    let put = |day: &str, id: &str, data: &[u8], packed: bool, second: u64| {
        let place = seeds::codex_place(&home, day, id);
        seeds::file(&if packed { place.with_extension("jsonl.zst") } else { place }, data, at + second);
    };
    let pack = |data: Vec<u8>| seeds::zstd_frames(&data, 200);
    put("2026-09-01", PACKED, &pack(record(PACKED, &project, "the packed question", "the packed answer")), true, 100);
    // it went on, and Codex wrote a plain file again beside the compressed one
    put("2026-10-01", TWIN, &pack(record(TWIN, &project, "the old packed text", "x")), true, 200);
    put("2026-10-01", TWIN, &record(TWIN, &project, "the plain text that went on", "y"), false, 300);
    put("2026-11-01", PLAIN, &record(PLAIN, &project, "the plain question", "the plain answer"), false, 400);
    // cut off in its second frame, before the line that names its folder ends
    let whole = seeds::zstd_frames(&record(BROKEN, &project, "never shown", "never"), 100);
    put("2026-11-01", BROKEN, &whole[..150], true, 500);

    let page = chats(&mut conn, json!({"cwd": project, "account": codex}));
    assert_eq!(ids(&page), [PLAIN, TWIN, PACKED], "the newest first, each once");
    let title = |id: &str| text(&card(&page, id)["title"]).to_string();
    assert!(title(PACKED).starts_with("the packed question") && title(TWIN).starts_with("the plain text that went on"), "{page}");
    assert_eq!((&card(&page, PACKED)["turns"], &card(&page, PLAIN)["turns"]), (&json!(2), &json!(2)));

    let made = valid(&mut conn, json!({"op": "session.create", "kind": "codex", "account": codex, "cwd": project, "mode": "auto", "resume_id": PACKED}));
    wait_until(|| calls(&folder, "codex", "thread/resume").iter().any(|params| params["threadId"] == PACKED));
    let opened = until_said(&run.log, text(&made["session"]), "the packed answer");
    for part in [format!("resumed {PACKED}"), ">> the packed question".into()] {
        assert!(opened.iter().any(|line| line.contains(&part)), "{part} in {opened:?}");
    }
}
