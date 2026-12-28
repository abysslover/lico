//! The window's stop of an old host (`stop`) against old hosts of our own on a socket: one that closes the connection of `host.stop` and goes on listening for a
//! moment before it is gone, one that answers its status and nothing else, one whose place another host has taken. (The window with a host of another build is in
//! `tests/stage/tests/all/host/host_replacement.rs`.)

use std::io::{BufRead, BufReader, Write};
use lico_os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::JoinHandle;

use super::*;

/// Pids that no process has: above the host's `pid_max` (at most 4194304) and still below `i32::MAX`, which the signal call takes. A low number can belong to a
/// stranger, and a test that signalled it by mistake would end someone else's process.
const NO_PROCESS: u64 = 2_000_000_000;
const ANOTHER_NO_PROCESS: u64 = 2_000_000_001;

/// A socket path of this process alone, with a short name: a unix socket path ends at 108 bytes and the temporary folder's length is not the test's choice
/// (M28-P09: `lico-update-unit-PID-replaced_unknown-N.sock` under a long temporary folder was "longer than SUN_LEN").
fn socket_path() -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!("lu{}-{}.sock", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst)))
}

/// An old host: `host.stop` is answered with `stop_answer` (read and dropped without an answer when there is none), the status is answered with `status`
/// (held without an answer when there is none), and when `alive` says no the listener is closed and the file removed, the way the kernel does it when the
/// process is gone.
fn old_host(path: &PathBuf, status: Option<Value>, stop_answer: Option<Value>, mut alive: impl FnMut() -> bool + Send + 'static) -> JoinHandle<()> {
    let listener = UnixListener::bind(path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let path = path.clone();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        while alive() {
            let Ok((stream, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
            let mut line = String::new();
            let _ = BufReader::new(&stream).read_line(&mut line);
            let (answer, hold) = if line.contains("\"status\"") { (&status, true) } else { (&stop_answer, false) };
            match answer {
                Some(answer) => {
                    let _ = (&stream).write_all(format!("{answer}\n").as_bytes());
                }
                None if hold => held.push(stream),
                None => {}
            }
        }
        drop((held, listener));
        let _ = std::fs::remove_file(path);
    })
}

fn said(stopped: &Stopped) -> String {
    match stopped {
        Stopped::Here => "Here".into(),
        Stopped::Elsewhere => "Elsewhere".into(),
        Stopped::Ended => "Ended".into(),
        Stopped::Failed(why) => format!("Failed({why})"),
    }
}

#[test]
fn a_host_that_closes_the_stop_and_listens_for_a_moment_longer_is_waited_for_and_counts_as_ended() {
    let path = socket_path();
    let end = Instant::now() + Duration::from_millis(600);
    let host = old_host(&path, None, None, move || Instant::now() < end);
    let began = Instant::now();
    let stopped = stop(path.to_str().unwrap(), &json!({"pid": NO_PROCESS, "build": "aa"}));
    assert!(matches!(stopped, Stopped::Ended), "{}", said(&stopped));
    assert!(began.elapsed() < Duration::from_secs(3), "the wait is for the moment the host needs, not for the whole of it: {:?}", began.elapsed());
    host.join().unwrap();
}

#[test]
fn a_host_that_does_not_answer_the_stop_but_still_answers_its_status_is_ended_by_its_pid() {
    let path = socket_path();
    let mut child = std::process::Command::new("sleep").arg("10").spawn().unwrap();
    let pid = u64::from(child.id());
    let status = json!({"v": 1, "ok": 1, "pid": pid, "build": "aa"});
    let host = old_host(&path, Some(status.clone()), None, move || child.try_wait().unwrap().is_none()); // gone when the process is gone
    let began = Instant::now();
    let stopped = stop(path.to_str().unwrap(), &status);
    assert!(matches!(stopped, Stopped::Here), "{}", said(&stopped));
    assert!(began.elapsed() < Duration::from_secs(6), "the wait for a host that goes on answering has an end: {:?}", began.elapsed());
    host.join().unwrap();
}

#[test]
fn a_host_that_answers_the_stop_with_an_error_is_alive_and_is_ended_by_its_pid_without_waiting() {
    let path = socket_path();
    let mut child = std::process::Command::new("sleep").arg("10").spawn().unwrap();
    let pid = u64::from(child.id());
    let status = json!({"v": 1, "ok": 1, "pid": pid, "build": "aa"});
    let host = old_host(&path, Some(status.clone()), Some(json!({"v": 1, "ok": 0, "error": "unknown_op"})), move || child.try_wait().unwrap().is_none());
    let began = Instant::now();
    let stopped = stop(path.to_str().unwrap(), &status);
    assert!(matches!(stopped, Stopped::Here), "{}", said(&stopped));
    assert!(began.elapsed() < Duration::from_secs(2), "a host that answered is not waited for: {:?}", began.elapsed());
    host.join().unwrap();
}

#[test]
fn a_host_of_another_pid_where_the_old_one_was_is_not_the_one_to_end_and_nobody_is_signalled() {
    let path = socket_path();
    let mut live = std::process::Command::new("sleep").arg("10").spawn().unwrap(); // the old pid is a live process: a reused number must not be signalled
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)); // the other host stays until the test has looked, longer than any wait of stop()
    let stays = over.clone();
    let host = old_host(&path, Some(json!({"v": 1, "ok": 1, "pid": ANOTHER_NO_PROCESS, "build": "bb"})), None, move || !stays.load(Ordering::SeqCst));
    let began = Instant::now();
    let stopped = stop(path.to_str().unwrap(), &json!({"pid": u64::from(live.id()), "build": "aa"}));
    let elapsed = began.elapsed();
    over.store(true, Ordering::SeqCst);
    let signalled = live.try_wait().unwrap().is_some();
    let _ = live.kill();
    let _ = live.wait();
    assert!(!signalled, "the process of the old pid was signalled although another host answers there");
    assert!(matches!(stopped, Stopped::Ended), "{}", said(&stopped));
    assert!(elapsed < Duration::from_secs(1), "it is seen at once: {elapsed:?}");
    host.join().unwrap();
}

#[test]
fn a_host_that_answers_the_stop_with_an_error_and_has_been_replaced_by_another_signals_nobody() {
    let path = socket_path();
    let mut live = std::process::Command::new("sleep").arg("10").spawn().unwrap(); // the old pid is a live process: a reused number must not be signalled
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stays = over.clone();
    // the host at the place does not know `host.stop` (so the pid is the next thing the window tries), and its status names a pid that is not the old one
    let host = old_host(&path, Some(json!({"v": 1, "ok": 1, "pid": ANOTHER_NO_PROCESS, "build": "bb"})), Some(json!({"v": 1, "ok": 0, "error": "unknown_op"})), move || !stays.load(Ordering::SeqCst));
    let stopped = stop(path.to_str().unwrap(), &json!({"pid": u64::from(live.id()), "build": "aa"}));
    // a signal ends `sleep` at once: a second is given for it to show, and that second is the whole cost of the test
    let mut signalled = false;
    for _ in 0..40 {
        if live.try_wait().unwrap().is_some() {
            signalled = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    over.store(true, Ordering::SeqCst);
    let _ = live.kill(); // before the assertion: a failing test must not leave the process behind
    let _ = live.wait();
    assert!(!signalled, "the process of the old pid was signalled although another host answers there ({})", said(&stopped));
    host.join().unwrap();
}

/// What `renew` says of a host whose answers are these (M31-P12).
fn renewed_by(status: Option<Value>, answer: Option<Value>) -> &'static str {
    let path = socket_path();
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stays = over.clone();
    let host = old_host(&path, status, answer, move || !stays.load(Ordering::SeqCst));
    let said = match renew(path.to_str().unwrap(), "aa", "/nowhere/lico", "bb") {
        Renewed::Here => "here",
        Renewed::Elsewhere => "elsewhere",
        Renewed::Ended => "ended",
        Renewed::Not => "not",
    };
    over.store(true, Ordering::SeqCst);
    host.join().unwrap();
    said
}

#[test]
fn a_host_that_becomes_this_build_in_place_is_told_from_one_that_another_window_changed_and_from_one_that_cannot() {
    let new = || Some(json!({"v": 1, "ok": 1, "pid": NO_PROCESS, "build": "bb"}));
    assert_eq!(renewed_by(new(), Some(json!({"v": 1, "ok": 1, "renewing": true}))), "here");
    assert_eq!(renewed_by(new(), Some(json!({"v": 1, "ok": 0, "error": "build_changed"}))), "elsewhere", "another window was first");
    assert_eq!(renewed_by(new(), Some(json!({"v": 1, "ok": 0, "error": "option_unavailable"}))), "not", "the old way is taken");
    assert_eq!(renewed_by(new(), None), "not", "no answer is no yes");
}

#[test]
fn the_word_after_a_change_in_place_counts_the_sessions_that_went_on_and_those_that_were_started_again() {
    let line = |kept, resumed, failures: &[&str]| renewed_line(Some("0123456789"), kept, &(resumed, failures.iter().map(|f| f.to_string()).collect(), 0));
    let builds = lico_host::ident::builds(Some("0123456789"));
    assert_eq!(line(3, 3, &[]), format!("Updated the host ({builds}); 3 sessions go on."));
    assert_eq!(line(1, 2, &[]), format!("Updated the host ({builds}); 1 session goes on; 1 session started again."));
    assert_eq!(line(0, 0, &["not_found", "not_found"]), format!("Updated the host ({builds}); 0 sessions go on; 2 could not be resumed (not_found)."));
}
