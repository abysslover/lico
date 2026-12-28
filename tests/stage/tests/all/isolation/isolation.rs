//! What the program of a session is given of the host's environment and where it works, and that a deleted session is gone from the disk with all it had.

use lico_stage::accounts::files_under;
use lico_stage::proc::ended;
use lico_stage::{host, lines, new_session, texts_of, wait_until, wait_upto, Conn, Folder, Host, Programs, Start};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

const CANARY: &str = "LICO_SYNTH_CANARY_isolation_0000000000000000";
/// Longer than an ending program needs to say its last words.
const A_MOMENT: Duration = Duration::from_millis(700);

fn codex(folder: &Folder, start: Start, more: &[&str]) -> Host {
    host(folder, start.args(Programs::new().with(folder, "codex", more).args(folder)))
}

fn input(session: &(String, i64), id: &str, text: &str) -> Value {
    json!({"op": "input", "session": session.0, "generation": session.1, "request_id": id, "text": text})
}

/// The files of a session in the record and their sizes.
fn files_of(log: &Path, session: &str) -> Vec<(String, u64)> {
    let files = std::fs::read_dir(log).unwrap().map(|entry| entry.unwrap());
    let mut files: Vec<_> = files.map(|e| (e.file_name().into_string().unwrap(), e.metadata().map_or(0, |m| m.len()))).filter(|(name, _)| name.starts_with(session)).collect();
    files.sort();
    files
}

#[test]
fn a_program_is_given_a_short_list_of_names_and_a_folder_of_its_own() {
    let folder = Folder::new();
    let host = codex(&folder, Start::default().env("LICO_HOST_SECRET", CANARY).env("AWS_SECRET_ACCESS_KEY", CANARY), &[]);
    let mut conn = host.conn();
    // a session without an account runs in the home of the person and is given the three names of the desktop session with it
    let allowed = ["PATH", "HOME", "LANG", "CODEX_HOME", "LC_CTYPE", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "SSH_AUTH_SOCK", "LICO_SESSION", "TMPDIR"];
    let places = folder.join("workspaces");
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;
    let mut folders = Vec::new();
    for _ in 0..2 {
        let session = new_session(&mut conn, "codex", json!({}));
        conn.ok(input(&session, "env", "env"));
        let own = places.join(&session.0);
        let said = texts_of(&host.log, &session.0, "[turn completed]");
        let names: Vec<&str> = said.iter().filter_map(|line| line.strip_prefix("ENV ")).collect();
        assert!(!names.is_empty() && names.iter().all(|name| allowed.contains(name)), "{names:?}");
        assert!(!said.iter().any(|line| line.contains(CANARY)));
        assert!(said.contains(&format!("CWD {}", own.display())) && said.contains(&"CWDMODE 700".to_string()), "{said:?}");
        folders.push(own);
    }
    assert!(folders[0] != folders[1] && mode(&places) == 0o700);
}

fn has_said(host: &Host, conn: &mut Conn, session: &(String, i64)) {
    conn.ok(input(session, "c", &format!("keep nothing {CANARY}")));
    let said = texts_of(&host.log, &session.0, "[turn completed]");
    assert!(said.iter().any(|line| line.contains(CANARY)));
}

#[test]
fn a_deleted_session_leaves_nothing_behind_and_nothing_comes_back_and_the_others_are_untouched() {
    let folder = Folder::new();
    // a program that does not end by itself when its input does
    let host = codex(&folder, Start::default(), &["--survive-eof"]);
    let mut conn = host.conn();
    let (doomed, kept) = (new_session(&mut conn, "codex", json!({})), new_session(&mut conn, "codex", json!({})));
    has_said(&host, &mut conn, &doomed);
    has_said(&host, &mut conn, &kept);
    let before = files_of(&host.log, &kept.0);
    let program = conn.agent_pid(&doomed.0);
    let place = folder.join("workspaces").join(&doomed.0);
    assert!(place.is_dir() && !before.is_empty());

    let purge = |session: &(String, i64), generation: i64| json!({"op": "session.purge", "session": session.0, "generation": generation});
    assert_eq!(conn.refused(purge(&doomed, doomed.1 + 7)), "stale_generation");
    assert!(!files_of(&host.log, &doomed.0).is_empty() && place.is_dir(), "a purge of another generation removes nothing");
    assert_eq!(conn.ok(purge(&doomed, doomed.1))["session"], doomed.0);
    wait_upto(Duration::from_secs(2), || ended(program).then_some(()));
    let nothing_left = || {
        let left: Vec<_> = files_under(folder.path()).into_iter().map(|(path, _)| path).filter(|path| path.file_name().unwrap().to_string_lossy().contains(&doomed.0)).collect();
        assert!(files_of(&host.log, &doomed.0).is_empty() && !place.exists() && left.is_empty(), "{left:?}");
    };
    nothing_left();
    assert_eq!(conn.refused(input(&doomed, "again", "x")), "unknown_session");
    assert_eq!(files_of(&host.log, &kept.0), before);
    let status = conn.ok(json!({"op": "status"}));
    assert_eq!(status["sessions"].as_array().unwrap().iter().map(|s| &s["session"]).collect::<Vec<_>>(), [&json!(kept.0)]);
    conn.ok(input(&kept, "more", "still here"));
    texts_of(&host.log, &kept.0, "echo: still here");
    // its program has ended meanwhile, and that brings no record back
    std::thread::sleep(A_MOMENT);
    nothing_left();

    // the late words of a program that was at work are dropped too
    let busy = conn.ok(json!({"op": "session.create", "kind": "synthetic", "rate": 10000, "history": 0, "payload": 4096}));
    let busy = (busy["session"].as_str().unwrap().to_string(), busy["generation"].as_i64().unwrap());
    wait_until(|| lines(&host.log, &busy.0).len() > 100);
    conn.ok(purge(&busy, busy.1));
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(files_of(&host.log, &busy.0), []);
}
