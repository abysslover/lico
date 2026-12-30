//! The log of a session whose conversation is kept on another computer (`M30-P02`): its lines are in the memory of the process and in no file of this computer.

use super::*;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_memlog_{tag}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Every file under the log folder and the folder of the times beside it whose name begins with the session.
fn files_of(dir: &Path, id: &str) -> Vec<String> {
    let mut found = Vec::new();
    for folder in [dir.to_path_buf(), crate::stamps::dir_for(dir)] {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&format!("{id}.")) {
                found.push(name);
            }
        }
    }
    found.sort();
    found
}

fn said(view: &LogView) -> Vec<(i64, Vec<u8>)> {
    let mut all = Vec::new();
    view.scan_each(|seq, bytes| {
        all.push((seq, bytes.to_vec()));
        true
    })
    .unwrap();
    all
}

#[test]
fn a_log_in_memory_writes_no_file_and_gives_back_what_was_said() {
    let dir = scratch("none");
    let mut log = Log::new(&dir, "ma", 0);
    log.to_memory();
    for seq in 0..1_000 {
        log.append(seq, format!("line {seq}").as_bytes(), Some(1_700_000_000 + seq as u64 * 60)).unwrap();
    }
    log.sync();
    assert!(log.in_memory());
    assert_eq!(files_of(&dir, "ma"), Vec::<String>::new(), "no segment and no file of the times");
    assert_eq!(log.disk_bytes(), 0);
    let read = log.view().read(0, 1_000, 5_000).unwrap();
    assert_eq!((read.len(), read[0].clone(), read[999].clone()), (1_000, (0, b"line 0".to_vec()), (999, b"line 999".to_vec())));
    assert_eq!(said(&log.view()), read, "a search reads the same lines");
    assert_eq!(log.view().read(500, 503, 2).unwrap(), [(500, b"line 500".to_vec()), (501, b"line 501".to_vec())], "a range and a limit");
    assert_eq!(log.oldest(1_000), 0);
    assert_eq!(log.stamps(998, 1_000).runs, [(998, 1_700_000_000 + 998 * 60), (999, 1_700_000_000 + 999 * 60)], "the times are kept in memory");
    let (after, next, _) = Log::recover(&dir, "ma", 0);
    assert_eq!((next, after.view().read(0, 10, 10).unwrap().len()), (0, 0), "a new process finds nothing of it on this computer");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn the_lines_a_log_kept_in_files_go_into_memory_and_every_file_of_it_goes() {
    let dir = scratch("move");
    let mut log = Log::new(&dir, "mb", 0);
    for seq in 0..5_000 {
        log.append(seq, format!("line {seq}").as_bytes(), Some(1_700_000_000 + seq as u64 * 60)).unwrap();
    }
    std::fs::write(dir.join("mb.00000000000000009000.seg.damaged"), b"a torn tail of an earlier day").unwrap();
    std::fs::write(dir.join("mbx.00000000000000000000.seg"), b"").unwrap();
    let before = log.view().read(0, 5_000, 10_000).unwrap();
    let files = files_of(&dir, "mb");
    assert!(files.iter().filter(|name| name.ends_with(".seg")).count() == 2 && files.contains(&"mb.times".to_string()) && files.len() == 4, "{files:?}");
    log.to_memory();
    assert_eq!(files_of(&dir, "mb"), Vec::<String>::new(), "the segments, what was set aside and the file of the times are gone");
    assert!(dir.join("mbx.00000000000000000000.seg").exists(), "a file of another session is not touched");
    assert_eq!(log.view().read(0, 5_000, 10_000).unwrap(), before, "every line is still there, from memory");
    assert_eq!(log.stamps(4_999, 5_000).runs, [(4_999, 1_700_000_000 + 4_999 * 60)]);
    log.append(5_000, b"said after the move", None).unwrap();
    assert_eq!(log.view().read(4_999, 5_001, 10).unwrap(), [(4_999, b"line 4999".to_vec()), (5_000, b"said after the move".to_vec())]);
    assert_eq!(files_of(&dir, "mb"), Vec::<String>::new(), "and what is said afterwards makes no file");
    log.to_memory();
    assert_eq!(log.view().read(0, 6_000, 10_000).unwrap().len(), 5_001, "asked twice, nothing is lost");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}

#[test]
fn a_log_in_memory_lets_its_oldest_lines_go_at_its_bound_and_keeps_the_newest() {
    let dir = scratch("bound");
    let mut log = Log::new(&dir, "mc", 0);
    log.to_memory();
    let line = vec![b'x'; 64 * 1024];
    let records = (MEMORY_MAX / line.len()) as i64 + 200; // 200 lines (12.5 MiB) more than the bound holds
    for seq in 0..records {
        log.append(seq, &line, None).unwrap();
    }
    let held: usize = log.sizes.iter().sum();
    assert!(held <= MEMORY_MAX + MEMORY_SEGMENT_BYTES + line.len() + HEADER, "{held} bytes are held");
    assert!(held >= MEMORY_MAX / 2, "{held} bytes are held: only what is over the bound goes");
    let oldest = log.oldest(records);
    assert!(oldest > 0 && oldest < records - 100, "the oldest line held is {oldest} of {records}");
    let kept = log.view().read(0, records, usize::MAX).unwrap();
    assert_eq!((kept.first().map(|r| r.0), kept.last().map(|r| r.0), kept.len() as i64), (Some(oldest), Some(records - 1), records - oldest), "what is held is one unbroken run up to the newest line");
    assert_eq!(held, log.view.memory.as_ref().unwrap().lock().unwrap().iter().map(|segment| segment.1.len()).sum::<usize>(), "the count is the bytes that are held");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_purge_empties_a_log_in_memory_and_a_log_moved_into_memory_keeps_only_what_fits() {
    let dir = scratch("purge");
    let mut log = Log::new(&dir, "md", 0);
    log.to_memory();
    log.append(0, b"a line", None).unwrap();
    log.purge();
    assert_eq!((log.view().read(0, 10, 10).unwrap().len(), log.disk_bytes(), log.oldest(7)), (0, 0, 7));

    let mut big = Log::new(&dir, "me", 0);
    let line = vec![b'y'; 1024 * 1024];
    for seq in 0..(4096 * 2 + 10) {
        big.append(seq, if seq % 512 == 0 { &line } else { b"short" }, None).unwrap(); // three segments: 8 MiB, 8 MiB, and a small one
    }
    big.to_memory();
    let first = big.oldest(0);
    assert_eq!(first, 4096, "the newest whole segments that fit the bound are held: the oldest (8 MiB of 16 and a little) is not");
    assert_eq!(big.view().read(0, 10_000, usize::MAX).unwrap().len(), 4096 + 10);
    assert_eq!(files_of(&dir, "me"), Vec::<String>::new(), "no file is left of the part that was let go either");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&dir));
}
