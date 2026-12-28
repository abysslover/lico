//! What Lico gives the programs, what it hears from them, and that each word of the person reaches them once.

mod claude_adapter;
mod claude_hears;
mod codex_adapter;
mod codex_turns;
mod given;

use lico_stage::{Folder, Host};
use std::path::PathBuf;

use crate::talks::common::input;

/// The most memory a process ever held, in KiB.
#[track_caller]
pub fn peak(pid: i32) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    status.lines().find_map(|line| line.strip_prefix("VmHWM:")).and_then(|rest| rest.split_whitespace().next()).unwrap().parse().unwrap()
}

/// Whether a line of a record holds nothing that moves the cursor or ends a line.
pub fn plain(line: &str) -> bool {
    !line.chars().any(|c| c < ' ' || matches!(c, '\u{7f}' | '\u{2028}' | '\u{2029}'))
}

/// The kinds of the files under the folder of a test that hold `secret`, sorted.
pub fn suffixes(folder: &Folder, secret: &str) -> Vec<String> {
    let kind = |path: PathBuf| path.extension().unwrap_or_default().to_string_lossy().into_owned();
    let mut all: Vec<String> = lico_stage::accounts::that_hold(secret, &[folder.path()]).into_iter().map(kind).collect();
    all.sort();
    all
}

/// Says `t0`, `t1` ... to a session, each on a connection of its own. Every other time the person's side goes before the answer comes, and says the same again under the same number.
#[track_caller]
pub fn with_lost_replies(run: &Host, session: &str, generation: i64, count: usize) {
    for k in 0..count {
        let request = input(session, generation, &format!("x-{k}"), &format!("t{k}"));
        let mut one = run.conn();
        one.send(&request);
        if k % 2 == 0 {
            drop(one);
            run.conn().ok(request);
        } else {
            one.read();
        }
    }
}
