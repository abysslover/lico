//! The tests of the deadline of a read of a record (`until.rs`, `M25-P28c-5`): a record read after the deadline of its thread is refused as unreadable, one read before it is whole, the deadline
//! is the thread's own and comes back to what it was when its guard ends.

use std::io::{Cursor, Read};
use std::time::{Duration, Instant};

use serde_json::json;

use super::*;
use crate::testing::ID;

fn record() -> Cursor<Vec<u8>> {
    let line = json!({"type": "user", "version": "2.1.332", "timestamp": "2026-11-01T10:00:00Z", "cwd": "/work/proj", "message": {"role": "user", "content": "a question"}});
    Cursor::new(format!("{line}\n").into_bytes())
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(3600)
}

#[test]
fn a_record_is_read_whole_with_no_deadline_and_before_it_and_refused_as_unreadable_after_it() {
    assert_eq!(claude::parse(record(), ID, 1 << 20).unwrap().said.len(), 1, "no deadline on this thread: as it always read");
    {
        let _guard = until(later());
        assert_eq!(claude::parse(record(), ID, 1 << 20).unwrap().said.len(), 1, "a deadline that has not come: the same");
    }
    let _guard = until(Instant::now());
    assert_eq!(claude::parse(record(), ID, 1 << 20).unwrap_err(), Refusal::Unreadable, "the deadline has come: the read stops, and the reader takes it for an unreadable record");
    assert_eq!(codex::parse(record(), ID, 1 << 20).unwrap_err(), Refusal::Unreadable, "Codex's reader stops the same way");
}

#[test]
fn the_deadline_is_the_threads_own_and_the_one_that_stood_before_comes_back_when_a_guard_ends() {
    let outer = until(later());
    {
        let _inner = until(Instant::now());
        assert_eq!(claude::parse(record(), ID, 1 << 20).unwrap_err(), Refusal::Unreadable, "inside: the nearer deadline");
        let elsewhere = std::thread::spawn(|| claude::parse(record(), ID, 1 << 20).map(|found| found.said.len())).join().unwrap();
        assert_eq!(elsewhere, Ok(1), "another thread has no deadline of its own, and is not stopped by this one's");
    }
    assert_eq!(claude::parse(record(), ID, 1 << 20).unwrap().said.len(), 1, "after the inner guard: the outer deadline, not yet come");
    drop(outer);
    let mut bytes = Vec::new();
    until::Late(record()).read_to_end(&mut bytes).unwrap();
    assert!(!bytes.is_empty(), "after the last guard: no deadline");
}

#[test]
fn a_stream_that_is_being_read_stops_with_timed_out_at_the_next_read_after_the_deadline() {
    let _guard = until(Instant::now() + Duration::from_millis(60));
    let mut late = until::Late(record());
    let mut one = [0u8; 4];
    assert_eq!(late.read(&mut one).unwrap(), 4, "before the deadline a read gives bytes");
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(late.read(&mut one).unwrap_err().kind(), std::io::ErrorKind::TimedOut, "after it the next read fails, and the stream is not read further");
}
