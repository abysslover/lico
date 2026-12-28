//! M31-P10: what `lico wait` waits for, and that it neither misses what happens at once nor ends before it.

use super::*;
use std::sync::mpsc;

struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        let dir = std::env::temp_dir().join(format!("lico_wait_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&dir).expect("a folder");
        Dir(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ask(words: &[&str]) -> Result<(String, i32), String> {
    run(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>())
}

/// Runs the wait beside the test; the first look must find it still waiting.
fn beside(words: Vec<String>) -> mpsc::Receiver<Result<(String, i32), String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || tx.send(run(&words)));
    assert!(rx.recv_timeout(Duration::from_millis(150)).is_err(), "nothing happened yet");
    rx
}

fn end(rx: mpsc::Receiver<Result<(String, i32), String>>) -> (String, i32) {
    rx.recv_timeout(Duration::from_secs(10)).expect("it ended").expect("it went well")
}

#[test]
fn a_file_is_waited_for_also_in_a_folder_that_is_not_there_yet() {
    let dir = Dir::new();
    let file = dir.0.join("a/b/X.done");
    let name = file.to_string_lossy().into_owned();
    let rx = beside(vec!["file".into(), name.clone()]);
    std::fs::create_dir_all(dir.0.join("a")).expect("a folder");
    std::fs::write(dir.0.join("a/other"), "x").expect("a file");
    std::fs::create_dir_all(dir.0.join("a/b")).expect("a folder");
    std::fs::write(&file, "exit 0").expect("the file");
    assert_eq!(end(rx), (format!("there: {name}"), 0));
    assert_eq!(ask(&["file", &name]), Ok((format!("there: {name}"), 0)), "one that is there already");
}

#[test]
fn a_change_is_a_write_a_making_and_a_taking_away() {
    let dir = Dir::new();
    let (log, new) = (dir.0.join("run.log"), dir.0.join("new"));
    std::fs::write(&log, "one\n").expect("a file");
    let words = || vec!["change".to_string(), log.to_string_lossy().into_owned(), new.to_string_lossy().into_owned()];
    let rx = beside(words());
    std::fs::write(dir.0.join("other"), "x").expect("a file beside them");
    std::fs::write(&log, "one\ntwo\n").expect("a longer one");
    assert_eq!(end(rx).0, format!("changed: {}", log.display()));
    let rx = beside(words());
    std::fs::write(&new, "x").expect("a new one");
    assert_eq!(end(rx).0, format!("changed: {}", new.display()));
    let rx = beside(words());
    std::fs::remove_file(&log).expect("taken away");
    assert_eq!(end(rx).0, format!("gone: {}", log.display()));
}

#[test]
fn a_process_is_waited_for_and_one_that_is_gone_has_ended() {
    let mut child = std::process::Command::new("sleep").arg("30").spawn().expect("a process");
    let pid = child.id().to_string();
    let rx = beside(vec!["process".into(), pid.clone()]);
    child.kill().expect("ended");
    assert_eq!(end(rx), (format!("ended: {pid}"), 0));
    let _ = child.wait();
    assert_eq!(ask(&["process", &pid]), Ok((format!("ended: {pid}"), 0)));
}

#[test]
fn a_limit_ends_the_wait_and_wrong_words_are_told() {
    let dir = Dir::new();
    let name = dir.0.join("never").to_string_lossy().into_owned();
    assert_eq!(ask(&["file", &name, "--limit", "0"]), Ok(("the limit came first".into(), LATE)));
    assert_eq!(ask(&["change", "--limit", "0", &name]).map(|r| r.1), Ok(LATE));
    assert_eq!(ask(&["process", &std::process::id().to_string(), "--limit", "0"]).map(|r| r.1), Ok(LATE));
    for wrong in [&[][..], &["file"], &["process", "x"], &["process", "0"], &["process", "-1"], &["port", "80"], &["file", &name, "--limit"], &["file", &name, "--limit", "soon"], &["file", "--help"]] {
        assert_eq!(ask(wrong), Err(USAGE.to_string()), "{wrong:?}");
    }
}

#[test]
fn remaining_ms_and_nearest_existing_dir_handle_deadlines_and_missing_ancestors() {
    assert_eq!(remaining_ms(None, u32::MAX, u32::MAX - 1), Some(u32::MAX));
    assert_eq!(remaining_ms(Some(Instant::now()), u32::MAX, u32::MAX - 1), None);
    let soon = remaining_ms(Some(Instant::now() + Duration::from_millis(50)), u32::MAX, 100);
    assert!(soon.is_some_and(|ms| (1..=100).contains(&ms)));
    let capped = remaining_ms(Some(Instant::now() + Duration::from_secs(60)), u32::MAX, 500);
    assert_eq!(capped, Some(500));

    let dir = Dir::new();
    let nested = dir.0.join("missing_a").join("missing_b").join("target.txt");
    assert_eq!(nearest_existing_dir(&nested), Some(dir.0.as_path()));
    let existing = dir.0.join("present");
    std::fs::create_dir(&existing).expect("present dir");
    assert_eq!(nearest_existing_dir(&existing.join("target.txt")), Some(existing.as_path()));
    assert_eq!(nearest_existing_dir(&existing), Some(dir.0.as_path()));
}
