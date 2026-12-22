//! A read with a time limit that a signal interrupts says nothing of the other end (M30-P02). The system does not go on with such a read by itself, and before the
//! repair an interrupted read was taken for a connection the server closed: 6 of 120 runs of this component's tests on 2026-12-23 read a quiet server so.
//!
//! This file is a test program of its own: it is stopped and continued while it reads, and no other test shares the process.

use lico_ssh::llm::http::{first_contact, get, Contact};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Stops this process and lets it go on, again and again for about a second: every read that waits in that time is interrupted. Whatever ends the
/// helper, the process goes on.
fn pulses() -> std::process::Child {
    let script = "trap 'kill -CONT $1' EXIT; i=0; while [ $i -lt 14 ]; do sleep 0.05; kill -STOP $1; sleep 0.02; kill -CONT $1; i=$((i+1)); done";
    Command::new("sh").arg("-c").arg(script).arg("sh").arg(std::process::id().to_string()).stdin(Stdio::null()).spawn().expect("sh is there")
}

#[test]
fn a_process_that_is_stopped_and_goes_on_reads_a_quiet_server_as_quiet_and_gets_its_whole_answer() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut asked = Vec::new();
        let mut buf = [0u8; 4096];
        while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => asked.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => panic!("the server could not read the question: {e}"),
            }
        }
        // the answer comes in two parts with a wait before each, so that the reads of it are interrupted too
        std::thread::sleep(Duration::from_millis(250));
        stream.write_all(b"HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{\"first\":1,").unwrap();
        std::thread::sleep(Duration::from_millis(250));
        stream.write_all(b"\"second\":2}").unwrap();
    });
    let mut helper = pulses();
    std::thread::sleep(Duration::from_millis(100)); // the pulses have begun
    let deadline = Instant::now() + Duration::from_secs(5);
    let stream = match first_contact(addr, deadline) {
        Contact::Quiet(stream) => stream,
        other => panic!("a quiet server, and it was read as {other:?}"),
    };
    let answer = get(stream, addr, "/v1/models", deadline).expect("the answer");
    assert_eq!((answer.status, answer.body.as_slice()), (200, &b"{\"first\":1,\"second\":2}"[..]), "the whole answer, across the interruptions");
    server.join().unwrap();
    assert!(helper.wait().expect("the helper ended").success(), "the helper stopped this process and let it go on to its end");
}
