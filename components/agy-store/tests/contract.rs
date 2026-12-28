//! The contract of `lico-agy-store` (SPEC.md): what a user of the component may rely on, through the public names only. The stores are the ones `make-agy-fixtures`
//! writes with the real SQLite library (`lico_agy_store::testing`); nothing here reads a file of the owner's.

use lico_agy_store::testing::{FORMAT, LAYOUT, LOG, MEASURED, OTHER, PAGED, PAGED_SAID, RUNNING, WALLED};
use lico_agy_store::{cursor, idx_of, layout, read_page, seq_of, store_path, times, Limits, Reader, Refused, Said, LINES, MAX_TEXT};
use lico_os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const BIG: Limits = Limits { said: 10_000, bytes: usize::MAX, rows: 100_000 };

/// A folder under the temporary directory that goes with the test, removed when it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("lico-agy-store-contract-{tag}-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put(scratch: &Scratch, name: &str, bytes: &[u8]) -> PathBuf {
    let path = scratch.0.join(name);
    std::fs::write(&path, bytes).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    path
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// What was said in the fixture, oldest first, as the maker of the fixtures (`make-agy-fixtures`) wrote it down.
fn expected() -> Vec<Said> {
    let value: serde_json::Value = serde_json::from_str(PAGED_SAID).unwrap();
    value["said"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| Said { idx: s["idx"].as_i64().unwrap(), user: s["user"].as_bool().unwrap(), at: s["at"].as_i64().unwrap(), text: s["text"].as_str().unwrap().to_string(), cut: false })
        .collect()
}

#[test]
fn the_store_of_a_session_is_under_the_home_of_the_program_and_an_id_that_is_not_a_plain_name_has_none() {
    let home = Path::new("/work/home");
    assert_eq!(store_path(home, "0f3a9c52-1111-4222-8333-444455556666").unwrap(), home.join(".gemini/antigravity-cli/conversations/0f3a9c52-1111-4222-8333-444455556666.db"));
    for id in ["", "..", "../x", "a/b", "-lead", "a.b", "a b"] {
        assert_eq!(store_path(home, id), None, "{id:?}");
    }
    assert_eq!(store_path(home, &"a".repeat(65)), None);
}

#[test]
fn everything_the_person_and_the_program_said_is_read_in_order_and_what_a_tool_or_the_thinking_said_never_is() {
    let scratch = Scratch::new("all");
    let page = read_page(&put(&scratch, "a.db", PAGED), None, BIG).unwrap();
    assert_eq!(page.said, expected());
    assert_eq!(page.next_before, None, "nothing is above the oldest step");
    assert!(page.top.is_some(), "the newest page says where a follower goes on from");
    assert!(page.said.iter().all(|s| !s.text.contains("THINKING") && !s.text.contains("TOOL-") && s.text.len() <= MAX_TEXT));
}

#[test]
fn a_page_holds_at_most_what_the_limits_allow_and_the_pages_above_it_give_every_saying_once_and_in_order() {
    let scratch = Scratch::new("pages");
    let path = put(&scratch, "a.db", PAGED);
    let (mut got, mut before) = (Vec::new(), None);
    loop {
        let page = read_page(&path, before, Limits { said: 7, bytes: usize::MAX, rows: 100_000 }).unwrap();
        assert!(page.said.len() <= 7);
        got.splice(0..0, page.said);
        match page.next_before {
            Some(next) => before = Some(next),
            None => break,
        }
    }
    assert_eq!(got, expected());
    let small = read_page(&path, None, Limits { said: 100_000, bytes: 300, rows: 100_000 }).unwrap();
    assert!(small.said.len() < 120 && small.next_before.is_some(), "a limit of bytes stops a page and says that more is above");
}

#[test]
fn the_layout_names_the_version_and_the_table_so_that_a_caller_can_compare_both_with_what_it_knows() {
    let scratch = Scratch::new("layout");
    let measured = layout(&put(&scratch, "m.db", MEASURED)).unwrap();
    assert_eq!(measured.user_version, 1);
    assert!(measured.steps.starts_with("CREATE TABLE `steps`"), "{}", measured.steps);
    let other_table = layout(&put(&scratch, "l.db", LAYOUT)).unwrap();
    assert_eq!(other_table.user_version, 1);
    assert_ne!(other_table.steps, measured.steps);
    assert_ne!(layout(&put(&scratch, "p.db", PAGED)).unwrap().user_version, 1);
    assert!(layout(&put(&scratch, "f.db", FORMAT)).is_ok(), "a store of another step format has a layout; it is the reading of its steps that is refused by the caller");
}

#[test]
fn a_store_of_another_shape_a_damaged_file_or_a_journal_with_something_in_it_is_refused_by_a_name() {
    let scratch = Scratch::new("refused");
    assert_eq!(read_page(&put(&scratch, "o.db", OTHER), None, BIG).unwrap_err(), Refused("columns"));
    let mut broken = PAGED.to_vec();
    broken[0] = b'X';
    assert_eq!(read_page(&put(&scratch, "b.db", &broken), None, BIG).unwrap_err(), Refused("not_sqlite"));
    assert_eq!(read_page(&put(&scratch, "e.db", b""), None, BIG).unwrap_err(), Refused("header"));
    let path = put(&scratch, "j.db", PAGED);
    std::fs::write(scratch.0.join("j.db-journal"), b"hot").unwrap();
    assert_eq!(read_page(&path, None, BIG).unwrap_err(), Refused("being_written"));
    assert_eq!(read_page(&scratch.0.join("missing.db"), None, BIG).unwrap_err(), Refused("not_a_file"));
}

#[test]
fn only_a_regular_private_file_is_opened_a_file_others_can_read_and_a_link_are_not() {
    let scratch = Scratch::new("private");
    let path = put(&scratch, "a.db", PAGED);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    assert_eq!(read_page(&path, None, BIG).unwrap_err(), Refused("not_private"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(read_page(&path, None, BIG).is_ok());
    let link = scratch.0.join("link.db");
    lico_os::unix::fs::symlink(&path, &link).unwrap();
    assert_eq!(read_page(&link, None, BIG).unwrap_err(), Refused("not_a_file"));
}

#[test]
fn reading_never_writes_the_store_nor_leaves_a_file_beside_it() {
    let scratch = Scratch::new("readonly");
    let path = put(&scratch, "a.db", WALLED);
    put(&scratch, "a.db-wal", LOG);
    let before = (std::fs::read(&path).unwrap(), std::fs::read(scratch.0.join("a.db-wal")).unwrap());
    let _ = (read_page(&path, None, BIG).unwrap(), layout(&path).unwrap(), times(&path, 0, i64::MAX).unwrap(), Reader::new(path.clone()).read_after(-1, BIG, true).unwrap());
    assert_eq!((std::fs::read(&path).unwrap(), std::fs::read(scratch.0.join("a.db-wal")).unwrap()), before);
    let mut names: Vec<String> = std::fs::read_dir(&scratch.0).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    names.sort();
    assert_eq!(names, ["a.db", "a.db-wal"]);
}

#[test]
fn the_times_asked_for_are_the_times_the_store_holds_for_the_steps_between() {
    let scratch = Scratch::new("times");
    let path = put(&scratch, "a.db", PAGED);
    let want: Vec<(i64, i64)> = expected().iter().filter(|s| s.at > 0).map(|s| (s.idx, s.at)).collect();
    assert_eq!(times(&path, 0, i64::MAX).unwrap(), want);
    let between: Vec<(i64, i64)> = want.iter().copied().filter(|(idx, _)| (10..20).contains(idx)).collect();
    assert!(!between.is_empty());
    assert_eq!(times(&path, 10, 20).unwrap(), between);
    assert_eq!(times(&path, 5, 5).unwrap(), Vec::new());
}

#[test]
fn a_store_is_read_with_its_log_as_the_program_that_writes_it_sees_it_and_the_file_alone_is_the_older_conversation() {
    let scratch = Scratch::new("walled");
    let walled = put(&scratch, "a.db", WALLED);
    put(&scratch, "a.db-wal", LOG);
    assert_eq!(read_page(&walled, None, BIG).unwrap().said, expected(), "the last steps come from the log");
    let alone = read_page(&put(&scratch, "b.db", WALLED), None, BIG).unwrap().said;
    assert!(!alone.is_empty() && alone.len() < expected().len() && expected().starts_with(&alone));
    let followed = Reader::new(walled).read_after(-1, BIG, true).unwrap();
    assert_eq!((followed.said, followed.more, followed.unfinished), (expected(), false, false));
}

#[test]
fn the_follower_goes_on_from_where_it_stopped_and_waits_for_a_saying_the_program_is_still_writing() {
    let scratch = Scratch::new("follow");
    let path = put(&scratch, "r.db", RUNNING);
    let said = |f: &lico_agy_store::Follow| f.said.iter().map(|s| (s.idx, s.text.clone())).collect::<Vec<_>>();
    let waiting = Reader::new(path.clone()).read_after(-1, BIG, true).unwrap();
    assert_eq!(said(&waiting).len(), 3);
    assert_eq!((waiting.reached, waiting.unfinished, waiting.more), (3, true, false), "the reading stops before the answer that is being written");
    let again = Reader::new(path.clone()).read_after(waiting.reached, BIG, true).unwrap();
    assert!(again.said.is_empty() && again.unfinished && again.reached == 3);
    let taken = Reader::new(path.clone()).read_after(waiting.reached, BIG, false).unwrap();
    assert_eq!(taken.said.len(), 1, "after the time given to it, the half answer is taken as it is");
    assert!(!taken.unfinished);
    let mut reader = Reader::new(path);
    let first = reader.signature().unwrap();
    assert_eq!(reader.signature(), Some(first), "a store that did not change has the same signature");
    assert_eq!(first[2..], [0, 0], "no log is a log of nothing");
    assert_eq!(Reader::new(scratch.0.join("missing.db")).signature(), None);
    assert_eq!(reader.newest().unwrap(), Some(5));
    let page = read_page(&scratch.0.join("r.db"), None, BIG).unwrap();
    assert_eq!(page.top, Some(3), "the page the conversation is opened with has not got the unfinished saying, and the follower goes on from the step below it");
}

#[test]
fn a_conversation_rests_when_its_newest_step_is_a_finished_saying_of_the_program() {
    let scratch = Scratch::new("rest");
    let (running, paged) = (put(&scratch, "r.db", RUNNING), put(&scratch, "p.db", PAGED));
    let works = Reader::new(running).rest().unwrap();
    assert_eq!((works.rests, works.said), (false, None), "the newest step is a tool that runs, and the last whole saying is the person's");
    let rest = Reader::new(paged).rest().unwrap();
    assert!(rest.rests);
    assert_eq!(rest.said, expected().last().map(|s| s.text.clone()));
    assert_eq!(Reader::new(scratch.0.join("missing.db")).rest(), Err(Refused("not_a_file")));
}

#[test]
fn a_line_of_the_store_has_a_number_below_zero_that_keeps_the_order_and_names_its_step_again() {
    let cursor = 5000;
    let mut last = i64::MIN;
    for idx in [0, 1, 2, 999, 4999] {
        for line in [0usize, 1, 15] {
            let seq = seq_of(idx, line, cursor).unwrap();
            assert!(seq < 0 && seq > last, "step {idx} line {line}: {seq} after {last}");
            assert_eq!(idx_of(seq, cursor), Some(idx));
            last = seq;
        }
    }
    assert_eq!(LINES, 16);
    assert_eq!((seq_of(cursor, 0, cursor), seq_of(-1, 0, cursor)), (None, None), "only a step below the cursor has a line");
    assert_eq!(idx_of(0, cursor), None, "a line of a log is not a line of the store");
}

#[test]
fn where_the_tail_began_is_kept_in_a_private_file_beside_the_log_and_anything_else_reads_as_nothing() {
    let scratch = Scratch::new("cursor");
    let log = scratch.0.join("log");
    std::fs::create_dir_all(&log).unwrap();
    let dir = cursor::dir_for(&log);
    assert_eq!(dir, scratch.0.join("log.agy"));
    assert_eq!(cursor::read(&log, "s1"), None);
    cursor::write(&log, "s1", Some(4321));
    assert_eq!(cursor::read(&log, "s1"), Some(4321));
    assert_eq!((mode(&dir), mode(&dir.join("s1.agybefore"))), (0o700, 0o600));
    cursor::write(&log, "s1", None);
    assert_eq!(cursor::read(&log, "s1"), None, "nothing above: the file goes");
    cursor::write_pos(&log, "s1", 99);
    assert_eq!(cursor::read_pos(&log, "s1"), Some(99));
    for bad in ["", "../x", "a/b", "a.b"] {
        cursor::write(&log, bad, Some(5));
        assert_eq!(cursor::read(&log, bad), None, "{bad:?}: an id that is no file name is never a file");
    }
    cursor::write(&log, "s2", Some(7));
    cursor::sweep(&log, &["s2".to_string()].into_iter().collect());
    assert_eq!((cursor::read(&log, "s2"), cursor::read_pos(&log, "s1")), (Some(7), None), "a sweep keeps only the sessions it is told");
    cursor::forget(&log, "s2");
    assert_eq!(cursor::read(&log, "s2"), None);
}
