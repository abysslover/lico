//! A window that finds a host of another build at its socket puts one of its own build there, with sessions or without; a host of its own build it leaves alone, and only the person ends that one.

use lico_stage::{build, proc::ended, wait_for, wait_until, wait_upto, Desk};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// The program with one byte more, which makes it another build, and the ids of both: this build and the other.
fn older(desk: &Desk) -> (PathBuf, String, String) {
    let (now, folder) = (build(), desk.folder.folder("older"));
    let data = std::fs::read(now.join("lico")).unwrap();
    let id = data.iter().fold(BASIS, |id, byte| (id ^ u64::from(*byte)).wrapping_mul(PRIME));
    for name in ["lico", "lico-synth-agent"] {
        lico_testkit::copied(&now.join(name), &folder.join(name));
    }
    // by a child too: a program that this process holds open for writing cannot be started
    assert!(Command::new("sh").args(["-c", "printf '\\000' >> \"$1\"", "sh"]).arg(folder.join("lico")).status().unwrap().success());
    (folder.join("lico"), format!("{id:016x}"), format!("{:016x}", id.wrapping_mul(PRIME)))
}

/// What the host says; while one takes the place of another nobody answers for a moment.
#[track_caller]
fn status(desk: &Desk) -> Value {
    wait_for(|| serde_json::from_slice(&desk.cli(&["status"]).stdout).ok())
}

#[test]
fn a_host_of_another_build_is_replaced_by_the_window_with_a_session_or_without() {
    for sessions in [0, 1] {
        let desk = Desk::new();
        let (program, ours, theirs) = older(&desk);
        desk.host_of(&program, sessions, &["--no-renew".into()]);
        let old = desk.host_pid().unwrap();
        assert_eq!((status(&desk)["build"].as_str(), ended(old)), (Some(theirs.as_str()), false));
        let window = desk.open();
        wait_upto(Duration::from_secs(15), || (status(&desk)["pid"] != old).then_some(()));
        assert!(ended(old), "{sessions}");
        assert_eq!(status(&desk)["build"], ours.as_str(), "{sessions}");
        // how many sessions went on is said too; a synthetic one is none of them
        let line = format!("Restarted the host (new build {}, was {}); resumed 0 sessions.", &ours[..8], &theirs[..8]);
        window.until(|u| u["header"].as_str().is_some_and(|header| header.contains(&line)));
    }
}

#[test]
fn a_host_of_the_same_build_is_left_alone_and_the_stop_command_ends_one_with_sessions_only_by_force() {
    let desk = Desk::new();
    desk.host(1, &[]);
    let old = desk.host_pid().unwrap();
    let window = desk.open();
    // a host that is changed in its place keeps its number: only the window says it
    for _ in 0..10 {
        let header = window.ui()["header"].as_str().unwrap().to_string();
        assert!(!["Restarted the host", "Updated the host", "Updating the host", "was replaced"].iter().any(|word| header.contains(word)), "{header}");
        std::thread::sleep(Duration::from_millis(100));
    }
    let refused = desk.cli(&["host", "stop"]);
    let said: Value = serde_json::from_slice(&refused.stdout).unwrap();
    assert_eq!((refused.status.code(), &said["error"]), (Some(2), &"busy".into()), "{said}");
    assert!(!ended(old) && status(&desk)["pid"] == old && window.alive());
    let forced = desk.cli(&["host", "stop", "--force"]);
    assert_eq!(forced.status.code(), Some(0), "{forced:?}");
    wait_until(|| ended(old));
}
