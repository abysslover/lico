//! The record of a session, its cursors, its retention, and views that come, go and stall.

use lico_stage::{host, records, wait_until, Conn, Ends, Folder, Host, Start};
use serde_json::{json, Value};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn watch(conn: &mut Conn, session: &str) {
    conn.ok(json!({"op": "subscribe", "session": session, "after": -1, "snapshot": true}));
}

/// The sequences of the next `count` records.
fn next_seqs(conn: &mut Conn, count: usize) -> Vec<u64> {
    let mut got = Vec::new();
    while got.len() < count {
        let message = conn.read();
        if message["ev"] == "rec" {
            got.push(message["seq"].as_u64().unwrap());
        }
    }
    got
}

#[track_caller]
fn without_gap(seqs: &[u64], from: u64) {
    assert!(seqs.iter().copied().eq(from..from + seqs.len() as u64), "a gap or a record twice after {from}: {seqs:?}");
}

/// Gone, or dead and not yet waited for.
fn ended(pid: i64) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |stat| matches!(stat.rsplit(") ").next().and_then(|r| r.chars().next()), Some('Z' | 'X')))
}

#[test]
fn output_persists_and_stays_sequenced_without_a_window() {
    let folder = Folder::new();
    let mut run = host(&folder, Start { sessions: 1, producing: 1, rate: 200, ..Start::default() });
    let sid = run.sessions[0].clone();
    let mut gui = run.conn(); // a view attaches, then vanishes
    watch(&mut gui, &sid);
    pause(500);
    drop(gui);
    pause(2500); // nobody is attached while the output goes on
    let all = records(&run.log, &sid);
    assert!(all.len() >= 400, "{}", all.len()); // about 200 records a second for 3 s
    without_gap(&all.iter().map(|(seq, _)| *seq).collect::<Vec<_>>(), 0);
    assert!(all.iter().all(|(_, payload)| payload.len() == 1024));
    assert_eq!(mode(&run.log), 0o700);
    assert!(std::fs::read_dir(&run.log).unwrap().all(|entry| mode(&entry.unwrap().path()) == 0o600));

    // a program made through a connection that then closes keeps running: the host owns it, not the thread that served the request
    let mut asker = run.conn();
    let made = asker.ok(json!({"op": "session.create", "kind": "synthetic", "rate": 100, "history": 0}))["session"].as_str().unwrap().to_string();
    drop(asker);
    pause(1000);
    let mut probe = run.conn();
    let entry = probe.session(&made);
    assert!(entry["state"] == "running" && entry["seq"].as_i64().unwrap() > 20, "{entry}");
    let agents: Vec<i64> = probe.ok(json!({"op": "resources"}))["agents"].as_array().unwrap().iter().map(|a| a["pid"].as_i64().unwrap()).collect();
    assert_eq!(agents.len(), 2);

    // a second subscription on one connection does not bring every record twice
    let mut twice = run.conn();
    watch(&mut twice, &made);
    watch(&mut twice, &made);
    assert_eq!(probe.session(&made)["subscribers"], 1);
    let got = next_seqs(&mut twice, 30);
    without_gap(&got, got[0]);

    never_reads(&run, &mut probe, &made);

    // a later view goes on from its old cursor and sees exactly what followed
    let mut back = run.conn();
    let reply = back.ok(json!({"op": "subscribe", "session": sid, "after": 100}));
    assert!(reply["gap"] == false && reply["from"] == 101, "{reply}");
    without_gap(&next_seqs(&mut back, 150), 101);

    run.stop();
    wait_until(|| agents.iter().all(|pid| ended(*pid))); // no program outlives its host
}

/// A peer that asks and never reads its replies is cut off, and the host does not grow by them.
fn never_reads(run: &Host, probe: &mut Conn, session: &str) {
    let rss = |probe: &mut Conn| probe.ok(json!({"op": "resources"}))["rss_kb"].as_i64().unwrap();
    let before = rss(probe);
    let mut flood = run.conn();
    flood.patience(Duration::from_secs(1));
    let asks = format!("{{\"op\":\"snapshot\",\"session\":\"{session}\"}}\n");
    for _ in 0..60_000 {
        if flood.sock.write_all(asks.as_bytes()).is_err() {
            break;
        }
    }
    pause(1000);
    probe.ok(json!({"op": "hello"})); // others are still served
    assert!(rss(probe) < before + 48 * 1024, "unread replies grew the host");
    flood.patience(Duration::from_secs(3));
    let mut chunk = vec![0; 1 << 20];
    let closed = loop {
        match flood.sock.read(&mut chunk) {
            Ok(0) => break true,
            Ok(_) => {}
            Err(cause) => break cause.kind() == ErrorKind::ConnectionReset, // cut off with replies still unread
        }
    };
    assert!(closed, "the host kept a peer that never reads");
}

/// The queue is the margin of both views: the stalled one is dropped when it is full, and so is the attentive one when this process is held up for as long as it takes to fill. 65,536 bytes were
/// under 0.1 s of records, and 5 runs of 632 ended there (measured, M30-P14); 3 MiB are about 1.5 s, so the stalled view is still dropped well inside the 4 s and the attentive one has that long.
#[test]
fn a_slow_view_cannot_stall_the_host() {
    let folder = Folder::new();
    let mut run = host(&folder, Start { sessions: 1, producing: 1, rate: 1000, ..Start::default() }.args(["--queue-bytes", "3145728"]));
    let sid = run.sessions[0].clone();
    let mut slow = run.conn(); // subscribes and never reads again
    watch(&mut slow, &sid);
    let mut fast = run.conn();
    watch(&mut fast, &sid);
    let mut probe = run.conn();
    let first = fast.read()["seq"].as_u64().expect("a record"); // a session has no number before its first record
    let begun = Instant::now();
    let mut seqs = vec![first];
    while begun.elapsed() < Duration::from_secs(4) {
        let message = fast.read();
        assert_ne!(message["ev"], "overflow", "the attentive view itself was dropped, after {} records: it did not read for as long as the queue holds", seqs.len());
        if message["ev"] == "rec" {
            seqs.push(message["seq"].as_u64().unwrap());
        }
    }
    let took = begun.elapsed().as_secs_f64();
    let last = probe.session(&sid);
    // the host went on at its own pace, and the attentive view has every record
    let made = last["seq"].as_u64().unwrap() - first;
    assert!(made as f64 / took > 800.0, "{made} records in {took} s");
    without_gap(&seqs, seqs[0]);
    assert_eq!(last["subscribers"], 1, "only the stalled view was dropped");
    // the stalled view is told to begin again, and is not left waiting
    slow.patience(Duration::from_secs(5));
    let told = loop {
        match slow.try_read() {
            Ok(message) if message["ev"] == "overflow" => break true,
            Ok(_) => {}
            Err(Ends::Closed | Ends::Silent) => break false,
        }
    };
    assert!(told, "the stalled view was not told of its overflow");
    assert!(run.runs());
}

#[test]
fn the_edge_of_what_is_kept_reports_a_gap_and_a_snapshot() {
    let folder = Folder::new();
    let run = host(&folder, Start { sessions: 1, history: 1000, retain: 100, ..Start::default() });
    let sid = run.sessions[0].clone();
    let status = run.conn().session(&sid);
    let (oldest, last) = (status["oldest"].as_i64().unwrap(), status["seq"].as_i64().unwrap());
    // at least `retain` records are kept, dropped in whole segments of retain/4
    assert!(last == 999 && (100..=125).contains(&(last - oldest + 1)), "{status}");
    let kept = records(&run.log, &sid).len();
    assert!((1..=125).contains(&kept), "the disk holds {kept}");

    let subscribe = |cursor: i64| -> Value { run.conn().ok(json!({"op": "subscribe", "session": sid, "after": cursor})) };
    let inside = subscribe(oldest - 1); // the first record that is kept can still be replayed
    assert!(inside["gap"] == false && inside["from"] == oldest, "{inside}");
    let outside = subscribe(oldest - 2); // one record older cannot
    assert!(outside["gap"] == true && outside["from"].as_i64() == outside["snapshot"]["seq"].as_i64().map(|seq| seq + 1), "{outside}");
    assert_eq!(subscribe(last)["gap"], false, "nothing was missed");
    assert_eq!(subscribe(last + 5)["gap"], true, "a cursor from the future is not trusted");
}

/// The record is whole (the owner's rule of 2026-11-27): `--retain 0` drops nothing, so the oldest stays 0 and a cursor before the first record is no gap.
#[test]
fn retain_zero_keeps_every_record() {
    let folder = Folder::new();
    let run = host(&folder, Start { sessions: 1, history: 5000, retain: 0, ..Start::default() });
    whole(&run, 5000);
    let reply = run.conn().ok(json!({"op": "subscribe", "session": run.sessions[0], "after": -1}));
    assert!(reply["gap"] == false && reply["from"] == 0, "{reply}");
}

/// The default of `lico-host` is the whole record too: more than the 2048 records of the old default stay, and the host says so.
#[test]
fn a_host_started_without_retain_keeps_every_record() {
    let folder = Folder::new();
    let run = host(&folder, Start { sessions: 1, history: 3000, says_retain: false, ..Start::default() });
    whole(&run, 3000);
}

#[track_caller]
fn whole(run: &Host, count: u64) {
    let mut conn = run.conn();
    assert_eq!(conn.ok(json!({"op": "hello"}))["retain"], 0);
    let status = conn.session(&run.sessions[0]);
    assert!(status["oldest"] == 0 && status["seq"] == count - 1, "{status}");
    let seqs: Vec<u64> = records(&run.log, &run.sessions[0]).iter().map(|(seq, _)| *seq).collect();
    assert_eq!(seqs.len() as u64, count);
    without_gap(&seqs, 0);
}

/// R5m: the host drops its oldest segment while a test reads. The reading is then what it would have been a moment later, and any other trouble is said.
#[test]
fn the_reader_of_the_record_leaves_out_only_a_segment_that_is_gone() {
    let folder = Folder::new();
    let segment = |name: &str, first: u64| {
        let data: Vec<u8> = (first..first + 3).flat_map(|seq| [&2u32.to_le_bytes()[..], &seq.to_le_bytes()[..], format!("{seq:02}").as_bytes()].concat()).collect();
        std::fs::write(folder.join(&format!("{name}.{first:020}.seg")), data).unwrap();
    };
    segment("s1", 0);
    segment("s1", 3);
    let is = |seqs: std::ops::Range<u64>| seqs.map(|seq| (seq, format!("{seq:02}").into_bytes())).collect::<Vec<_>>();
    assert_eq!(records(folder.path(), "s1"), is(0..6));
    // a link to nothing is listed and cannot be opened: as a segment that went after the listing
    let gone = folder.join(&format!("s1.{0:020}.seg", 0));
    std::fs::remove_file(&gone).unwrap();
    std::os::unix::fs::symlink(folder.join("nothing"), &gone).unwrap();
    assert_eq!(records(folder.path(), "s1"), is(3..6));
    assert_eq!(records(folder.path(), "s2"), []);
    std::fs::create_dir(folder.join(&format!("s3.{0:020}.seg", 0))).unwrap();
    assert!(std::panic::catch_unwind(|| records(folder.path(), "s3")).is_err(), "a segment that is there and cannot be read is no empty record");
}
