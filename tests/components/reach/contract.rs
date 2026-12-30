//! The contract of `lico-reach` by its public names: what this machine holds is looked at as before, and at once.

use lico_reach::{answers, far, is_dir, GLANCE, PATIENCE, SILENT};
use std::path::Path;
use std::time::{Duration, Instant};

#[test]
fn a_path_of_this_machine_answers_at_once_whatever_it_is() {
    let started = Instant::now();
    let here = std::env::current_dir().unwrap();
    assert!(!far(Path::new("/proc")) && answers(Path::new("/proc"), Duration::ZERO));
    assert_eq!(is_dir(Path::new("/"), Duration::ZERO), Some(true));
    assert_eq!(is_dir(Path::new("/proc/self/status"), Duration::ZERO), Some(false), "a file is no folder");
    assert_eq!(is_dir(Path::new("/proc/no such name"), Duration::ZERO), Some(false), "nor is what is not there");
    assert!(answers(&here.join("no such folder/deep"), PATIENCE) && answers(Path::new("a relative one"), Duration::ZERO));
    assert!(started.elapsed() < PATIENCE);
}

#[test]
fn the_window_waits_shorter_than_the_host_and_the_refusal_has_one_word() {
    assert!(GLANCE < Duration::from_millis(500) && GLANCE < PATIENCE && PATIENCE < Duration::from_secs(5));
    assert_eq!(SILENT, "folder_not_answering");
}
