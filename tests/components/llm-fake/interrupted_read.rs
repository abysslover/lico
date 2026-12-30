//! A read of the fake that a signal interrupts says nothing of the client (0.1.1, M30-P07). The fake reads with a time limit, and the system does not go on with such
//! a read by itself: a process that was stopped and went on gets "interrupted". Before the repair the fake took that for the end of the connection: a question that
//! was still coming was dropped, and a connection it was to hold in silence was closed.
//!
//! This file is a test program of its own: it is stopped and continued while the fake reads, and no other test shares the process.

use lico_llm_fake::{Behaviour, Fake, Reply, Script};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Longer than three rounds of `pulses`: a read that waits this long is interrupted.
const WAIT: Duration = Duration::from_millis(250);

/// Stops this process and lets it go on, `rounds` times (70 ms a round): every read that waits in that time is interrupted. Whatever ends the helper, the process goes on.
fn pulses(rounds: u32) -> Child {
    let script = "trap 'kill -CONT $1' EXIT; i=0; while [ $i -lt $2 ]; do sleep 0.05; kill -STOP $1; sleep 0.02; kill -CONT $1; i=$((i+1)); done";
    Command::new("sh").arg("-c").arg(script).arg("sh").arg(std::process::id().to_string()).arg(rounds.to_string()).stdin(Stdio::null()).spawn().expect("sh is there")
}

/// What the client reads until the fake closes or `until` has come (`None` then: the connection is still open); its own reads go on after an interruption.
fn read_to_the_end(stream: &mut TcpStream, until: Instant) -> Option<Vec<u8>> {
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        stream.set_read_timeout(Some(left)).unwrap();
        match stream.read(&mut buf) {
            Ok(0) => return Some(got),
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => panic!("the client could not read: {e}"),
        }
    }
}

#[test]
fn a_fake_that_is_stopped_and_goes_on_reads_a_slow_question_whole_and_keeps_holding_a_connection_it_holds() {
    let script = Script::new().on("POST", "/v1/chat/completions", Behaviour::Answer(Reply::json(200, "{\"heard\":1}"))).on("GET", "/held", Behaviour::Hang);
    let fake = Fake::start(script).unwrap();
    let mut helper = pulses(26);
    thread::sleep(Duration::from_millis(100)); // the pulses have begun
    // a question that comes in parts with a wait before each: the fake waits in the reads of its head and of its body
    let mut client = TcpStream::connect(fake.addr()).unwrap();
    for (i, part) in [&b"POST /v1/chat/completions HTTP/1.1\r\nHost: fa"[..], b"ke\r\nContent-Length: 8\r\n\r\nab", b"cdef", b"gh"].iter().enumerate() {
        if i > 0 {
            thread::sleep(WAIT);
        }
        client.write_all(part).unwrap();
    }
    let answer = read_to_the_end(&mut client, Instant::now() + Duration::from_secs(8)).expect("the fake answers and closes");
    let answer = String::from_utf8_lossy(&answer);
    assert!(answer.starts_with("HTTP/1.1 200") && answer.ends_with("{\"heard\":1}"), "the answer to the whole question: {answer:?}");
    let seen = fake.requests();
    assert_eq!((seen.len(), seen[0].body.as_slice()), (1, &b"abcdefgh"[..]), "the question was read whole, across the interruptions");
    // a connection the fake is to hold in silence is still open after three waits
    let mut held = TcpStream::connect(fake.addr()).unwrap();
    held.write_all(b"GET /held HTTP/1.1\r\nHost: fake\r\n\r\n").unwrap();
    assert_eq!(read_to_the_end(&mut held, Instant::now() + 3 * WAIT), None, "the fake let go of a connection it was to hold");
    assert!(helper.wait().expect("the helper ended").success(), "the helper stopped this process and let it go on to its end");
    fake.stop();
}
