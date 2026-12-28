//! What the host took of a person is in the record as `>> ` lines, whole and before the answer, and goes with the session.

use super::folders::long_text;
use lico_stage::accounts::files_under;
use lico_stage::protocol::MAX_INPUT_TEXT;
use lico_stage::{host, lines, new_session, said_by_the_person, wait_until, Conn, Folder, Host, Programs, Start};
use serde_json::{json, Value};

const DONE: &str = "[turn completed]";

/// A host with one session of a kind.
struct One {
    host: Host,
    conn: Conn,
    session: String,
    generation: i64,
    folder: Folder,
}

impl One {
    fn of(kind: &str) -> One {
        let folder = Folder::new();
        let programs = if kind == "synthetic" { Vec::new() } else { Programs::new().with(&folder, kind, &[]).args(&folder) };
        let host = host(&folder, Start { sessions: u32::from(kind == "synthetic"), ..Start::default() }.args(programs));
        let mut conn = host.conn();
        let (session, generation) = match kind {
            "synthetic" => (host.sessions[0].clone(), 1),
            "claude" => new_session(&mut conn, kind, json!({"mode": "default"})),
            _ => new_session(&mut conn, kind, json!({})),
        };
        One { host, conn, session, generation, folder }
    }

    #[track_caller]
    fn give(&mut self, id: &str, text: &str) -> Value {
        self.conn.call(json!({"op": "input", "session": self.session, "generation": self.generation, "request_id": id, "text": text}))
    }

    #[track_caller]
    fn takes(&mut self, id: &str, text: &str) {
        let said = self.give(id, text);
        assert!(said["ok"] == 1 && said["duplicate"] != true, "{id}: {said}");
    }

    fn lines(&self) -> Vec<String> {
        lines(&self.host.log, &self.session)
    }

    /// The lines of the person in the record.
    fn echoes(&self) -> Vec<String> {
        self.lines().into_iter().filter(|line| line.starts_with(">> ")).collect()
    }

    /// Where a line that is in the record once stands.
    #[track_caller]
    fn place(&self, line: &str) -> usize {
        let all = self.lines();
        let places: Vec<usize> = all.iter().enumerate().filter(|(_, l)| *l == line).map(|(at, _)| at).collect();
        assert_eq!(places.len(), 1, "{line:?} in {all:?}");
        places[0]
    }
}

#[test]
fn an_input_that_is_taken_is_shown_once_and_before_its_answer_and_a_refused_one_is_not() {
    for kind in ["synthetic", "claude", "codex"] {
        let mut one = One::of(kind);
        one.takes("e-1", "hello 한글");
        assert_eq!(one.give("e-1", "hello 한글")["duplicate"], true, "{kind}: the same request again");
        one.takes("e-2", "two\nlines\n");
        assert_eq!((one.give("e-3", "a\u{1}b")["error"].take(), one.give("e-4", "")["error"].take()), (json!("bad_request"), json!("bad_request")), "{kind}");
        one.generation += 1;
        assert_eq!(one.give("e-5", "stale")["ok"], 0, "{kind}");
        one.generation -= 1;
        // what comes later is there, so all that was to come before it is
        one.takes("e-6", "the last");
        wait_until(|| one.echoes().iter().any(|line| line == ">> the last"));
        assert_eq!(one.echoes(), [">> hello 한글", ">> two", ">> lines", ">> the last"], "{kind}");
        if kind == "synthetic" {
            let answered = || one.lines().iter().position(|line| line.starts_with("echo "));
            wait_until(|| answered().is_some());
            assert!(answered() > Some(one.place(">> hello 한글")), "{:?}", one.lines());
        }
    }
}

#[test]
fn a_text_is_in_the_record_whole_up_to_the_longest_there_is_and_the_program_gets_it_as_it_was() {
    let mut one = One::of("claude");
    let text = long_text(MAX_INPUT_TEXT);
    one.takes("big-1", &text);
    let mut expected: Vec<String> = text.strip_suffix('\n').unwrap_or(&text).split('\n').map(|line| format!(">> {}", line.replace('\t', " "))).collect();
    wait_until(|| one.echoes().len() >= expected.len());
    assert!(one.echoes() == expected, "{} lines", one.echoes().len());
    wait_until(|| said_by_the_person(&one.folder) == [text.clone()]);
    // one very long line is one record
    let line = "é".repeat(MAX_INPUT_TEXT / 2);
    one.takes("big-2", &line);
    expected.push(format!(">> {line}"));
    wait_until(|| one.echoes().len() >= expected.len());
    assert!(one.echoes() == expected, "{} lines", one.echoes().len());
    // what no line of the record may hold is taken out of this one too, and the program still gets it
    let odd = "a\tb\u{202e}c\u{2028}d";
    one.takes("big-3", odd);
    expected.push(">> a bcd".into());
    wait_until(|| one.echoes().len() >= expected.len());
    assert_eq!(one.echoes()[expected.len() - 1..], expected[expected.len() - 1..]);
    wait_until(|| said_by_the_person(&one.folder).last().is_some_and(|text| text == odd));
}

#[test]
fn each_input_stands_before_the_answer_to_it_also_after_a_close_and_a_resume() {
    for kind in ["claude", "codex"] {
        let mut one = One::of(kind);
        one.takes("h-1", "question A");
        wait_until(|| one.lines().iter().any(|line| line == DONE));
        one.conn.ok(json!({"op": "session.close", "session": one.session, "generation": one.generation}));
        wait_until(|| one.conn.session(&one.session)["state"] == "disconnected");
        let back = one.conn.ok(json!({"op": "session.resume", "session": one.session, "generation": one.generation}))["generation"].as_i64().unwrap();
        assert!(back > one.generation, "{kind}");
        one.generation = back;
        wait_until(|| one.conn.session(&one.session)["state"] == "running");
        one.takes("h-2", "question B");
        wait_until(|| one.lines().iter().any(|line| line == "echo: question B"));
        let places = [">> question A", "echo: question A", "[session closed]", "[provider reconnected]", ">> question B", "echo: question B"].map(|line| one.place(line));
        assert!(places.is_sorted(), "{kind}: {:?}", one.lines());
    }
}

#[test]
fn what_was_said_is_there_after_a_host_was_killed_for_the_socket_and_for_the_command() {
    let mut one = One::of("claude");
    one.takes("r-1", "remember me\nsecond line");
    wait_until(|| one.echoes().len() == 2);
    assert!(one.conn.session(&one.session)["seq"].as_i64() >= Some(1));
    one.host.stop();
    let host = host(&one.folder, Start::default().args(Programs::new().with(&one.folder, "claude", &[]).args(&one.folder)));
    let mut conn = host.conn();
    let of_the_person = |answer: &Value| -> Vec<String> {
        answer["lines"].as_array().unwrap().iter().map(|line| line[1].as_str().unwrap().to_string()).filter(|text| text.starts_with(">> ")).collect()
    };
    let expected = [">> remember me", ">> second line"];
    assert_eq!(of_the_person(&conn.ok(json!({"op": "snapshot", "session": one.session}))), expected);
    let after = conn.session(&one.session)["seq"].as_i64().unwrap() + 1;
    let said = host.cli(&["history", &one.session, &after.to_string(), "50"]);
    assert!(said.status.success(), "{}", String::from_utf8_lossy(&said.stderr));
    assert_eq!(of_the_person(&serde_json::from_slice(&said.stdout).unwrap()), expected);
}

#[test]
fn a_deleted_session_leaves_no_copy_of_what_was_said_to_it() {
    let canary = "F9CANARY7q3x";
    for kind in ["claude", "codex"] {
        let mut one = One::of(kind);
        let text: Vec<String> = (0..20).map(|n| format!("line {n} {canary}")).collect();
        one.takes("r-1", &text.join("\n"));
        wait_until(|| one.echoes().len() == 20);
        let copies = || files_under(&one.host.log).iter().map(|(_, data)| data.windows(canary.len()).filter(|w| *w == canary.as_bytes()).count()).sum::<usize>();
        assert!(copies() >= 20, "{kind}: it is there while the session is");
        one.conn.ok(json!({"op": "session.purge", "session": one.session, "generation": one.generation}));
        assert_eq!(copies(), 0, "{kind}");
    }
}
