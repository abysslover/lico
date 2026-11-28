//! The tests of the reader of a store with its write-ahead log, and of what follows a store over time (`M25-P32`). `walled.db` and `walled.db-wal` are made by the real SQLite library
//! (`tests/fixtures/agy_store/make.py`): the conversation of `paged.db` as a program that is writing it leaves it, the last 14 steps only in the log, each a transaction of its own. The
//! reader, which has no SQLite library, is held to what the real one wrote: the same sayings as `paged.db`, and the same up to every finished transaction. The damaged logs are that log with
//! a byte changed or the end cut off.

use std::cell::Cell;
use std::path::PathBuf;

use super::sqlite::Db;
use super::tests::{expected, put, BIG, PAGED, PAGED_SAID};
use super::*;
use crate::handoff::Scratch;

const RUNNING: &[u8] = include_bytes!("../../../../../tests/fixtures/agy_store/running.db");
const WALLED: &[u8] = include_bytes!("../../../../../tests/fixtures/agy_store/walled.db");
const LOG: &[u8] = include_bytes!("../../../../../tests/fixtures/agy_store/walled.db-wal");
const LATE: usize = 14;
const HEADER: usize = 32;
const FRAME: usize = 24 + 512;

/// How many steps the conversation has: their numbers are `0..steps()`.
fn steps() -> i64 {
    serde_json::from_str::<serde_json::Value>(PAGED_SAID).unwrap()["steps"].as_i64().unwrap()
}

/// How many steps the file alone holds: the rest are in the log.
fn base() -> i64 {
    steps() - LATE as i64
}

/// Where each transaction of the log ends: the length of the log up to and with its last frame.
fn ends() -> Vec<usize> {
    let frames = (LOG.len() - HEADER) / FRAME;
    (0..frames).filter(|i| LOG[HEADER + i * FRAME + 4..HEADER + i * FRAME + 8] != [0, 0, 0, 0]).map(|i| HEADER + (i + 1) * FRAME).collect()
}

fn put_walled(scratch: &Scratch, name: &str, log: &[u8]) -> PathBuf {
    let path = put(scratch, name, WALLED);
    put(scratch, &format!("{name}-wal"), log);
    path
}

/// What was said in the steps below `n`.
fn said_below(n: i64) -> Vec<Said> {
    expected().into_iter().filter(|s| s.idx < n).collect()
}

#[test]
fn a_store_is_read_with_its_log_as_the_program_that_writes_it_sees_it_and_the_file_alone_is_the_older_conversation() {
    let scratch = Scratch::new("agy-wal-all");
    let path = put_walled(&scratch, "a.db", LOG);
    assert_eq!(ends().len(), LATE, "the fixture has one transaction for each of its last steps");
    assert_eq!(read_page(&path, None, BIG).unwrap().said, expected()); // all of it: the last steps come from the log
    let alone = put(&scratch, "b.db", WALLED);
    let older = read_page(&alone, None, BIG).unwrap().said;
    assert_eq!(older, said_below(base()));
    assert!(older.len() < expected().len(), "the log must hold sayings, or this test shows nothing");
}

#[test]
fn the_log_is_read_to_its_last_finished_transaction_and_not_into_one_that_is_not_finished() {
    let scratch = Scratch::new("agy-wal-commits");
    let ends = ends();
    for (n, end) in std::iter::once(HEADER).chain(ends.iter().copied()).enumerate() {
        let want = said_below(base() + n as i64);
        let path = put_walled(&scratch, "a.db", &LOG[..end]);
        assert_eq!(read_page(&path, None, BIG).unwrap().said, want, "{n} transactions are finished");
        if let Some(next) = ends.get(n) {
            for cut in [end + 100, next - 1] {
                // a frame that is half written, and a transaction of which the last byte is not there yet
                let path = put_walled(&scratch, "b.db", &LOG[..cut]);
                assert_eq!(read_page(&path, None, BIG).unwrap().said, want, "{n} transactions are finished, the log ends at {cut}");
            }
        }
    }
}

#[test]
fn a_frame_that_does_not_belong_ends_the_log_before_it_and_a_log_that_is_not_this_files_is_refused_by_name() {
    let scratch = Scratch::new("agy-wal-damaged");
    let ends = ends();
    let read = |log: &[u8]| read_page(&put_walled(&scratch, "a.db", log), None, BIG).map(|p| p.said);
    let eighth = ends[6]; // where the eighth transaction starts: the seven before it count
    let want = said_below(base() + 7);
    let mut log = LOG.to_vec();
    log[eighth + 24 + 10] ^= 0x55; // a byte of a page: the checksum of the frame no longer follows
    assert_eq!(read(&log), Ok(want.clone()));
    let mut log = LOG.to_vec();
    log[eighth + 8] ^= 1; // a frame of an earlier use of the file: its salt is not the header's
    assert_eq!(read(&log), Ok(want));
    let mut log = LOG.to_vec();
    log[HEADER + 8] ^= 1; // the very first frame is foreign: nothing of the log counts and the file is read alone
    assert_eq!(read(&log), Ok(said_below(base())));
    for (at, bit, why) in [(0, 0x10, "wal_magic"), (7, 1, "wal_version"), (10, 1, "wal_page_size"), (17, 1, "wal_checksum")] {
        let mut log = LOG.to_vec();
        log[at] ^= bit;
        assert_eq!(read(&log), Err(Refused(why)), "byte {at} of the header");
    }
    let path = put_walled(&scratch, "big.db", LOG);
    std::fs::OpenOptions::new().write(true).open(scratch.0.join("big.db-wal")).unwrap().set_len(wal::MAX_WAL + 1).unwrap(); // a hole: no disk is used
    assert_eq!(read_page(&path, None, BIG).unwrap_err(), Refused("wal_large")); // a log that no checkpoint folded back and that grew past what is read
}

#[test]
fn a_log_that_grew_is_read_from_where_the_last_read_ended_and_a_log_started_anew_from_its_start() {
    let scratch = Scratch::new("agy-wal-resume");
    let ends = ends();
    let (first, second) = (ends[7], ends[11]);
    let path = put_walled(&scratch, "a.db", &LOG[..first]);
    let log_path = scratch.0.join("a.db-wal");
    let mut keep = None;
    let counts = |db: &Db| -> Result<(usize, usize), Refused> { Ok(db.wal_counts().unwrap()) };
    let (_, looked) = with_db(&path, &mut keep, counts).unwrap();
    assert_eq!(looked, (first - HEADER) / FRAME);
    std::fs::write(&log_path, &LOG[..second]).unwrap();
    let (_, looked) = with_db(&path, &mut keep, counts).unwrap();
    assert_eq!(looked, (second - first) / FRAME, "only the frames that are new are looked at");
    assert_eq!(with_db(&path, &mut keep, |db| page_of(db, None, BIG)).unwrap().said, said_below(base() + 12));
    // a frame that is half written when the log is read is looked at again when it is whole, and the transaction before it is not read twice
    std::fs::write(&log_path, &LOG[..second + 100]).unwrap();
    with_db(&path, &mut keep, counts).unwrap();
    std::fs::write(&log_path, &LOG[..ends[12]]).unwrap();
    let (_, looked) = with_db(&path, &mut keep, counts).unwrap();
    assert_eq!(looked, (ends[12] - second) / FRAME);
    assert_eq!(with_db(&path, &mut keep, |db| page_of(db, None, BIG)).unwrap().said, said_below(base() + 13));
    // the log started anew: other salts and the checksum of the header made again; none of the frames of the earlier use counts, and what was kept of them is not used
    let mut anew = LOG[..ends[12]].to_vec();
    anew[16] ^= 1;
    let sum = wal::checksum(false, (0, 0), &anew[..24]);
    anew[24..28].copy_from_slice(&sum.0.to_be_bytes());
    anew[28..32].copy_from_slice(&sum.1.to_be_bytes());
    std::fs::write(&log_path, &anew).unwrap();
    assert_eq!(with_db(&path, &mut keep, |db| page_of(db, None, BIG)).unwrap().said, said_below(base()));
}

#[test]
fn a_read_that_saw_the_file_or_the_log_change_under_it_is_made_again_and_gives_up_after_three_tries() {
    let scratch = Scratch::new("agy-wal-changing");
    let path = put_walled(&scratch, "a.db", LOG);
    let calls = Cell::new(0u64);
    let touch = |seconds: u64| {
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + seconds)).unwrap();
    };
    // the file is written once during the first read (a checkpoint): the read is made again and the second gives the answer
    let said = with_db(&path, &mut None, |db| {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            touch(1);
        }
        page_of(db, None, BIG)
    })
    .unwrap()
    .said;
    assert_eq!((calls.get(), said), (2, expected()));
    calls.set(0);
    let err = with_db(&path, &mut None, |db| {
        calls.set(calls.get() + 1);
        touch(10 + calls.get());
        page_of(db, None, BIG)
    })
    .unwrap_err();
    assert_eq!((err, calls.get()), (Refused("changing"), 3));
    // the log is started anew during the read: the read is made again, and the log it finds is another one (here: one whose header does not follow), which is refused by name
    calls.set(0);
    let log_path = scratch.0.join("a.db-wal");
    let err = with_db(&path, &mut None, |db| {
        calls.set(calls.get() + 1);
        let mut log = LOG.to_vec();
        log[17] ^= 1;
        std::fs::write(&log_path, &log).unwrap();
        page_of(db, None, BIG)
    })
    .unwrap_err();
    assert_eq!((err, calls.get()), (Refused("wal_checksum"), 1));
}

#[test]
fn the_newest_step_of_a_page_is_told_only_for_the_newest_page() {
    let scratch = Scratch::new("agy-wal-top");
    let path = put_walled(&scratch, "a.db", LOG);
    let newest = read_page(&path, None, Limits { said: 3, ..BIG }).unwrap();
    assert_eq!(newest.top, Some(steps() - 1));
    let above = read_page(&path, newest.next_before, Limits { said: 3, ..BIG }).unwrap();
    assert_eq!(above.top, None);
    assert_eq!(read_page(&put(&scratch, "b.db", WALLED), None, BIG).unwrap().top, Some(base() - 1)); // the file alone ends where the log begins
}

#[test]
fn what_was_said_after_a_step_comes_oldest_first_in_pages_that_chain_and_the_newest_step_is_known() {
    let scratch = Scratch::new("agy-wal-after");
    let (plain, walled) = (put(&scratch, "p.db", PAGED), put_walled(&scratch, "w.db", LOG));
    for path in [&plain, &walled] {
        let mut reader = Reader::new(path.clone());
        assert_eq!(reader.newest().unwrap(), Some(steps() - 1));
        for after in [-1, 0, 6, 57, base() - 1, steps() - 15, steps() - 2, steps() - 1, steps() + 5] {
            let all = reader.read_after(after, BIG, true).unwrap();
            let want: Vec<Said> = expected().into_iter().filter(|s| s.idx > after).collect();
            assert_eq!(all.said, want, "after {after}");
            assert_eq!((all.reached, all.more), (after.max(steps() - 1), false), "after {after}");
            // in pages of five sayings, each going on where the one before stopped, the same sayings
            let (mut got, mut from) = (Vec::new(), after);
            loop {
                let page = reader.read_after(from, Limits { said: 5, ..BIG }, true).unwrap();
                assert!(page.said.len() <= 5);
                got.extend(page.said.clone());
                from = page.reached;
                if !page.more {
                    break;
                }
            }
            assert_eq!(got, want, "pages after {after}");
        }
    }
    // a limit of the steps looked at, and of the bytes, stops the page the same way
    let mut reader = Reader::new(walled.clone());
    let page = reader.read_after(-1, Limits { rows: 10, ..BIG }, true).unwrap();
    assert!(page.more && page.reached == 9);
    let page = reader.read_after(-1, Limits { bytes: 1, ..BIG }, true).unwrap();
    assert!(page.more && page.said.len() == 1);
    assert_eq!(Reader::new(put(&scratch, "x.db", &[b'x'; 200])).read_after(0, BIG, true), Err(Refused("not_sqlite")));
}

#[test]
fn the_sayings_after_a_step_are_the_ones_of_the_log_when_the_file_alone_has_none_of_them() {
    let scratch = Scratch::new("agy-wal-late");
    let path = put_walled(&scratch, "a.db", LOG);
    let late = Reader::new(path).read_after(base() - 1, BIG, true).unwrap();
    assert!(!late.said.is_empty() && late.said.iter().all(|s| s.idx >= base()));
    assert_eq!(late.said, expected().into_iter().filter(|s| s.idx >= base()).collect::<Vec<_>>());
    let alone = Reader::new(put(&scratch, "b.db", WALLED)).read_after(base() - 1, BIG, true).unwrap();
    assert_eq!((alone.said, alone.reached), (Vec::new(), base() - 1)); // without its log the file has nothing after its last step
}

#[test]
fn the_signature_of_a_store_changes_when_its_file_or_its_log_does_and_not_otherwise() {
    let scratch = Scratch::new("agy-wal-signature");
    let ends = ends();
    let path = put_walled(&scratch, "a.db", &LOG[..ends[3]]);
    let reader = Reader::new(path.clone());
    let first = reader.signature().unwrap();
    assert_eq!(reader.signature(), Some(first));
    std::fs::write(scratch.0.join("a.db-wal"), &LOG[..ends[4]]).unwrap();
    let grown = reader.signature().unwrap();
    assert_ne!(grown, first);
    std::fs::remove_file(scratch.0.join("a.db-wal")).unwrap();
    let alone = reader.signature().unwrap();
    assert_ne!(alone, grown);
    assert_eq!(alone[2..], [0, 0]); // no log is a log of nothing
    assert_eq!(Reader::new(scratch.0.join("missing.db")).signature(), None);
}

#[test]
fn a_saying_the_program_is_still_writing_is_waited_for_and_is_not_on_the_page_the_conversation_is_opened_with() {
    let scratch = Scratch::new("agy-wal-running");
    let path = put(&scratch, "r.db", RUNNING);
    let said = |f: &Follow| f.said.iter().map(|s| (s.idx, s.text.clone())).collect::<Vec<_>>();
    let before_the_answer = vec![(1, "first question".to_string()), (2, "first answer".to_string()), (3, "second question".to_string())];
    let waiting = Reader::new(path.clone()).read_after(-1, BIG, true).unwrap();
    assert_eq!(said(&waiting), before_the_answer);
    assert_eq!((waiting.reached, waiting.unfinished, waiting.more), (3, true, false)); // the reading stops before the answer that is being written, and what is after it
    let again = Reader::new(path.clone()).read_after(3, BIG, true).unwrap();
    assert!(again.said.is_empty() && again.unfinished && again.reached == 3);
    // after the time that was given it, it is taken as it is: a program that ended in the middle of it leaves it so
    let taken = Reader::new(path.clone()).read_after(3, BIG, false).unwrap();
    assert_eq!(said(&taken), vec![(4, "second answer, half of it".to_string())]);
    assert_eq!((taken.reached, taken.unfinished), (5, false));
    // the page the conversation is opened with has not got it either, and the follower goes on from the step below it
    let page = read_page(&path, None, BIG).unwrap();
    assert_eq!(page.said.iter().map(|s| s.idx).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(page.top, Some(3));
}
