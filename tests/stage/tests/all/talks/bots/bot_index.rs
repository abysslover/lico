//! M25-P28c-4a: the index of the files of a pinned Bot, the host's part (`bot.find`, `lico bot find`, background build, file changes, unpin & delete cleanup, private modes).

use super::common::{bot_list, file_hits, file_paths, files_world, find, fresh_files, index_host, mode, pin, say, PRIVATE_NOTE};
use lico_stage::Folder;
use serde_json::json;
use std::path::PathBuf;

fn has_passed_over_line(text: &str) -> bool {
    text.lines().any(|l| {
        let Some(rest) = l.strip_prefix("files: 4 of 4 that hold every word (4 read, ") else { return false };
        let Some(num) = rest.strip_suffix(" passed over)") else { return false };
        !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit())
    })
}

#[test]
fn the_first_search_reads_all_and_starts_the_index_and_a_later_one_reads_only_what_can_hold_the_words() {
    let folder = Folder::new();
    let h = index_host(&folder);
    let mut conn = h.conn();
    let a = files_world(&folder);
    let made = pin(&mut conn, &a, "claude", json!({}));
    assert_eq!(made["ok"], 1, "{made}");
    let address = made["address"].as_str().unwrap().to_string();

    let first = find(&mut conn, &address, "ferry", json!({"kind": "files"}));
    assert!(first["ok"] == 1 && matches!(first["index"]["state"].as_str(), Some("none" | "building")) && first["index"]["covered"] == 0, "{first}");
    assert!(first["files"] == 4 && file_paths(&first) == ["d0/f00.txt", "d0/f20.txt", "d0/f40.txt", "ferry-notes.md"], "{first}");
    assert!(first["text"].as_str().unwrap().contains("index: "));
    assert!(find(&mut conn, &address, "ferry", json!({"kind": "commits"}))["index"].is_null());

    let second = fresh_files(&mut conn, &address, "ferry");
    let index = &second["index"];
    let covered = index["covered"].as_u64().unwrap();
    let unread = index["unread"].as_u64().unwrap();
    assert!(index["uncovered"] == 0 && index["unusable"] == 0 && index["failed"].is_null() && covered >= 64, "{index}");
    assert_eq!(unread, covered - 4, "{index}");
    assert!(second["files"] == first["files"] && file_paths(&second) == file_paths(&first) && file_hits(&second) == file_hits(&first));
    let second_text = second["text"].as_str().unwrap();
    assert!(second_text.contains(&format!("index: fresh ({covered} files in it, {unread} of them not read, 0 not in it)")), "{second_text}");
    assert!(has_passed_over_line(second_text), "{second_text}");

    for (query, count) in [
        ("ferry binder", 3),
        ("notes ferry", 1),
        ("nothing", 30),
        ("nothing see HERE", 30),
        (PRIVATE_NOTE, 0),
        ("hunter2", 0),
        ("nonexistentword", 0),
        ("blue binder timetable", 3),
    ] {
        let said = find(&mut conn, &address, query, json!({"kind": "files", "limit": 30}));
        assert!(said["files"] == count && said["index"]["state"] == "fresh", "{query}: {said}");
        let whole = said["text"].as_str().unwrap();
        let body = whole.split_once('\n').map_or("", |(_, b)| b);
        assert!(!body.contains(PRIVATE_NOTE) && !whole.contains("MIIE") && !whole.contains("secrets.txt") && !whole.contains("blob.bin") && !whole.contains("key.txt"), "{whole}");
    }
    let many = find(&mut conn, &address, "nothing", json!({"kind": "files", "limit": 30}));
    assert!(many["text"].as_str().unwrap().contains("files: 30 of 57 that hold every word"), "{}", many["text"]);
    let password = find(&mut conn, &address, "password", json!({"kind": "files"}));
    assert!(password["text"].as_str().unwrap().contains("  settings.txt:1: password: <hidden>"), "{}", password["text"]);

    let via_cli = h.cli(&["bot", "find", &address, "ferry", "--kind", "files"]);
    let out = String::from_utf8_lossy(&via_cli.stdout);
    assert!(via_cli.status.code() == Some(0) && out.contains("index: fresh (") && out.contains("d0/f20.txt:2: The ferry timetable is in the blue binder."), "{out}");
}

#[test]
fn a_file_written_changed_or_deleted_after_the_index_is_found_as_it_is_and_the_index_is_made_again() {
    let folder = Folder::new();
    let h = index_host(&folder);
    let mut conn = h.conn();
    let a = files_world(&folder);
    let address = pin(&mut conn, &a, "claude", json!({}))["address"].as_str().unwrap().to_string();
    let covered = fresh_files(&mut conn, &address, "ferry")["index"]["covered"].as_u64().unwrap();

    std::fs::write(a.join("d1/new.txt"), "a new file about the ferry\n").unwrap();
    let added = find(&mut conn, &address, "ferry", json!({"kind": "files"}));
    assert!(added["files"] == 5 && file_paths(&added).iter().any(|p| p == "d1/new.txt"), "{added}");
    assert!(matches!(added["index"]["state"].as_str(), Some("building" | "partial" | "fresh")));
    assert!(matches!(added["index"]["uncovered"].as_u64(), Some(0 | 1)), "{}", added["index"]);
    assert_eq!(fresh_files(&mut conn, &address, "ferry")["index"]["covered"].as_u64(), Some(covered + 1));

    std::fs::write(a.join("d0/f00.txt"), "this file is not about it any more, and longer than before\n").unwrap();
    let changed = find(&mut conn, &address, "ferry", json!({"kind": "files"}));
    assert!(changed["files"] == 4 && !file_paths(&changed).iter().any(|p| p == "d0/f00.txt"), "{changed}");
    let settled = fresh_files(&mut conn, &address, "ferry");
    assert!(settled["files"] == 4 && !file_paths(&settled).iter().any(|p| p == "d0/f00.txt"), "{settled}");

    std::fs::remove_file(a.join("d0/f40.txt")).unwrap();
    let gone = find(&mut conn, &address, "ferry", json!({"kind": "files"}));
    assert!(gone["files"] == 3 && !file_paths(&gone).iter().any(|p| p == "d0/f40.txt") && gone["index"]["uncovered"] == 0, "{gone}");
}

#[test]
fn an_unpinned_bot_loses_its_index_and_the_files_of_the_index_are_private_to_the_owner() {
    let folder = Folder::new();
    let h = index_host(&folder);
    let mut conn = h.conn();
    let a = files_world(&folder);
    let made = pin(&mut conn, &a, "claude", json!({}));
    let address = made["address"].as_str().unwrap().to_string();
    let bot = made["bot"].as_str().unwrap().to_string();
    fresh_files(&mut conn, &address, "ferry");

    let kept = folder.join(&format!("bot_index/{bot}"));
    assert!(kept.is_dir() && mode(&kept) == 0o700, "{}", kept.display());
    let entries: Vec<PathBuf> = std::fs::read_dir(&kept).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(!entries.is_empty());
    let names: Vec<String> = entries.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert!(names.iter().any(|n| n == "manifest") && names.iter().any(|n| n.ends_with(".fm")) && !names.iter().any(|n| n.ends_with(".tmp")), "{names:?}");
    for path in &entries {
        assert_eq!(mode(path), 0o600, "{}", path.display());
        let raw = std::fs::read(path).unwrap();
        assert!(!raw.windows(PRIVATE_NOTE.len()).any(|w| w == PRIVATE_NOTE.as_bytes()) && !raw.windows(6).any(|w| w == b"MIIEow"), "{}", path.display());
    }
    conn.ok(json!({"op": "bot.unpin", "bot": &address}));
    assert!(!kept.exists(), "the index goes with the Bot");
    assert_eq!(find(&mut conn, &address, "ferry", json!({}))["ok"], 0);
}

#[test]
fn a_session_that_is_deleted_takes_the_index_of_its_bot_with_it() {
    let folder = Folder::new();
    let h = index_host(&folder);
    let mut conn = h.conn();
    let a = files_world(&folder);
    let made = pin(&mut conn, &a, "claude", json!({}));
    let address = made["address"].as_str().unwrap().to_string();
    let bot = made["bot"].as_str().unwrap().to_string();
    let sid = made["session"].as_str().unwrap().to_string();
    fresh_files(&mut conn, &address, "ferry");

    let kept = folder.join(&format!("bot_index/{bot}"));
    assert!(kept.join("manifest").is_file(), "{}", kept.display());
    say(&mut conn, &h.log, &sid, "hello");
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.close", "session": &sid, "generation": g}));
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.purge", "session": &sid, "generation": g}));
    assert_eq!(bot_list(&mut conn)["bots"], json!([]));
    assert!(!kept.exists());
}
