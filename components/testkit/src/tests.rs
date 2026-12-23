use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_testkit_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Threads that start a program again and again, as the other tests of a test process do, until they are told to end.
fn starting_programs(threads: usize) -> (Arc<AtomicBool>, Vec<std::thread::JoinHandle<u32>>) {
    let stop = Arc::new(AtomicBool::new(false));
    let all = (0..threads)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut started = 0;
                while !stop.load(Ordering::SeqCst) {
                    assert!(Command::new("true").status().unwrap().success());
                    started += 1;
                }
                started
            })
        })
        .collect();
    (stop, all)
}

#[test]
fn a_stand_in_and_a_copy_of_it_run_at_once_while_other_threads_start_programs() {
    let dir = scratch("busy");
    let (stop, threads) = starting_programs(8);
    let mut busy = Vec::new();
    for n in 0..150 {
        let (program, copy) = (dir.join(format!("p{n}")), dir.join(format!("c{n}")));
        // each is run right after it was made, with nothing in between: a moment later a file the process wrote itself is no longer busy either
        let mut run_at_once = |file: &PathBuf| match Command::new(file).output() {
            Ok(out) => assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{n}\n")),
            Err(e) => busy.push(format!("{}: {e}", file.display())),
        };
        stand_in(&program, &format!("#!/bin/sh\necho {n}\n"));
        run_at_once(&program);
        copied(&program, &copy);
        run_at_once(&copy);
    }
    stop.store(true, Ordering::SeqCst);
    let started: u32 = threads.into_iter().map(|t| t.join().unwrap()).sum();
    assert!(started >= 300, "the other threads started programs meanwhile: {started}");
    assert!(busy.is_empty(), "a program written through a child could not be run at once: {busy:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stand_in_is_closed_to_others_whatever_the_umask_and_writes_over_what_was_there() {
    let dir = scratch("mode");
    let program = dir.join("program");
    stand_in(&program, "#!/bin/sh\necho first\n");
    stand_in(&program, "#!/bin/sh\necho second and longer\n");
    assert_eq!(std::fs::read_to_string(&program).unwrap(), "#!/bin/sh\necho second and longer\n");
    assert_eq!(std::fs::metadata(&program).unwrap().permissions().mode() & 0o7777, 0o700);
    assert_eq!(Command::new(&program).output().unwrap().stdout, b"second and longer\n");
    let _ = std::fs::remove_dir_all(&dir);
}
