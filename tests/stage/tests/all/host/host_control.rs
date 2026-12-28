//! What reaches a session: an input for another generation or session is refused and never given to it, one that is sent again after a lost answer is given once, and the HTTP door of the host
//! wants its secret, its own name as `Host` and no web page as `Origin`.

use crate::cli::with_a_door_and;
use super::folders::long_text;
use lico_stage::http::{ask, Ask};
use lico_stage::protocol::{self, MAX_INPUT_TEXT, MAX_REQUEST};
use lico_stage::{build, echoes, host, lines, wait_until, Folder, Host, Start};
use serde_json::{json, Value};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn input(session: &str, generation: i64, id: &str, text: &str) -> Value {
    json!({"op": "input", "session": session, "generation": generation, "request_id": id, "text": text})
}

fn one_session(folder: &Folder) -> Host {
    host(folder, Start { sessions: 1, history: 3, ..Start::default() })
}

#[test]
fn an_input_that_does_not_fit_its_session_is_refused_and_never_reaches_the_program() {
    let folder = Folder::new();
    let host = one_session(&folder);
    let sid = host.sessions[0].as_str();
    let mut conn = host.conn();
    let good = conn.ok(input(sid, 1, "r-good", "alpha"));
    assert!(["accepted", "submitted", "observed"].contains(&good["state"].as_str().unwrap()), "{good}");
    assert_eq!(protocol::reply("input", &good), [""; 0], "{good}");
    let mut extra = input(sid, 1, "r-extra", "echo");
    extra["extra"] = 1.into();
    let refused = [
        (input(sid, 99, "r-stale", "bravo"), "stale_generation"),
        (input("s0000000000000000", 1, "r-foreign", "charlie"), "unknown_session"),
        (input(sid, 1, "bad id!", "delta"), "bad_request"),
        (input(sid, 1, "r-empty", ""), "bad_request"),
        (extra, "bad_request"),
    ];
    for (request, reason) in refused {
        assert_eq!(conn.refused(request.clone()), reason, "{request}");
    }
    let made = conn.ok(json!({"op": "session.create", "kind": "synthetic", "history": 3, "rate": 0}))["session"].as_str().unwrap().to_string();
    wait_until(|| conn.session(&made)["state"] == "exited");
    assert_eq!(conn.refused(input(&made, 1, "r-late", "zulu")), "session_exited");
    // the command keeps to the same; the input after it is the last, so what was to come before it is there, and nothing came twice
    assert!(host.cli(&["session", "send", sid, "omega"]).status.success());
    conn.ok(input(sid, 1, "r-last", "the last"));
    wait_until(|| echoes(&host.log, sid).iter().any(|text| text == "the last"));
    assert_eq!(echoes(&host.log, sid), ["alpha", "omega", "the last"]);
    assert!(echoes(&host.log, &made).is_empty());
}

#[test]
fn an_input_that_is_sent_again_after_a_lost_answer_is_given_to_the_program_once() {
    let folder = Folder::new();
    let host = host(&folder, Start { sessions: 1, history: 1, ..Start::default() });
    let sid = host.sessions[0].as_str();
    let ids: Vec<String> = (0..200).map(|n| format!("in-{n:03}")).collect();
    for (n, id) in ids.iter().enumerate() {
        let request = input(sid, 1, id, &format!("text-{id}"));
        let mut conn = host.conn();
        // every other time in no order that has a meaning: whether the first answer comes is a matter of chance for the host
        if n * 7 % 11 < 5 {
            conn.send(&request);
            drop(conn);
            host.conn().ok(request);
        } else {
            assert_eq!(conn.ok(request)["duplicate"], false);
        }
    }
    let mut expected: Vec<String> = ids.iter().map(|id| format!("text-{id}")).collect();
    let mut conn = host.conn();
    conn.ok(input(sid, 1, "last", "the last"));
    expected.push("the last".into());
    wait_until(|| echoes(&host.log, sid).iter().any(|text| text == "the last"));
    let mut seen = echoes(&host.log, sid);
    seen.sort();
    assert!(seen == expected, "an input was lost or given twice: {} of {}", seen.len(), expected.len());
    let state = conn.ok(json!({"op": "input.status", "session": sid, "request_id": ids[0]}));
    assert_eq!((&state["state"], protocol::reply("input.status", &state)), (&json!("observed"), Vec::new()));
    // it was once forgotten after 4096 others
    for n in 0..4200 {
        conn.send(&input(sid, 1, &format!("bulk-{n:05}"), "x"));
    }
    let mut replies = 0;
    while replies < 4200 {
        replies += usize::from(conn.read().get("ok").is_some());
    }
    assert_eq!(conn.ok(input(sid, 1, "bulk-00000", "x"))["duplicate"], true);
    assert_eq!(conn.refused(json!({"op": "input.status", "session": sid, "request_id": "never-sent"})), "unknown_request");
}

/// Starts a host that is to end by itself: its end, what it printed and what it said on the side.
fn that_ends(folder: &Folder, port: &str) -> (Option<i32>, String, String) {
    let mut command = Command::new(build().join("lico-host"));
    command.arg("--socket").arg(folder.join("host.sock")).arg("--log-dir").arg(folder.join("log")).args(["--sessions", "1", "--producing", "0", "--http-port", port]);
    command.arg("--http-token-file").arg(folder.join("http.token")).env("HOME", folder.join("home")).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut run = lico_stage::Proc::start(command);
    let end = run.ends_within(Duration::from_secs(10)).unwrap_or_else(|| panic!("a host with the port {port:?} goes on"));
    let read = |from: &mut dyn std::io::Read| std::io::read_to_string(from).unwrap();
    (end.code(), read(run.0.stdout.as_mut().unwrap()), read(run.0.stderr.as_mut().unwrap()))
}

#[test]
fn a_host_that_cannot_have_its_port_says_so_and_is_never_ready() {
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let (end, printed, said) = that_ends(&Folder::new(), &port);
    assert_eq!((end, printed.as_str()), (Some(2), ""), "{said}");
    assert!(said.contains("lico-host: ") && said.contains("loopback") && said.contains(&port), "{said}");
    for value in ["abc", "65536", "-1", ""] {
        let (end, printed, said) = that_ends(&Folder::new(), value);
        assert_eq!((end, printed.as_str()), (Some(2), ""), "{value:?}");
        assert!(said.starts_with("lico-host: --http-port is a port number or `auto`"), "{value:?}: {said}");
    }
    // each of these is no port: nothing listens, so no file for the secret is asked for
    for value in ["0", "00", "+0"] {
        let folder = Folder::new();
        let host = host(&folder, Start { sessions: 1, ..Start::default() }.args(["--http-port", value]));
        assert!(host.http_port.is_none() && lico_stage::http::listening(host.pid).is_empty() && !folder.join("http.token").exists(), "{value}");
    }
}

/// A host with one session whose HTTP door is open.
struct Door {
    host: Host,
    sid: String,
    token: String,
    /// The value of the header that opens it.
    bearer: String,
    folder: Folder,
}

impl Door {
    fn new() -> Door {
        let folder = Folder::new();
        let (host, token) = with_a_door_and(&folder, Start { sessions: 1, history: 3, ..Start::default() });
        Door { sid: host.sessions[0].clone(), bearer: format!("Bearer {token}"), token, host, folder }
    }

    /// One request with these headers: the status and the answer.
    #[track_caller]
    fn asked(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, Value) {
        let headers = headers.iter().map(|(name, value)| (*name, value.to_string())).collect();
        let answer = ask(self.host.http_port.unwrap(), Ask { method, path, headers, body: body.as_bytes().to_vec() });
        assert!(answer.status != 0, "{method} {path}: {answer:?}");
        (answer.status, answer.json())
    }

    /// The same with the secret, and `more` headers.
    #[track_caller]
    fn with_the_secret(&self, method: &str, path: &str, more: &[(&str, &str)], body: &str) -> (u16, Value) {
        self.asked(method, path, &[&[("Authorization", self.bearer.as_str())], more].concat(), body)
    }

    fn input(&self) -> String {
        format!("/v1/sessions/{}/input", self.sid)
    }
}

const STATUS: &str = "/v1/status";

fn body(generation: i64, id: &str, text: &str) -> String {
    json!({"generation": generation, "request_id": id, "text": text}).to_string()
}

#[test]
fn the_door_is_open_when_the_host_says_that_it_is_ready() {
    for _ in 0..6 {
        let door = Door::new();
        assert!(door.host.http_port.unwrap() > 1023 && !door.host.ready.contains(&door.token), "{}", door.host.ready);
        assert_eq!(door.asked("GET", STATUS, &[], "").0, 401);
        let (status, said) = door.with_the_secret("GET", STATUS, &[], "");
        assert!(status == 200 && said["sessions"][0]["session"] == door.sid.as_str(), "{status} {said}");
    }
}

#[test]
fn the_door_wants_the_secret_its_own_name_and_no_web_page_and_the_secret_is_only_in_its_file() {
    let door = Door::new();
    let file = door.folder.join("http.token");
    assert_eq!(std::fs::metadata(file).unwrap().permissions().mode() & 0o7777, 0o600);
    let started = std::fs::read(format!("/proc/{}/cmdline", door.host.pid)).unwrap();
    assert!(!String::from_utf8_lossy(&started).contains(&door.token));
    for wrong in [None, Some("Bearer nope".to_string()), Some(format!("Basic {}", door.token))] {
        let headers: Vec<_> = wrong.iter().map(|value| ("Authorization", value.as_str())).collect();
        assert_eq!(door.asked("GET", STATUS, &headers, "").0, 401, "{wrong:?}");
    }
    let evil_page = [("Origin", "http://evil.example")];
    // another name for this machine is how a web page would get around the rule for the origin
    assert!([400, 403, 421].contains(&door.with_the_secret("GET", STATUS, &[("Host", "evil.example")], "").0));
    assert_eq!(door.with_the_secret("GET", STATUS, &evil_page, "").0, 403);
    assert_eq!(door.with_the_secret("GET", "/v1/nothing", &[], "").0, 404);
    assert_eq!(door.with_the_secret("DELETE", STATUS, &[], "").0, 405);
    // refused for the length it names, before the body is read
    assert_eq!(door.with_the_secret("POST", &door.input(), &[("Content-Length", &(MAX_REQUEST + 1).to_string())], &"x".repeat(100)).0, 413);
    assert_eq!(door.with_the_secret("POST", &door.input(), &evil_page, &body(1, "h-bad", "evil")).0, 403);
    let (status, said) = door.with_the_secret("POST", &door.input(), &[], &body(99, "h-stale", "stale"));
    assert_eq!((status, &said["error"]), (409, &json!("stale_generation")));
    let (status, said) = door.with_the_secret("POST", &door.input(), &[], &body(1, "h-ok", "fine"));
    assert_eq!((status, &said["request_id"]), (200, &json!("h-ok")));
    assert_eq!(door.with_the_secret("POST", &door.input(), &[], &body(1, "h-last", "the last")).0, 200);
    wait_until(|| echoes(&door.host.log, &door.sid).iter().any(|text| text == "the last"));
    assert_eq!(echoes(&door.host.log, &door.sid), ["fine", "the last"], "nothing that was refused was given to it, and nothing came twice");
    let said = door.host.errors();
    assert!(!said.contains("Bearer") && !said.contains(&door.token), "{said}");
}

#[test]
fn the_door_gives_the_events_after_a_number_and_says_when_some_are_missing() {
    let door = Door::new();
    wait_until(|| lines(&door.host.log, &door.sid).len() >= 3);
    let events = |after: &str| door.with_the_secret("GET", &format!("/v1/sessions/{}/events?after={after}", door.sid), &[], "");
    let (status, said) = events("-1");
    assert!(status == 200 && said["gap"] == false && said["events"].as_array().unwrap().len() >= 3, "{status} {said}");
    let (status, said) = events("999999");
    assert!(status == 200 && said["gap"] == true && said.get("snapshot").is_some(), "{status} {said}");
}

#[test]
fn the_longest_text_is_as_long_at_the_door_as_at_the_socket() {
    let door = Door::new();
    let echo = || lines(&door.host.log, &door.sid).into_iter().filter(|line| line.starts_with(">> ")).collect::<Vec<_>>();
    let text = long_text(MAX_INPUT_TEXT);
    let (status, said) = door.with_the_secret("POST", &door.input(), &[], &body(1, "h-big", &text));
    assert_eq!((status, &said["request_id"]), (200, &json!("h-big")));
    let mut expected: Vec<String> = text.strip_suffix('\n').unwrap_or(&text).split('\n').map(|line| format!(">> {}", line.replace('\t', " "))).collect();
    let over = long_text(MAX_INPUT_TEXT) + &"x".repeat(MAX_INPUT_TEXT + 1 - text.len());
    let (status, said) = door.with_the_secret("POST", &door.input(), &[], &body(1, "h-over", &over));
    assert_eq!((status, &said["error"]), (400, &json!("bad_request")));
    assert_eq!(door.with_the_secret("POST", &door.input(), &[], &body(1, "h-last", "the last")).0, 200);
    expected.push(">> the last".into());
    wait_until(|| echo().last() == expected.last());
    assert!(echo() == expected, "{} lines of {}", echo().len(), expected.len());
}

/// The body of these requests never comes: who may not ask is told so from the head alone and holds no connection of the host.
#[test]
fn who_may_not_ask_is_told_at_once_without_a_wait_for_the_body() {
    let door = Door::new();
    let (most, more) = (MAX_REQUEST.to_string(), (MAX_REQUEST + 1).to_string());
    let (length, secret) = (("Content-Length", most.as_str()), ("Authorization", door.bearer.as_str()));
    let cases = [
        ("no secret", vec![length], 401),
        ("a wrong secret", vec![length, ("Authorization", "Bearer nope")], 401),
        ("a wrong host", vec![length, secret, ("Host", "evil.example")], 403),
        ("a web page", vec![length, secret, ("Origin", "http://evil.example")], 403),
        ("no secret and more than the limit", vec![("Content-Length", more.as_str())], 401),
    ];
    for (what, headers, expected) in cases {
        let began = Instant::now();
        assert_eq!(door.asked("POST", &door.input(), &headers, "").0, expected, "{what}");
        assert!(began.elapsed() < Duration::from_secs(3), "{what}: {:?}", began.elapsed());
    }
    let (status, said) = door.with_the_secret("POST", &door.input(), &[], &body(1, "h-after", "fine"));
    assert_eq!((status, &said["request_id"]), (200, &json!("h-after")), "the body of one that may ask is read");
}
