//! What a restart finds of a log kept in files (`Log::recover`), what a reader meets when a file is cut or gone, and what the log keeps of its own state: the whole records
//! stay, everything from the first damage on is set aside and never read as a line, and a reader opens only the files that hold a line it was asked for.

use super::*;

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
    let dir = std::env::temp_dir().join(format!("lico_logrec_{tag}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn fill(log: &mut Log, from: i64, until: i64) {
    for seq in from..until {
        log.append(seq, format!("line {seq}").as_bytes(), Some(1_700_000_000 + seq as u64)).unwrap();
    }
}

fn seg(dir: &Path, id: &str, first: i64) -> PathBuf {
    dir.join(format!("{id}.{first:020}.seg"))
}

/// The names of the files of the session in the log folder, with the zeros of the number left out: `0.seg`, `100.seg.damaged`.
fn names(dir: &Path, id: &str) -> Vec<String> {
    let mut found: Vec<(i64, String)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let (number, kind) = name.strip_prefix(&format!("{id}."))?.split_once('.')?;
            Some((number.parse().ok()?, kind.to_string()))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(number, kind)| format!("{number}.{kind}")).collect()
}

fn record(seq: i64, text: &[u8]) -> Vec<u8> {
    [&(text.len() as u32).to_le_bytes()[..], &(seq as u64).to_le_bytes()[..], text].concat()
}

fn add_bytes(path: &Path, bytes: &[u8]) {
    OpenOptions::new().append(true).open(path).unwrap().write_all(bytes).unwrap();
}

fn lines(view: &LogView) -> Vec<i64> {
    let mut all = Vec::new();
    view.scan_each(|seq, _| {
        all.push(seq);
        true
    })
    .unwrap();
    all
}

fn mode(path: &Path) -> u32 {
    use lico_os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn only_a_log_that_was_written_to_since_its_last_sync_has_something_to_sync() {
    let dir = scratch("dirty");
    let mut log = Log::new(&dir, "da", 0);
    assert!(!log.dirty, "a new log has written nothing");
    log.append(0, b"a line", None).unwrap();
    assert!(log.dirty);
    log.sync();
    assert!(!log.dirty);
    log.append(1, b"another", None).unwrap();
    log.to_memory();
    assert!(!log.dirty, "a log in memory has no file to sync");
    log.append(2, b"said in memory", None).unwrap();
    assert!(!log.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_record_cut_at_the_end_is_set_aside_the_whole_records_stay_and_the_log_goes_on() {
    let dir = scratch("torn");
    let mut log = Log::new(&dir, "ta", 0);
    fill(&mut log, 0, 10);
    drop(log);
    let path = seg(&dir, "ta", 0);
    let good = std::fs::read(&path).unwrap();
    let cut = [&50u32.to_le_bytes()[..], &10u64.to_le_bytes()[..], b"only the beginning of fifty bytes"].concat();
    add_bytes(&path, &cut);
    std::fs::write(path.with_extension("seg.damaged"), b"set aside on an earlier day|").unwrap();
    let (log, next, report) = Log::recover(&dir, "ta", 0);
    assert_eq!((next, report.torn_bytes, report.segments_set_aside), (10, cut.len(), 0));
    assert_eq!(std::fs::read(&path).unwrap(), good, "the file is cut back to its whole records");
    assert_eq!(std::fs::read(path.with_extension("seg.damaged")).unwrap(), [&b"set aside on an earlier day|"[..], &cut].concat(), "what was cut off is kept, after what was set aside before");
    assert_eq!(log.view().read(0, 100, 100).unwrap().len(), 10);
    drop(log);
    let (mut log, next, again) = Log::recover(&dir, "ta", 0);
    assert_eq!((next, again.torn_bytes, again.segments_set_aside), (10, 0, 0), "a second restart finds nothing wrong");
    log.append(next, b"said after the restart", None).unwrap();
    assert_eq!(log.view().read(9, 11, 10).unwrap(), [(9, b"line 9".to_vec()), (10, b"said after the restart".to_vec())]);
    assert_eq!(names(&dir, "ta"), ["0.seg", "0.seg.damaged", "10.seg"], "what is said after a restart begins a file of its own");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn a_record_whose_number_is_not_the_next_one_ends_the_log_there_though_it_is_whole() {
    let dir = scratch("number");
    let mut log = Log::new(&dir, "wa", 0);
    fill(&mut log, 0, 5);
    drop(log);
    let path = seg(&dir, "wa", 0);
    let wrong = [record(9, b"a line of another place"), record(6, b"and the one after it")].concat();
    add_bytes(&path, &wrong);
    let (log, next, report) = Log::recover(&dir, "wa", 0);
    assert_eq!((next, report.torn_bytes, report.segments_set_aside), (5, wrong.len(), 0));
    assert_eq!(lines(&log.view()), [0, 1, 2, 3, 4], "no line after the wrong number is read as a line of the conversation");
    let aside = path.with_extension("seg.damaged");
    assert_eq!((std::fs::read(&aside).unwrap(), mode(&aside)), (wrong, 0o600), "what was set aside is kept whole, for the owner alone");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn the_segments_after_a_missing_one_are_set_aside_whole() {
    let dir = scratch("gap");
    let mut log = Log::new(&dir, "ga", 400);
    fill(&mut log, 0, 450);
    drop(log);
    assert_eq!(names(&dir, "ga"), ["0.seg", "100.seg", "200.seg", "300.seg", "400.seg"]);
    std::fs::remove_file(seg(&dir, "ga", 100)).unwrap();
    let (log, next, report) = Log::recover(&dir, "ga", 400);
    assert_eq!((next, report.torn_bytes, report.segments_set_aside), (100, 0, 3));
    assert_eq!(names(&dir, "ga"), ["0.seg", "200.seg.damaged", "300.seg.damaged", "400.seg.damaged"]);
    assert_eq!(log.view().read(0, 1_000, 1_000).unwrap().len(), 100, "the lines before the gap are the log");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn everything_from_the_first_segment_out_of_its_place_on_is_set_aside_also_one_whose_number_fits() {
    let dir = scratch("stray");
    let mut log = Log::new(&dir, "sa", 400);
    fill(&mut log, 0, 250);
    drop(log);
    std::fs::write(seg(&dir, "sa", 50), record(50, b"a segment that begins inside another")).unwrap();
    let (log, next, report) = Log::recover(&dir, "sa", 400);
    assert_eq!((next, report.segments_set_aside), (100, 3), "the segment at 100 follows the first one, but it comes after the damage");
    assert_eq!(names(&dir, "sa"), ["0.seg", "50.seg.damaged", "100.seg.damaged", "200.seg.damaged"]);
    assert_eq!(lines(&log.view()).len(), 100);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn after_a_segment_with_a_torn_end_no_later_segment_is_taken_even_when_no_record_was_lost() {
    let dir = scratch("after");
    let mut log = Log::new(&dir, "fa", 400);
    fill(&mut log, 0, 250);
    drop(log);
    add_bytes(&seg(&dir, "fa", 100), b"xyz");
    let (log, next, report) = Log::recover(&dir, "fa", 400);
    assert_eq!((next, report.torn_bytes, report.segments_set_aside), (200, 3, 1));
    assert_eq!(names(&dir, "fa"), ["0.seg", "100.seg", "100.seg.damaged", "200.seg.damaged"]);
    assert_eq!(lines(&log.view()).len(), 200);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn a_segment_with_no_whole_record_is_removed_so_that_the_next_line_can_begin_it_again() {
    let dir = scratch("none");
    let mut log = Log::new(&dir, "na", 400);
    fill(&mut log, 0, 200);
    drop(log);
    std::fs::write(seg(&dir, "na", 200), b"torn at birth").unwrap();
    std::fs::write(seg(&dir, "na", 300), record(300, b"a later segment")).unwrap();
    let (mut log, next, report) = Log::recover(&dir, "na", 400);
    assert_eq!((next, report.torn_bytes, report.segments_set_aside), (200, 13, 1));
    assert_eq!(names(&dir, "na"), ["0.seg", "100.seg", "200.seg.damaged", "300.seg.damaged"], "its bytes are set aside, its file is gone, and what came after it is set aside");
    log.append(200, b"line 200 again", None).unwrap();
    assert_eq!(log.view().read(199, 201, 10).unwrap(), [(199, b"line 199".to_vec()), (200, b"line 200 again".to_vec())]);

    let mut log = Log::new(&dir, "ea", 0);
    fill(&mut log, 0, 5);
    drop(log);
    std::fs::write(seg(&dir, "ea", 5), b"").unwrap(); // the file was made and the host ended before the first record was written
    let (mut log, next, report) = Log::recover(&dir, "ea", 0);
    assert_eq!((next, report.torn_bytes, report.segments_set_aside, names(&dir, "ea")), (5, 0, 0, vec!["0.seg".to_string()]), "an empty file is no damage");
    log.append(5, b"line 5", None).unwrap();
    assert_eq!(lines(&log.view()), [0, 1, 2, 3, 4, 5]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn a_log_whose_oldest_segments_were_let_go_comes_back_from_where_it_begins() {
    let dir = scratch("later");
    let mut log = Log::new(&dir, "ra", 64);
    fill(&mut log, 0, 200);
    let oldest = log.oldest(200);
    assert!(oldest > 0 && 200 - oldest >= 64, "the oldest line kept is {oldest}");
    drop(log);
    let (log, next, report) = Log::recover(&dir, "ra", 64);
    assert_eq!((next, log.oldest(next), report.torn_bytes, report.segments_set_aside), (200, oldest, 0, 0), "a first segment that does not begin at zero is no damage");
    assert_eq!(lines(&log.view()), (oldest..200).collect::<Vec<_>>());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn the_newest_segments_go_into_memory_as_one_unbroken_run_and_the_newest_one_whatever_its_size() {
    let dir = scratch("run");
    let mut over = Log::new(&dir, "oa", 0);
    let line = vec![b'z'; 1024 * 1024];
    for seq in 0..17 {
        over.append(seq, &line, None).unwrap(); // one segment of 17 MiB: more than the bound
    }
    over.to_memory();
    assert_eq!((over.oldest(17), over.view().read(0, 100, 100).unwrap().len()), (0, 17), "the newest lines are never lost by the move");

    let mut log = Log::new(&dir, "ob", 0);
    for seq in 0..(4096 * 3 + 10) {
        log.append(seq, if (4096..4096 * 3).contains(&seq) && seq % 512 == 0 { &line } else { b"short" }, None).unwrap(); // a small segment, 8 MiB, 8 MiB, a small one
    }
    log.to_memory();
    assert_eq!(log.oldest(0), 4096 * 2, "the small oldest segment would fit, but the one after it does not: what is held has no hole");
    assert_eq!(lines(&log.view()), (4096 * 2..4096 * 3 + 10).collect::<Vec<i64>>());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn only_the_segments_of_this_session_and_what_was_set_aside_of_them_go_when_its_lines_move_into_memory() {
    let dir = scratch("own");
    let mut log = Log::new(&dir, "ka", 0);
    fill(&mut log, 0, 3);
    for name in ["ka.00000000000000000009.seg.damaged", "kab.00000000000000000000.seg.damaged", "ka.00000000000000000000.kept"] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    log.to_memory();
    assert!(!seg(&dir, "ka", 0).exists() && !dir.join("ka.00000000000000000009.seg.damaged").exists());
    assert!(dir.join("kab.00000000000000000000.seg.damaged").exists(), "what was set aside of another session, whose name begins alike");
    assert!(dir.join("ka.00000000000000000000.kept").exists(), "a file that is neither a segment nor set aside is not touched");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn a_log_in_memory_begins_a_new_segment_after_256_lines_or_a_megabyte() {
    let dir = scratch("segments");
    let mut log = Log::new(&dir, "pa", 0);
    log.to_memory();
    fill(&mut log, 0, 1_000);
    assert_eq!(log.view.segments, [(0, 256), (256, 256), (512, 256), (768, 232)]);
    let mut heavy = Log::new(&dir, "pb", 0);
    heavy.to_memory();
    let line = vec![b'w'; 1024 * 1024];
    for seq in 0..3 {
        heavy.append(seq, &line, None).unwrap();
    }
    heavy.append(3, b"short", None).unwrap();
    heavy.append(4, b"short", None).unwrap();
    assert_eq!(heavy.view.segments, [(0, 1), (1, 1), (2, 1), (3, 2)], "a segment that holds a megabyte takes no more, so that what is let go at the bound is little");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_reader_opens_only_the_segments_that_hold_a_line_it_was_asked_for() {
    let dir = scratch("reader");
    let mut log = Log::new(&dir, "va", 400);
    fill(&mut log, 0, 250);
    let view = log.view();
    std::fs::remove_file(seg(&dir, "va", 0)).unwrap(); // let go since the view was taken
    assert_eq!(view.read(150, 160, 100).unwrap().len(), 10, "the lines of a later segment are read though an older file is gone");
    std::fs::remove_file(seg(&dir, "va", 200)).unwrap();
    assert_eq!(view.read(190, 200, 100).unwrap().len(), 10, "a request that ends where a segment begins does not open that segment");
    assert!(view.read(0, 50, 10).is_err(), "lines that were asked for and whose file is gone are an error, not an empty answer");
    assert_eq!(lines(&view), (100..200).collect::<Vec<i64>>(), "a search passes over a segment that is gone and goes on with the next");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn a_reader_gives_the_whole_records_of_a_segment_whose_last_record_is_cut() {
    let dir = scratch("cut");
    let mut log = Log::new(&dir, "ca", 0);
    fill(&mut log, 0, 5);
    add_bytes(&seg(&dir, "ca", 0), &[&50u32.to_le_bytes()[..], &5u64.to_le_bytes()[..], b"cut"].concat());
    let view = log.view();
    assert_eq!(view.read(0, 100, 100).unwrap().iter().map(|record| record.0).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
    assert_eq!(lines(&view), [0, 1, 2, 3, 4]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}
