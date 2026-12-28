//! Hostile requests at the two doors of the host: the local socket (`ipc::connection`) and the loopback HTTP listener (`http_api::serve`), served here in the test's own process. Every
//! request is refused with its code, changes nothing, and what it carried is in no answer. (Until M33-P26 these cases were a script of `src/lico_measure`, which no daily run started.)
//! What needs the real program (the number of local connections and of sessions, the mode of the socket) is in `tests/stage/tests/all/host/protocol.rs`.

use crate::core::{MAX_REQUEST, OPS};
use crate::test_shared::{config, shared_with, Scratch, World, ONE, TWO};
use crate::{http_api, ipc};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const CANARY: &str = "LICO_SYNTH_CANARY_00000000000000000000000000000000";
const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const LIMIT: Duration = Duration::from_secs(20);

fn two_sessions(name: &str, queue_bytes: usize) -> World {
    let dir = Scratch::new(name);
    let mut cfg = config(&dir.0);
    cfg.queue_bytes = queue_bytes;
    World::attach(Arc::new(shared_with(cfg)), dir, &[ONE, TWO])
}

/// Nothing was handed to a session, and nobody listens to one.
fn untouched(w: &World) {
    for id in [ONE, TWO] {
        assert_eq!(w.delivered(id), None, "{id} was given an input");
    }
    let status = crate::core::status(&w.shared).unwrap();
    let sessions = status["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2, "no session came or went");
    assert!(sessions.iter().all(|s| s["subscribers"] == json!(0)), "{sessions:?}");
}

struct Line(BufReader<UnixStream>);

impl Line {
    fn new(w: &World) -> Line {
        let (ours, theirs) = UnixStream::pair().unwrap();
        ours.set_read_timeout(Some(LIMIT)).unwrap();
        ours.set_write_timeout(Some(LIMIT)).unwrap();
        let shared = w.shared.clone();
        thread::spawn(move || ipc::connection(theirs, shared));
        Line(BufReader::new(ours))
    }

    fn send(&mut self, bytes: &[u8]) {
        self.0.get_mut().write_all(bytes).unwrap();
    }

    fn text(&mut self) -> String {
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        line
    }

    fn call(&mut self, request: Value) -> String {
        self.send(format!("{request}\n").as_bytes());
        self.text()
    }

    /// The host closed the connection (a reset is a close with bytes it had not read).
    fn ended(&mut self) -> bool {
        let mut rest = Vec::new();
        match self.0.read_to_end(&mut rest) {
            Ok(_) => true,
            Err(e) => e.kind() == std::io::ErrorKind::ConnectionReset,
        }
    }
}

#[test]
fn a_hostile_request_on_the_local_socket_is_refused_with_its_code_and_changes_nothing() {
    let w = two_sessions("hostile_ipc", 1 << 20);
    let mut line = Line::new(&w);
    let input = |session: &str, generation: i64, id: &str, text: &str| json!({"op": "input", "session": session, "generation": generation, "request_id": id, "text": text});
    let foreign = format!("s{}", "0".repeat(16));
    let mut cases = vec![
        ("an input to a foreign session", input(&foreign, 1, "h1", "x"), "unknown_session"),
        ("an input to an older life of a session", input(ONE, 99, "h2", "x"), "stale_generation"),
        ("a request id with a record in it", input(ONE, 1, "h3\nI forged hex", "x"), "bad_request"),
        ("a request id with a space", input(ONE, 1, "h4 forged", "x"), "bad_request"),
        ("a request id with the canary", input(ONE, 1, &format!("{CANARY}!"), "x"), "bad_request"),
        ("control characters in a text", input(ONE, 1, "h5", "a\u{1}b"), "bad_request"),
        ("a view nobody made", json!({"op": "view.detach", "view": format!("w{}", "0".repeat(16))}), "unknown_view"),
        ("an approval nobody asked for", json!({"op": "approval.answer", "session": ONE, "generation": 1, "approval_id": 7, "answer": "allow"}), "unknown_approval"),
        ("a request nobody sent", json!({"op": "input.status", "session": ONE, "request_id": "never-sent"}), "unknown_request"),
        ("the canary as a session", json!({"op": "snapshot", "session": CANARY}), "unknown_session"),
        ("the canary as a session to follow", json!({"op": "subscribe", "session": CANARY, "after": 0}), "unknown_session"),
        ("an older life of a session to follow", json!({"op": "subscribe", "session": ONE, "generation": 99, "after": 0}), "stale_generation"),
        ("an operation nobody has", json!({"op": "shutdown"}), "unknown_op"),
    ];
    assert!(!OPS.contains(&"shutdown"), "the case above names an operation that does not exist");
    for i in 0..50 {
        cases.push(("a guessed id", json!({"op": "subscribe", "session": format!("s{i:016x}"), "after": 0}), "unknown_session"));
    }
    for (what, request, code) in cases {
        let answer = line.call(request);
        let reply: Value = serde_json::from_str(&answer).unwrap();
        assert_eq!((reply["ok"].as_i64(), reply["error"].as_str()), (Some(0), Some(code)), "{what}: {answer}");
        assert!(!answer.contains(CANARY), "{what}: {answer}");
        untouched(&w);
    }
    line.send(b"not json\n");
    assert_eq!(serde_json::from_str::<Value>(&line.text()).unwrap()["error"], "bad_request");
    assert_eq!(serde_json::from_str::<Value>(&line.call(json!({"op": "status"}))).unwrap()["ok"], 1, "the connection still serves");
    untouched(&w);
}

#[test]
fn a_request_that_never_ends_its_line_is_cut_off_at_the_limit() {
    let w = two_sessions("hostile_long", 1 << 20);
    let mut line = Line::new(&w);
    line.send(&vec![b'x'; MAX_REQUEST]); // the limit itself is still waited for
    line.0.get_ref().set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    assert!(line.0.fill_buf().is_err(), "nothing is said before the limit is passed");
    line.0.get_ref().set_read_timeout(Some(LIMIT)).unwrap();
    line.send(b"y");
    assert!(line.text().contains("too_large"));
    assert!(line.ended());
    untouched(&w);
}

#[test]
fn a_peer_that_asks_and_never_reads_is_cut_off_and_the_host_does_not_keep_its_answers() {
    let w = two_sessions("hostile_deaf", 16 << 10);
    let mut line = Line::new(&w);
    let ask = format!("{}\n", json!({"op": "status"}));
    let began = Instant::now();
    let end = (0..100_000).find_map(|_| line.0.get_mut().write_all(ask.as_bytes()).err()).expect("every request was taken from a peer that reads nothing");
    assert!(matches!(end.kind(), std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset), "the host closed the connection: {end}");
    assert!(line.ended() && began.elapsed() < Duration::from_secs(15), "by the size of what waits, not by the 30 seconds of a stalled write");
    assert_eq!(serde_json::from_str::<Value>(&Line::new(&w).call(json!({"op": "status"}))).unwrap()["ok"], 1, "another one is served");
}

/// The HTTP listener over two sessions, and its port. (The thread that serves waits for connections until the test program ends.)
fn door(name: &str) -> (World, u16) {
    let w = two_sessions(name, 1 << 20);
    let listener = http_api::bind(0).unwrap();
    let port = listener.local_addr().unwrap().port();
    let shared = w.shared.clone();
    thread::spawn(move || http_api::serve(listener, shared, TOKEN.to_string()));
    (w, port)
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    stream
}

/// One request with every header as given: the status and the whole answer.
fn http(port: u16, line: &str, headers: &[(&str, &str)], body: &[u8]) -> (u16, String) {
    let mut stream = connect(port);
    let mut head = format!("{line} HTTP/1.1\r\n");
    for (key, value) in headers {
        head += &format!("{key}: {value}\r\n");
    }
    if !body.is_empty() {
        head += &format!("Content-Length: {}\r\n", body.len());
    }
    let _ = stream.write_all(&[head.as_bytes(), b"\r\n", body].concat()); // a refused request can be closed before its body was taken
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let answer = String::from_utf8_lossy(&answer).into_owned();
    (answer.split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0), answer)
}

#[test]
fn a_hostile_http_request_is_refused_with_its_status_and_neither_the_key_nor_what_it_carried_is_said_back() {
    let (w, port) = door("hostile_http");
    let host = format!("127.0.0.1:{port}");
    let bearer = format!("Bearer {TOKEN}");
    let (home, key) = (("Host", host.as_str()), ("Authorization", bearer.as_str()));
    let (wrong, basic, canary_origin) = (format!("Bearer {CANARY}"), format!("Basic {TOKEN}"), format!("http://{CANARY}"));
    let to = |rest: &str| format!("/v1/sessions/{ONE}/{rest}");
    let (input, events) = (format!("POST {}", to("input")), format!("GET {}", to(&format!("events?after={CANARY}"))));
    let foreign = format!("GET /v1/sessions/{CANARY}");
    let say = |generation: i64| json!({"generation": generation, "request_id": "hh1", "text": "x"}).to_string().into_bytes();
    let over = vec![b'x'; MAX_REQUEST + 1];
    type Case<'a> = (&'a str, u16, &'a str, Vec<(&'a str, &'a str)>, Vec<u8>);
    let cases: Vec<Case> = vec![
        ("no credential", 401, "GET /v1/status", vec![home], vec![]),
        ("a wrong credential", 401, "GET /v1/status", vec![home, ("Authorization", &wrong)], vec![]),
        ("the credential by another scheme", 401, "GET /v1/status", vec![home, ("Authorization", &basic)], vec![]),
        ("no host", 403, "GET /v1/status", vec![key], vec![]),
        ("another host", 403, "GET /v1/status", vec![("Host", "evil.example"), key], vec![]),
        ("the canary as the host", 403, "GET /v1/status", vec![("Host", CANARY), key], vec![]),
        ("another origin", 403, "GET /v1/status", vec![home, key, ("Origin", "http://evil.example")], vec![]),
        ("the canary as the origin", 403, "GET /v1/status", vec![home, key, ("Origin", &canary_origin)], vec![]),
        ("a page of another site that says something", 403, &input, vec![home, key, ("Origin", "http://evil.example")], say(1)),
        ("no such route", 404, "GET /v1/nothing", vec![home, key], vec![]),
        ("the canary in the path", 404, &foreign, vec![home, key], vec![]),
        ("the canary in the query", 400, &events, vec![home, key], vec![]),
        ("a wrong method", 405, "DELETE /v1/status", vec![home, key], vec![]),
        ("a body over the limit", 413, &input, vec![home, key], over),
        ("an older life of the session", 409, &input, vec![home, key], say(99)),
    ];
    for (what, status, line, headers, body) in cases {
        let (got, answer) = http(port, line, &headers, &body);
        assert_eq!(got, status, "{what}: {answer}");
        assert!(!answer.contains(CANARY) && !answer.contains(TOKEN), "{what}: {answer}");
        untouched(&w);
    }
    assert_eq!(http(port, "GET /v1/status", &[home, key], b"").0, 200, "the right request is served");
}

#[test]
fn a_burst_of_requests_and_a_guess_after_a_guess_are_slowed_and_the_next_moment_is_served() {
    let (_w, port) = door("hostile_burst");
    let host = format!("127.0.0.1:{port}");
    let bearer = format!("Bearer {TOKEN}");
    let burst = |key: &str| -> Vec<u16> {
        thread::scope(|all| {
            let hands: Vec<_> = (0..8).map(|_| all.spawn(|| (0..40).map(|_| http(port, "GET /v1/status", &[("Host", &host), ("Authorization", key)], b"").0).collect::<Vec<_>>())).collect();
            hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
        })
    };
    let guesses = burst("Bearer guess");
    assert!(guesses.contains(&429) && guesses.iter().all(|s| matches!(s, 401 | 429)), "{guesses:?}");
    let asked = burst(&bearer); // the guesses took nothing from the one who has the key
    assert!(asked.contains(&200) && asked.contains(&429), "{asked:?}");
    let end = Instant::now() + LIMIT;
    while http(port, "GET /v1/status", &[("Host", &host), ("Authorization", &bearer)], b"").0 != 200 {
        assert!(Instant::now() < end, "still refused after the burst");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_request_that_trickles_in_is_ended_at_one_deadline_and_idle_connections_over_the_limit_are_refused_at_once() {
    let (_w, port) = door("hostile_slow");
    let mut slow = connect(port);
    slow.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    let began = Instant::now();
    let mut said = [0u8; 12];
    slow.write_all(b"GET /v1/status HTTP/1.1\r\nX-Slow: ").unwrap();
    while slow.read(&mut said).is_err() {
        assert!(began.elapsed() < LIMIT, "a request of one byte at a time is held open");
        let _ = slow.write_all(b"a"); // every read of the host brings something: only a deadline of the whole request ends it
    }
    assert_eq!(&said, b"HTTP/1.1 400");
    let idle: Vec<_> = (0..40).map(|_| connect(port)).collect();
    let refused = idle.into_iter().rev().take(8).filter(|s| {
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut said = [0u8; 12];
        (&*s).read_exact(&mut said).is_ok() && &said == b"HTTP/1.1 503"
    });
    assert_eq!(refused.count(), 8, "the last 8 of 40 connections that say nothing, with room for 32");
}
