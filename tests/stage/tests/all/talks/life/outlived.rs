//! A program that has ended can leave a helper behind that still holds its output. What such a helper writes is nobody's word any more, and its end is not the end of the program that came after.

use lico_stage::{host, lines, new_session, proc, received, wait_until, Conn, Folder, Host, Programs, Start};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::talks::common::{generation_of, input, said, tells, until_idle, waiting};

const KINDS: [&str; 2] = ["claude", "codex"];

/// A session whose program was closed and left a helper behind.
struct Left {
    run: Host,
    conn: Conn,
    session: String,
    generation: i64,
    /// The program that was closed.
    old: i32,
}

#[track_caller]
fn left(folder: &Folder, kind: &str) -> Left {
    let run = host(folder, Start::default().args(Programs::new().with(folder, kind, &[]).args(folder)));
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, kind, json!({}));
    conn.ok(input(&session, generation, "l-1", "linger:300:inject"));
    wait_until(|| lines(&run.log, &session).iter().any(|line| line == "echo: linger:300:inject"));
    if kind == "claude" {
        wait_until(|| lines(&run.log, &session).iter().any(|line| line == "[turn completed]"));
    }
    let old = conn.agent_pid(&session);
    conn.ok(json!({"op": "session.close", "session": session, "generation": generation}));
    Left { run, conn, session, generation, old }
}

impl Left {
    /// The session goes on at once with a new program.
    #[track_caller]
    fn resumed(&mut self) {
        let made = self.conn.ok(json!({"op": "session.resume", "session": self.session, "generation": self.generation}));
        self.generation = made["generation"].as_i64().unwrap();
        assert_eq!(self.generation, generation_of(&mut self.conn, &self.session));
    }

    /// Lets the helper write its forged lines, and waits until the host has read the output of the old program to its end: only then is that program collected.
    #[track_caller]
    fn helper_writes(&self, folder: &Folder, kind: &str) {
        let beside = |what: &str| folder.join(&format!("{}.{what}", received(folder, kind).file_name().unwrap().to_str().unwrap()));
        std::fs::write(beside("go"), "").unwrap();
        wait_until(|| beside("injected").exists());
        wait_until(|| !std::path::Path::new(&format!("/proc/{}", self.old)).exists());
    }

    #[track_caller]
    fn nothing_forged(&mut self, kind: &str) -> Value {
        assert!(!said(&self.run.log, &self.session, "STALE-FORGED"), "{kind}: {:?}", lines(&self.run.log, &self.session));
        assert_eq!(waiting(&mut self.conn, &self.session), [Value::Null; 0], "{kind}");
        self.conn.session(&self.session)
    }
}

#[test]
fn the_end_of_a_closed_program_does_not_end_the_session_that_goes_on_after_it() {
    for kind in KINDS {
        let folder = Folder::new();
        let mut left = left(&folder, kind);
        left.resumed();
        left.helper_writes(&folder, kind);
        assert_eq!(left.conn.session(&left.session)["state"], "running", "{kind}");
        assert!(!lines(&left.run.log, &left.session).iter().any(|line| line == "[provider disconnected]"), "{kind}");
        assert!(!proc::ended(left.conn.agent_pid(&left.session)), "{kind}");
        tells(&mut left.conn, &left.session, "after");
        wait_until(|| said(&left.run.log, &left.session, "echo: after"));
    }
}

#[test]
fn what_a_helper_of_a_closed_program_writes_does_not_come_into_the_closed_session() {
    for kind in KINDS {
        let folder = Folder::new();
        let mut left = left(&folder, kind);
        left.helper_writes(&folder, kind);
        assert_eq!(left.nothing_forged(kind)["state"], "disconnected", "{kind}");
    }
}

#[test]
fn what_a_helper_of_the_old_program_writes_does_not_come_into_the_session_that_goes_on_and_the_new_turn_ends_as_usual() {
    for kind in KINDS {
        let folder = Folder::new();
        let mut left = left(&folder, kind);
        left.resumed();
        left.conn.ok(input(&left.session, left.generation, "s-1", "stall"));
        wait_until(|| lines(&left.run.log, &left.session).iter().any(|line| line == "stalling"));
        let heard = left.conn.session(&left.session)["last_event_at"].as_u64().unwrap();
        // the host counts seconds: only in a later one would a line that counted as a sign of life move the number
        wait_until(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() > heard);
        left.helper_writes(&folder, kind);
        let now = left.nothing_forged(kind);
        assert_eq!((&now["last_event_at"], &now["activity"]), (&json!(heard), &json!("working")), "{kind}: {now}");
        let end = format!("{}.end", received(&folder, kind).display());
        std::fs::write(end, "").unwrap();
        wait_until(|| lines(&left.run.log, &left.session).iter().any(|line| line == "done thinking"));
        until_idle(&mut left.conn, &left.session);
    }
}
