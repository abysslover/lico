//! The durable log of a session (`M25-P19`, step 0): with `retain == 0` every record is kept and no segment is dropped; with a number the oldest whole segments go (the rule the tests of the host rely on).

use super::*;
use std::path::PathBuf;

struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&self.0));
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("lico_log_{tag}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn fill(log: &mut Log, records: i64) {
    for seq in 0..records {
        log.append(seq, format!("line {seq}").as_bytes(), None).unwrap();
    }
}

fn segment_files(dir: &Path, id: &str) -> usize {
    std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{id}.")) && e.file_name().to_string_lossy().ends_with(".seg")).count()
}

#[test]
fn with_retain_zero_nothing_is_ever_dropped() {
    let dir = scratch("zero");
    let mut log = Log::new(&dir, "sa", 0);
    fill(&mut log, 10_000);
    assert_eq!(segment_files(&dir, "sa"), 3, "10,000 records make three segments of 4,096 records at most");
    let all = log.view().read(0, 10_000, 20_000).unwrap();
    assert_eq!(all.len(), 10_000, "the first record and the last are both still there");
    assert_eq!(all.first().map(|r| r.0), Some(0));
    assert_eq!(all.last().map(|r| r.0), Some(9_999));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn with_a_number_the_oldest_whole_segments_go_and_at_least_that_many_stay() {
    let dir = scratch("number");
    let mut log = Log::new(&dir, "sb", 100);
    fill(&mut log, 1_000);
    let kept = log.view().read(0, 1_000, 2_000).unwrap();
    assert!(kept.len() >= 100 && kept.len() <= 125, "{} records kept", kept.len());
    assert_eq!(kept.last().map(|r| r.0), Some(999));
    assert!(kept.first().map_or(0, |r| r.0) > 0, "the oldest segment is gone");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_log_with_retain_zero_comes_back_whole_after_a_restart() {
    let dir = scratch("restart");
    {
        let mut log = Log::new(&dir, "sc", 0);
        fill(&mut log, 5_000);
    }
    let (log, next, report) = Log::recover(&dir, "sc", 0);
    assert_eq!(next, 5_000, "the next sequence follows the last record");
    assert_eq!((report.torn_bytes, report.segments_set_aside), (0, 0));
    assert_eq!(log.view().read(0, 5_000, 10_000).unwrap().len(), 5_000);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_record_written_as_of_a_time_is_stamped_with_that_time_and_none_is_now() {
    let dir = scratch("timed");
    let mut log = Log::new(&dir, "st", 0);
    let before = now_secs();
    log.append(0, b"said long ago", Some(1_764_000_000)).unwrap();
    log.append(1, b"said a minute later", Some(1_764_000_060)).unwrap();
    log.append(2, b"said just now", None).unwrap();
    let stamps = log.times.stamps();
    assert_eq!((stamps.at(0), stamps.at(1)), (Some(1_764_000_000), Some(1_764_000_060)));
    assert!(stamps.at(2).is_some_and(|at| at >= before), "no time is the time of writing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The text of an input is echoed into the record as a person wrote it, or as another session did (its later lines are agent text, tagged when they look like a record of the host).
#[test]
fn the_text_of_an_input_is_echoed_as_a_person_wrote_it_or_as_another_session_did() {
    let text = "first\n[peer reply] not the host's";
    let echoed = |origin: Origin, id: &str| {
        let dir = scratch("echo");
        let mut s = Session::new(id.to_string(), false, &dir, 100, 100);
        s.auto_title = Some("kept".into()); // no title is derived, so the registry is not marked by this test
        s.record_input("r1", text, origin, 10);
        s.window.iter().filter_map(|(_, b)| String::from_utf8(b.clone()).ok()).filter(|r| r.starts_with(">> ")).collect::<Vec<_>>()
    };
    let by_person = echoed(Origin::Person, "s0000000000000021");
    let by_session = echoed(Origin::Session(1), "s0000000000000022");
    assert_eq!(by_person, crate::echo::records_from(text, false));
    assert_eq!(by_session, crate::echo::records_from(text, true));
    assert_ne!(by_person, by_session, "the same words are told differently when a session sent them");
}

/// A title the record gives to a session that the registry did not know a title for makes the registry dirty (it is written at the next tick); the same title as before does not.
#[test]
fn a_session_found_after_a_restart_marks_the_registry_dirty_only_when_its_title_changed() {
    if !crate::flags::tests::alone("session::log_tests::a_session_found_after_a_restart_marks_the_registry_dirty_only_when_its_title_changed") {
        return;
    }
    let dir = scratch("title");
    let mut first = Session::new("s0000000000000031".to_string(), false, &dir, 100, 100);
    first.append(b">> a title from the record".to_vec());
    drop(first);
    let entry = |title: Option<&str>| crate::kept::Entry {
        session: "s0000000000000031".into(), provider: "claude".into(), generation: 0, account: None, credential_generation: 0, provider_session: None, state_at: 1,
        last_active_at: 1, auto_title: title.map(str::to_string), mode: "chat", account_removed: false, settings: Default::default(), tokens: None, tab_closed: false, waiting: Vec::new(), keeps_waiting: false, made_by: None, earlier: Vec::new(), contexts: Vec::new(), hops: (0, 0),
    };
    let _ = crate::flags::take_dirty();
    let (s, _) = Session::recovered(&entry(None), &dir, 100, 100);
    assert_eq!(s.auto_title.as_deref(), Some("a title from the record"));
    assert!(crate::flags::take_dirty(), "the title is new to the registry");
    let (_, _) = Session::recovered(&entry(Some("a title from the record")), &dir, 100, 100);
    assert!(!crate::flags::take_dirty(), "the registry already holds that title");
}
