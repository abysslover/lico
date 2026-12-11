//! The unit tests of `lico-procs`: what `/proc` says about a process and when a signal may reach a group. They start `sleep` and a script of their own and signal only those; none ends the
//! groups in the process-wide list (`end_listed_groups` has its own test binary), because the list is shared by every test of one binary.

use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{signal_group, start_time};

/// A process that is not a zombie: a zombie is dead, its parent has not looked yet.
fn alive(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => !stat.rsplit_once(") ").is_some_and(|(_, rest)| rest.starts_with('Z')),
        Err(_) => false,
    }
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("lico-procs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_signal_reaches_a_group_only_while_the_pid_is_the_process_that_was_noted_and_leads_its_group() {
    let mut leader = Command::new("sleep").arg("30").process_group(0).spawn().unwrap(); // leads a group of its own
    let mut follower = Command::new("sleep").arg("30").spawn().unwrap(); // is in this test's group
    let (lp, fp) = (leader.id(), follower.id());
    let (ls, fs) = (start_time(lp).unwrap(), start_time(fp).unwrap());
    assert!(!signal_group(lp, "1", 9), "another start time: the pid is not the process that was noted");
    assert!(alive(lp));
    assert!(!signal_group(fp, &fs, 9), "it does not lead its group: a signal to that group would reach this test as well");
    assert!(alive(fp));
    assert!(signal_group(lp, &ls, 9));
    leader.wait().unwrap();
    assert!(!signal_group(lp, &ls, 9), "a process that is gone is not signalled");
    follower.kill().unwrap();
    follower.wait().unwrap();
}

#[test]
fn the_start_time_of_a_process_is_the_same_on_every_call_and_a_process_that_does_not_exist_has_none() {
    let mine = std::process::id();
    let first = start_time(mine).expect("this process has a start time");
    assert!(!first.is_empty() && first.bytes().all(|b| b.is_ascii_digit()), "the start time is the number of ticks since boot, as `/proc` counts them: {first:?}");
    assert_eq!(start_time(mine).as_deref(), Some(first.as_str()), "the same for the whole life of a process");
    assert_eq!(start_time(u32::MAX), None, "a pid that is not in `/proc` has no start time, and is no error");
}

#[test]
fn the_fields_of_a_process_are_counted_after_the_last_bracket_so_a_name_with_spaces_and_brackets_does_not_move_them() {
    let dir = scratch("name");
    let script = dir.join("a) b (c d)");
    std::fs::write(&script, "#!/bin/sh\nsleep 30\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut child = Command::new(&script).stdin(Stdio::null()).process_group(0).spawn().unwrap();
    let pid = child.id();
    let deadline = Instant::now() + Duration::from_secs(5);
    let stat = loop {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        if stat.contains(") b (") || Instant::now() > deadline {
            break stat;
        }
        std::thread::sleep(Duration::from_millis(20)); // the process is still the copy of this one until it has run the script
    };
    assert!(stat.contains(") b ("), "the name of the process holds brackets and spaces, or this test checks nothing: {stat:?}");
    let start = start_time(pid).expect("a start time even with that name");
    assert!(!start.is_empty() && start.bytes().all(|b| b.is_ascii_digit()), "{start:?}");
    assert!(signal_group(pid, &start, 9), "the group is found too: the process leads it");
    child.wait().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
