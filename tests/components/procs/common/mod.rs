//! What the contract tests share: what `/proc` says about a process and a wait that gives up.

use std::time::{Duration, Instant};

/// A process that is not a zombie (a zombie is dead; its parent has not looked yet).
pub fn alive(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => !stat.rsplit_once(") ").is_some_and(|(_, rest)| rest.starts_with('Z')),
        Err(_) => false,
    }
}

/// The process group of `pid` as `/proc` says it (the fifth field, counted after the last bracket).
pub fn group_of(pid: u32) -> u32 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    stat.rsplit_once(") ").unwrap().1.split(' ').nth(2).unwrap().parse().unwrap()
}

pub fn eventually(what: &str, within: Duration, f: impl Fn() -> bool) {
    let end = Instant::now() + within;
    while !f() {
        assert!(Instant::now() < end, "still not so after {within:?}: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}
