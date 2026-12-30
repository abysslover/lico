//! A new build of the host takes over while the program of a session is changed for one with an empty context (M36-P01): it waits for the change, and past its limit nothing that waits is lost.

use lico_stage::flows::{session_with_a_turn, three_programs};
use lico_stage::{host, lines, wait_until, wait_upto, Conn, Folder, Host, Start};
use serde_json::json;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::shared::{older_build_with_hash, try_status, try_status_within};
use crate::talks::common::{begins_anew, echoed, generation_of, host_that_goes_on, input, known, listed, place, tells, until_idle};

/// Longer than a host that becomes another build waits for a request, and longer than it waits for a change.
const PAST_REQUESTS: Duration = Duration::from_secs(3);
const PAST_CHANGES: Duration = Duration::from_secs(30);
/// Shortened `CHANGES` limit (still > 2 s `REQUESTS`) for the tests that wait for the limit to expire.
const SHORT_CHANGES_MS: &str = "2500";

/// A session of agy whose new program is held back (that of Codex is given up before the limit), a message that waits for it, and a host that is told to become another build meanwhile.
struct Changing {
    folder: Folder,
    run: Host,
    session: String,
    first: String,
    hold: PathBuf,
    build: String,
    /// The window that asked for the change: its answer may be lost with the build that would give it.
    _asks: Conn,
}

impl Changing {
    #[track_caller]
    fn of_agy(changes_ms: Option<&str>) -> Changing {
        let folder = Folder::new();
        let project = place(&folder, "work");
        let run = match changes_ms {
            Some(ms) => host(&folder, Start::default().args(three_programs(&folder, "yes")).args(["--codex-arg", "--own-numbers"]).env("LICO_RENEW_CHANGES_MS", ms)),
            None => host_that_goes_on(&folder),
        };
        let mut conn = run.conn();
        let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "agy", "painter");
        until_idle(&mut conn, &session);
        let first = known(&folder, &session);
        let (exe, build) = older_build_with_hash(&folder);
        let was = conn.ok(json!({"op": "status"}))["build"].clone();
        let hold = folder.join("agy_received.txt.hold");
        std::fs::write(&hold, "").unwrap();
        let mut asks = run.conn();
        asks.send(&json!({"op": "session.renew", "session": session, "generation": generation}));
        wait_until(|| generation_of(&mut conn, &session) == generation + 1);
        conn.ok(input(&session, generation, "m1", "written meanwhile"));
        assert_eq!(conn.call(json!({"op": "host.renew", "build": was, "exe": exe, "to": build}))["renewing"], true);
        Changing { folder, run, session, first, hold, build, _asks: asks }
    }

    fn is_the_new_build(&self) -> bool { try_status(&self.run.socket).is_some_and(|status| status["build"] == *self.build) }

    fn is_the_new_build_now(&self) -> bool { try_status_within(&self.run.socket, Duration::from_millis(250)).is_some_and(|status| status["build"] == *self.build) }
}

#[test]
fn a_new_build_waits_for_the_new_program_and_what_waits_is_said_once() {
    let all = Changing::of_agy(None);
    let began = Instant::now();
    while began.elapsed() < PAST_REQUESTS {
        assert!(!all.is_the_new_build_now(), "it did not wait for the change");
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::remove_file(&all.hold).unwrap();
    wait_upto(PAST_CHANGES, || all.is_the_new_build().then_some(()));
    let since = || {
        let record = lines(&all.run.log, &all.session);
        record.iter().position(begins_anew).map_or(vec![], |at| record[at..].to_vec())
    };
    wait_until(|| !echoed(&since(), "written meanwhile").is_empty());
    let at = ["| new context]", "written meanwhile"].map(|words| echoed(&since(), words));
    assert!(at.iter().all(|found| found.len() == 1) && at.is_sorted(), "{at:?} {:?}", since());
    let mut conn = Conn::new(&all.run.socket);
    until_idle(&mut conn, &all.session);
    assert!(conn.session(&all.session)["state"] == "running" && known(&all.folder, &all.session) != all.first);
}

#[test]
fn past_its_limit_a_new_build_leaves_the_session_where_it_was_and_its_next_start_says_what_waits() {
    let all = Changing::of_agy(Some(SHORT_CHANGES_MS));
    wait_upto(PAST_CHANGES, || all.is_the_new_build().then_some(()));
    std::fs::remove_file(&all.hold).unwrap();
    let mut conn = Conn::new(&all.run.socket);
    let now = conn.session(&all.session);
    assert!(now["state"] == "disconnected" && known(&all.folder, &all.session) == all.first, "{now}");
    conn.ok(json!({"op": "session.resume", "session": all.session, "generation": now["generation"]}));
    let record = || lines(&all.run.log, &all.session);
    wait_until(|| echoed(&record(), "written meanwhile").len() == 1);
    until_idle(&mut conn, &all.session);
    assert!(!record().iter().any(begins_anew) && echoed(&record(), "written meanwhile").len() == 1);
}

#[test]
fn past_its_limit_in_a_change_to_another_program_a_new_build_answers_and_the_session_is_as_it_was() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host(&folder, Start::default().args(three_programs(&folder, "yes")).args(["--codex-arg", "--own-numbers"]).env("LICO_RENEW_CHANGES_MS", SHORT_CHANGES_MS));
    let mut conn = run.conn();
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "writer");
    until_idle(&mut conn, &session);
    let first = known(&folder, &session);
    let (exe, build) = older_build_with_hash(&folder);
    let was = conn.ok(json!({"op": "status"}))["build"].clone();
    let hold = folder.join("agy_received.txt.hold");
    std::fs::write(&hold, "").unwrap();
    let mut asks = run.conn();
    asks.send(&json!({"op": "session.renew", "session": session, "generation": generation, "kind": "agy"}));
    wait_until(|| folder.join("agy_received.txt").exists());
    assert_eq!(conn.call(json!({"op": "host.renew", "build": was, "exe": exe, "to": build}))["renewing"], true);
    wait_upto(PAST_CHANGES, || try_status(&run.socket).is_some_and(|status| status["build"] == *build).then_some(()));
    std::fs::remove_file(&hold).unwrap();
    let mut conn = Conn::new(&run.socket);
    assert_eq!(listed(&mut conn), [session.as_str()], "none was made beside it");
    assert!(conn.session(&session)["state"] == "running" && known(&folder, &session) == first);
    tells(&mut conn, &session, "still here");
    wait_until(|| !echoed(&lines(&run.log, &session), "still here").is_empty());
}
