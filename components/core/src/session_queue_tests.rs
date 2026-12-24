//! The queue of a connection (`Sub`): a reader waits for a line, a line that does not fit drops the reader of that session with one word, and a
//! connection that never reads is cut off.

use super::*;
use std::sync::mpsc;

fn line(bytes: usize) -> Arc<Vec<u8>> {
    Arc::new(vec![b'x'; bytes])
}

/// A reader of the queue on a thread of its own: the length of the line it was given, or `None` for the end, once it comes back.
fn reader(sub: &Arc<Sub>) -> mpsc::Receiver<Option<usize>> {
    let (tx, rx) = mpsc::channel();
    let sub = sub.clone();
    std::thread::spawn(move || {
        let _ = tx.send(sub.pop_wait().map(|l| l.len()));
    });
    rx
}

const SOON: Duration = Duration::from_secs(2);

#[test]
fn a_reader_waits_for_a_line_and_is_given_the_one_that_waits() {
    let sub = Sub::new(1000);
    let waiting = reader(&sub);
    assert!(waiting.recv_timeout(Duration::from_millis(150)).is_err(), "with nothing to read and no end, the reader waits");
    sub.push(line(10));
    assert_eq!(waiting.recv_timeout(SOON), Ok(Some(10)), "the line wakes it");
    sub.push(line(20));
    assert_eq!(reader(&sub).recv_timeout(SOON), Ok(Some(20)), "a line that waits is given at once");
}

#[test]
fn a_connection_that_never_reads_its_replies_is_cut_off_and_its_reader_is_told_the_end() {
    let sub = Sub::new(100);
    for _ in 0..3 {
        sub.push(line(150)); // replies are queued whatever the cap says, up to four times the cap
    }
    assert_eq!(Sub::drain(&sub).len(), 3);
    for _ in 0..3 {
        sub.push(line(150));
    }
    sub.push(line(150)); // 450 bytes wait, over four times the cap
    assert_eq!(reader(&sub).recv_timeout(SOON), Ok(None), "what waited is gone, the line that came last too, and the reader is told the end");
}

#[test]
fn a_line_that_does_not_fit_drops_the_reader_of_that_session_once_with_one_word() {
    let sub = Sub::new(200);
    let word = encode(obj(json!({"ev": "overflow", "session": "a"}))).len();
    assert!(!sub.offer("a", line(150)));
    assert!(sub.offer("a", line(100)), "a line over the cap: the reader of this session must be dropped");
    assert!(sub.offer("a", line(1)), "and stays dropped, though this line would fit");
    assert!(!sub.offer("b", line(50 - word)), "another session fills the queue to its cap: the word that was queued counts");
    assert!(sub.offer("c", line(1)), "one byte more is over the cap");
    let waiting: Vec<Value> = sub.drain().iter().map(|l| serde_json::from_str(l).unwrap_or(Value::Null)).collect();
    let words = |session: &str| waiting.iter().filter(|m| m["ev"] == "overflow" && m["session"] == session).count();
    assert_eq!((waiting.len(), words("a"), words("b"), words("c")), (4, 1, 0, 1), "two lines and one word for each session that fell behind");
    assert!(sub.offer("a", line(1)), "an empty queue does not bring the reader back");
    sub.clear_overflow("a");
    assert!(!sub.offer("a", line(1)), "a reader that began again does");
}

#[test]
fn what_a_reader_took_makes_room_again() {
    let sub = Sub::new(200);
    assert!(!sub.offer("a", line(150)));
    assert_eq!(reader(&sub).recv_timeout(SOON), Ok(Some(150)));
    assert!(!sub.offer("a", line(150)), "the queue is empty again");
}

#[test]
fn a_replay_waits_five_seconds_for_room_and_only_as_long_as_there_is_none() {
    assert_eq!(Sub::new(1000).room_wait, Duration::from_secs(5), "the queue of a connection");
    const LONG: Duration = Duration::from_secs(10);
    const SEEN: Duration = Duration::from_secs(5); // well under LONG: a wait that ended for its reason and not for its time
    let sub = Sub::waiting(1000, LONG);
    sub.push(line(499));
    let from = Instant::now();
    assert!(sub.wait_room() && from.elapsed() < SEEN, "under half of what it may hold there is room at once");
    let sub = Sub::waiting(1000, Duration::from_millis(80));
    sub.push(line(500));
    let from = Instant::now();
    assert!(!sub.wait_room() && from.elapsed() >= Duration::from_millis(80), "at half there is none, until the time is over: {:?}", from.elapsed());
    let sub = Sub::waiting(1000, LONG);
    sub.push(line(500));
    let taking = sub.clone();
    let taker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        taking.pop_wait()
    });
    let from = Instant::now();
    assert!(sub.wait_room() && from.elapsed() < SEEN, "a reader that takes a line makes room, and the wait ends then");
    assert!(taker.join().unwrap().is_some());
}
