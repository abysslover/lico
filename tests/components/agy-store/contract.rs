//! The contract of `lico-agy-store` (SPEC.md): what a user of the component may rely on, through the public names only. The stores are the ones `make-agy-fixtures`
//! writes with the real SQLite library (`lico_agy_store::testing`); nothing here reads a file of the owner's.

use lico_agy_store::testing::{store, FORMAT, LAYOUT, LOG, MEASURED, OTHER, PAGED, PAGED_SAID, RUNNING, SUMMARIES, TOOL, WALLED};
use lico_agy_store::{cursor, idx_of, layout, read_page, seq_of, store_path, summaries, times, Limits, Reader, Refused, Said, Summary, LINES, MAX_TEXT, MAX_WHOLE};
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
    assert_eq!((followed.said, followed.more, followed.unfinished, followed.running), (expected(), false, false, false));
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
    assert_eq!((taken.unfinished, taken.running, waiting.running), (false, true, false), "and it is told that it was not finished");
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
fn a_saying_that_was_left_unfinished_holds_nothing_once_a_later_one_stands_after_it() {
    let scratch = Scratch::new("left");
    let read = |steps: &[(i64, i64, &str)], hold: bool| {
        let found = Reader::new(put(&scratch, "l.db", &store(steps))).read_after(-1, BIG, hold).unwrap();
        (found.said.len(), found.reached, found.unfinished, found.running, found.left)
    };
    let killed = [(14, 3, "a question"), (15, 1, "half an ans"), (TOOL, 1, "a tool")];
    assert_eq!(read(&killed, true), (1, 0, true, false, None), "a tool after it is no saying: it is waited for");
    assert_eq!(read(&killed, false), (2, 2, false, true, None));
    let went_on = [&killed[..], &[(14, 3, "another question"), (15, 3, "an answer")]].concat();
    for hold in [true, false] {
        assert_eq!(read(&went_on, hold), (4, 4, false, false, Some(1)), "what stands after it does not wait, and only the last saying of all can be running");
    }
    let again = [&went_on[..], &[(15, 1, "being wr")]].concat();
    assert_eq!((read(&again, true), read(&again, false)), ((4, 4, true, false, Some(1)), (5, 5, false, true, Some(1))));
    let page = read_page(&scratch.0.join("l.db"), None, BIG).unwrap();
    assert_eq!((page.said.len(), page.top), (4, Some(4)), "the page the conversation is opened with has what the follower goes on after");
}

#[test]
fn a_place_is_known_again_by_its_mark_until_something_below_it_is_another() {
    let scratch = Scratch::new("mark");
    let first = [(14, 3, "a question"), (15, 3, "an answer"), (TOOL, 1, "a tool that ru")];
    let read = |steps: &[(i64, i64, &str)], after: i64, mark: u64| Reader::whole(put(&scratch, "m.db", &store(steps))).read_on(after, mark, BIG, true).unwrap();
    let is_at = |steps: &[(i64, i64, &str)], mark: u64| Reader::whole(put(&scratch, "n.db", &store(steps))).is_at(2, mark).unwrap();
    let (found, mark) = read(&first, -1, 0);
    assert!(found.reached == 2 && mark != 0);
    assert_eq!(read(&first, 2, mark).1, mark, "nothing was read, and the place is the same");
    let with = |at: usize, step: (i64, i64, &'static str)| {
        let mut steps = first.to_vec();
        steps[at] = step;
        steps.extend([(15, 3, "more"), (14, 3, "and more")]);
        steps
    };
    assert!(is_at(&first, mark) && is_at(&with(2, (TOOL, 3, "a tool that ran to its end, with all it told")), mark), "a tool goes on and the conversation too: the same record");
    for (other, why) in [(with(1, (15, 3, "an answer to something else")), "another answer"), (with(2, (15, 3, "a tool that ru")), "another kind of step"), (first[..2].to_vec(), "a step less")] {
        assert!(!is_at(&other, mark), "{why}");
    }
    assert!(is_at(&with(1, (15, 3, "an answer to something else")), 0), "no mark: only that the step is there");
    assert_eq!(Reader::whole(scratch.0.join("n.db")).read_on(-1, 0, Limits { rows: 0, ..BIG }, true).unwrap().1, 0, "nothing was read");

    let last = Reader::whole(put(&scratch, "r.db", RUNNING)).read_on(-1, 0, BIG, false).unwrap();
    assert_eq!((last.0.running, last.1), (true, 0), "the last saying was taken unfinished: there is no mark");
}

#[test]
fn a_saying_that_is_finished_after_a_later_one_was_added_is_told_by_the_mark_and_one_that_never_is_is_not() {
    let scratch = Scratch::new("finished-late");
    let steps = |status: i64, words: &'static str, more: usize| [vec![(14, 3, "a question"), (15, status, words), (14, 3, "typed meanwhile")], vec![(15, 3, "more"); more]].concat();
    let mut reader = Reader::whole(put(&scratch, "f.db", &store(&steps(1, "half", 0))));
    let (found, mark) = reader.read_on(-1, 0, BIG, true).unwrap();
    assert_eq!((found.left, found.reached), (Some(1), 2));
    put(&scratch, "f.db", &store(&steps(1, "half and more", 4)));
    assert!(reader.is_at(2, mark).unwrap(), "it is not finished, however often it changes: the record is not read again");
    let (found, later) = reader.read_on(2, mark, BIG, true).unwrap();
    assert_eq!((found.left, found.reached), (None, 6));
    assert!(reader.is_at(6, later).unwrap());
    put(&scratch, "f.db", &store(&steps(3, "half and more and its end", 4)));
    assert!(!reader.is_at(6, later).unwrap(), "it is finished: told from a later place too");
    let (_, again) = reader.read_on(-1, 0, BIG, true).unwrap();
    assert!(reader.is_at(6, again).unwrap(), "and once only");

    // a page that ends with the one that was left
    put(&scratch, "f.db", &store(&steps(1, "half", 0)));
    let (found, mark) = reader.read_on(-1, 0, Limits { said: 2, ..BIG }, true).unwrap();
    assert!(found.reached == 1 && found.more && mark != 0 && reader.is_at(1, mark).unwrap());
}

#[test]
fn a_reader_for_what_is_kept_has_the_whole_of_a_long_saying_and_says_when_a_bound_took_something() {
    let scratch = Scratch::new("whole");
    let (long, over) = ("한".repeat(300 << 10), "x".repeat(MAX_WHOLE + 1));
    let path = put(&scratch, "w.db", &store(&[(14, 3, "a question"), (15, 3, &long), (TOOL, 3, &long)]));
    let whole = Reader::whole(path.clone()).read_after(-1, BIG, true).unwrap();
    assert!(whole.said.len() == 2 && whole.said[1].text == long && !whole.cut && !whole.said[1].cut);
    let shown = Reader::new(path).read_after(-1, BIG, true).unwrap();
    assert_eq!((shown.said.len(), shown.cut), (1, true), "the window leaves out a row of that size, as before, and says so");
    let large = Reader::whole(put(&scratch, "x.db", &store(&[(14, 3, "a question"), (15, 3, &over), (14, 3, "after it")]))).read_after(-1, BIG, true).unwrap();
    assert_eq!((large.said.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), large.cut), (vec!["a question", "after it"], true));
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

#[test]
fn the_list_of_the_conversations_tells_the_title_the_folder_and_the_conversation_that_started_each() {
    let scratch = Scratch::new("summaries");
    let path = put(&scratch, "conversation_summaries.db", SUMMARIES);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap(); // as the program leaves it
    let found = summaries(&scratch.0).unwrap();
    let is = |title: &str, folder: Option<&str>, parent: Option<&str>, sub: bool| Summary { title: title.into(), folder: folder.map(str::to_string), parent: parent.map(str::to_string), sub };
    for (id, want) in [
        ("main", is("A title", Some("/work/proj"), None, false)),
        ("untitled", is("first line of it", Some("/work/a b%/한"), None, false)),
        ("bare", is("", None, None, false)),
        ("child", is("A task", Some("/work/proj"), Some("main"), true)),
        ("deep", is("No parent named", None, None, true)),
        ("below", is("Told by the flag", None, None, true)),
        ("large", is("A long summary", Some("/work/large"), Some("main"), true)),
        ("more-60", is("number 60", Some("/work/more"), None, false)),
    ] {
        assert_eq!(found.get(id), Some(&want), "{id}");
    }
    assert_eq!(found.len(), 67);
    assert_eq!(std::fs::read(&path).unwrap(), SUMMARIES, "nothing is written");
}

#[test]
fn a_list_that_is_not_there_or_is_a_link_or_another_store_is_refused_by_a_name() {
    let scratch = Scratch::new("no-summaries");
    assert_eq!(summaries(&scratch.0), Err(Refused("not_a_file")));
    let path = put(&scratch, "conversation_summaries.db", PAGED);
    assert_eq!(summaries(&scratch.0), Err(Refused("no_table")));
    std::fs::remove_file(&path).unwrap();
    lico_os::unix::fs::symlink(put(&scratch, "other.db", SUMMARIES), &path).unwrap();
    assert_eq!(summaries(&scratch.0), Err(Refused("not_a_file")));
}
