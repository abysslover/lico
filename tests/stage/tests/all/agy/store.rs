//! What was said in a conversation of agy before it was opened (M25-P26): the end of it, read from the program's own store.

use lico_stage::agy::{agy_host, conversation, knows, opened, put_store, starts, store_path};
use lico_stage::agy_store::Step;
use lico_stage::{lines, wait_until, Conn, Folder, Host};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// When the first turn of `turns` begins. A turn is 14 seconds long: the words of the person come 4 seconds in, the answer after 5 and the rendered answer after 6.
pub const BASE: u64 = 1_764_000_000;
const NO_LOG: &[u8] = b"not a log of this file, said the program not a log of this file, said the program ";

/// So many questions, each after two steps of a tool, with an answer the program thought about and a second one that it renders in its own way.
pub fn turns(count: i64) -> Vec<Step> {
    let turn = |n: i64| {
        let (at, idx) = (BASE + 14 * n as u64, 5 * n);
        [
            Step::tool(idx, Some(at), &format!("TOOL-OUTPUT-{idx}")),
            Step::tool(idx + 1, Some(at + 2), &format!("TOOL-OUTPUT-{}", idx + 1)),
            Step::person(idx + 2, Some(at + 4), &format!("question {n}")),
            Step::program(idx + 3, Some(at + 5), Some(&format!("answer {n}")), Some("THINKING-NEVER-SAID"), None),
            Step::program(idx + 4, Some(at + 6), Some(&format!("plain {n}")), None, Some(&format!("shown {n}"))),
        ]
    };
    (0..count).flat_map(turn).collect()
}

/// A log beside the store that is none.
pub fn put_no_log(store: &Path) -> PathBuf {
    let log = PathBuf::from(format!("{}-wal", store.display()));
    std::fs::write(&log, NO_LOG).unwrap();
    std::fs::set_permissions(&log, std::fs::Permissions::from_mode(0o600)).unwrap();
    log
}

/// The conversation in a session; what the host answered.
#[track_caller]
pub fn open(folder: &Folder, conn: &mut Conn) -> Value {
    knows(folder, &[conversation()]);
    let made = conn.ok(json!({"op": "session.create", "kind": "agy", "cwd": folder.folder("work"), "resume_id": conversation()}));
    wait_until(|| opened(folder) == [("session/resume".to_string(), Some(conversation().to_string()))]);
    made
}

fn shown(folder: &Folder) -> (Host, Vec<String>) {
    let host = agy_host(folder);
    let made = open(folder, &mut host.conn());
    let all = lines(&host.log, made["session"].as_str().unwrap());
    (host, all)
}

#[test]
fn a_conversation_opened_again_shows_what_was_said_in_its_order_and_nothing_of_tools_and_thoughts() {
    let folder = Folder::new();
    put_store(&folder, conversation(), &turns(3));
    let (_host, all) = shown(&folder);
    let said: Vec<_> = all.iter().filter(|l| ["question", "answer", "plain", "shown"].iter().any(|word| l.contains(word))).map(String::as_str).collect();
    let want: Vec<_> = (0..3).flat_map(|n| [format!(">> question {n}"), format!("answer {n}"), format!("shown {n}")]).collect();
    assert_eq!(said, want, "each once and in order, the answer as the program renders it, and not the program's own replay");
    assert!(!all.iter().any(|l| l.contains("TOOL-OUTPUT") || l.contains("THINKING-NEVER-SAID")), "{all:?}");
}

#[test]
fn of_a_long_conversation_only_the_end_is_copied() {
    let folder = Folder::new();
    put_store(&folder, conversation(), &turns(40));
    let (_host, all) = shown(&folder);
    assert!(all.iter().any(|l| l == ">> question 39") && all.iter().any(|l| l.contains("shown 39")), "{all:?}");
    assert!(!all.iter().any(|l| l == ">> question 0" || l.contains("question 10")), "{all:?}");
    assert!(all.iter().filter(|l| l.starts_with(">> question")).count() <= 24);
}

#[test]
fn a_store_that_cannot_be_trusted_shows_nothing_and_the_conversation_opens_all_the_same() {
    for case in ["written", "another shape", "missing", "read by others"] {
        let folder = Folder::new();
        match case {
            "written" => drop(put_no_log(&put_store(&folder, conversation(), &turns(2)))),
            "another shape" => {
                let store = put_store(&folder, conversation(), &[]);
                std::fs::remove_file(&store).unwrap();
                rusqlite::Connection::open(&store).unwrap().execute_batch("CREATE TABLE steps (idx integer PRIMARY KEY, body blob)").unwrap();
                std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o600)).unwrap();
            }
            "read by others" => std::fs::set_permissions(put_store(&folder, conversation(), &turns(2)), std::fs::Permissions::from_mode(0o644)).unwrap(),
            _ => assert!(!store_path(&folder, conversation()).exists()),
        }
        let (_host, all) = shown(&folder);
        assert!(!all.iter().any(|l| l.starts_with(">> question") || l.contains("answer 0")), "{case}: {all:?}");
        assert_eq!(starts(&folder).len(), 1, "{case}");
    }
}
