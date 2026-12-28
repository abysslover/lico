//! M25-P32 / M33-P04: left column asks the host again when its first listing found no host, and every protocol error code has plain words.

use lico_stage::{proc, protocol, repo, Desk};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

struct RestoreSocketAndHost {
    socket: PathBuf,
    pid: i32,
}

impl Drop for RestoreSocketAndHost {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.socket, Permissions::from_mode(0o600));
        proc::signal(self.pid, libc::SIGCONT);
    }
}

#[test]
fn the_left_column_whose_first_listing_found_no_host_asks_again_and_fills_in_when_the_host_is_there() {
    let desk = Desk::new();
    desk.host(0, &[]);
    desk.conn().ok(json!({"op": "settings.set", "fold_answers": true}));
    let host_pid = desk.host_pid().expect("host pid");
    let _guard = RestoreSocketAndHost { socket: desk.socket.clone(), pid: host_pid };

    // Freeze the host before the window starts so it answers nothing until let go.
    proc::signal(host_pid, libc::SIGSTOP);
    let window = desk.open();

    let sb0 = window.ui()["sidebar"].clone();
    assert!(
        sb0.is_object() && (sb0["cwd"].is_null() || sb0["cwd"] == ""),
        "the host has said nothing yet: nothing is listed: {sb0}"
    );
    // Close the socket to every new connection, then let the host go so the first listing gets host_unreachable.
    std::fs::set_permissions(&desk.socket, Permissions::from_mode(0o000)).unwrap();
    proc::signal(host_pid, libc::SIGCONT);

    let missed = window.until(|u| {
        u["sidebar"]["error"] == "host_unreachable" && u["sidebar"]["cwd"].as_str().unwrap_or("").is_empty()
    });
    assert_eq!(
        missed["sidebar"]["error"], "host_unreachable",
        "the first listing found no host: this is what the owner saw"
    );
    // It keeps asking, and keeps failing, while the socket is closed.
    std::thread::sleep(Duration::from_millis(2200));
    let still = window.ui()["sidebar"].clone();
    assert!(still.is_object() && still["cwd"].as_str().unwrap_or("").is_empty(), "{still}");

    std::fs::set_permissions(&desk.socket, Permissions::from_mode(0o600)).unwrap();
    let filled = window.until(|u| !u["sidebar"]["cwd"].as_str().unwrap_or("").is_empty());
    let sb = &filled["sidebar"];
    assert!(
        !sb["cwd"].as_str().unwrap_or("").is_empty() && sb["error"].is_null(),
        "the column asked again and shows its folder: cwd={} error={}",
        sb["cwd"],
        sb["error"]
    );
    assert!(
        sb["total_entries"].as_u64().unwrap_or(0) > 0,
        "the listing came with the folder: both are set when the answer is handled"
    );
    // The lines are reported once they are drawn, a frame later.
    let drawn = window.until(|u| u["sidebar"]["entries"].as_array().is_some_and(|e| !e.is_empty()));
    assert!(!drawn["sidebar"]["entries"].as_array().unwrap().is_empty() && drawn["sidebar"]["cwd"] == sb["cwd"]);
}

#[test]
fn every_code_of_the_protocol_has_plain_words_in_the_window() {
    let table = std::fs::read_to_string(repo().join("components/gui-primitives/src/words.rs")).unwrap();
    let mut said: BTreeMap<String, String> = BTreeMap::new();
    for line in table.lines() {
        if !line.starts_with(' ') {
            continue;
        }
        let trimmed = line.trim_start_matches(' ');
        let Some((lhs, rhs)) = trimmed.split_once(" => ") else { continue };
        let Some(words) = rhs.strip_prefix('"').and_then(|s| s.strip_suffix("\",")) else { continue };
        if words.is_empty() || words.contains('"') || !lhs.starts_with('"') || !lhs.ends_with('"') {
            continue;
        }
        if !lhs.bytes().all(|b| b.is_ascii_lowercase() || matches!(b, b'_' | b'"' | b' ' | b'|')) {
            continue;
        }
        for part in lhs.split('|') {
            let code = part.trim().trim_matches('"');
            if !code.is_empty() && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
                said.insert(code.to_string(), words.to_string());
            }
        }
    }
    let missing: Vec<&str> = protocol::errors().into_iter().filter(|code| !said.contains_key(*code)).collect();
    assert!(missing.is_empty(), "a code without words: {missing:?}");
    let has_snake = |s: &str| {
        s.as_bytes().windows(3).any(|w| w[0].is_ascii_lowercase() && w[1] == b'_' && w[2].is_ascii_lowercase())
    };
    let raw_codes: Vec<&str> = said.values().map(String::as_str).filter(|w| has_snake(w)).collect();
    assert!(raw_codes.is_empty(), "words that hold a code: {raw_codes:?}");
}
