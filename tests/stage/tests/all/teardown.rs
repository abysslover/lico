//! What a test started ends with it, also when the test fails, or what it starts does. (That a whole run which is told to end leaves nothing is the keeper's: `tools/xtask/tests/keep.rs`.)

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;

use lico_stage::{proc, wait_for, Desk, Display, InputMethod, Keyring, Keys};

const WHY: &str = "the test fails here on purpose";

/// Runs `test`, which must fail for `why`.
#[track_caller]
fn fails(why: &str, test: impl FnOnce()) {
    let cause = catch_unwind(AssertUnwindSafe(test)).expect_err("it did not fail");
    let said = cause.downcast_ref::<String>().cloned().or_else(|| cause.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
    assert!(said.contains(why), "it failed for another cause: {said}");
}

/// A file, and which one it is: the display of another test gets the name later, and the disk gives it the number of the one that went.
type Socket = (PathBuf, (u64, Option<SystemTime>));

fn socket(display: &Display) -> Socket {
    let at = PathBuf::from(display.name.replace(':', "/tmp/.X11-unix/X"));
    let birth = birth(&at).expect("a display has its socket");
    (at, birth)
}

fn birth(at: &Path) -> Option<(u64, Option<SystemTime>)> {
    let meta = std::fs::symlink_metadata(at).ok()?;
    Some((std::os::unix::fs::MetadataExt::ino(&meta), meta.created().ok()))
}

/// What a desk has while a window is open: the processes, the folders and the display.
fn of(desk: &Desk) -> (i32, Vec<PathBuf>, Socket) {
    let host = desk.conn().ok(serde_json::json!({"op": "status"}))["pid"].as_i64().unwrap() as i32;
    (host, vec![desk.runtime.clone(), desk.folder.path().to_path_buf()], socket(&desk.display))
}

#[track_caller]
fn nothing_is_left(pids: &[i32], folders: &[PathBuf], display: &Socket) {
    wait_for(|| pids.iter().all(|pid| proc::ended(*pid)).then_some(()));
    for folder in folders {
        assert!(!folder.exists(), "{} is still there", folder.display());
    }
    assert_ne!(birth(&display.0), Some(display.1), "the display left its socket");
}

#[test]
fn a_test_that_fails_with_a_window_open_leaves_no_host_no_window_no_display_and_no_folder() {
    let mut seen = None;
    fails(WHY, || {
        let desk = Desk::new();
        let window = desk.open(); // it starts a host, which is no child of the test
        let (host, folders, display) = of(&desk);
        seen = Some((vec![host, window.pid()], folders, display));
        assert!(!proc::ended(host) && window.alive());
        panic!("{WHY}");
    });
    let (pids, folders, display) = seen.unwrap();
    nothing_is_left(&pids, &folders, &display);
}

#[test]
fn a_window_that_fails_while_it_starts_leaves_no_host_no_display_and_no_folder() {
    let mut seen = None;
    fails(WHY, || {
        let desk = Desk::new();
        desk.host(0, &[]);
        seen = Some(of(&desk));
        let window = desk.open_with(Path::new("/bin/false"));
        assert!(window.alive(), "{WHY}");
    });
    let (host, folders, display) = seen.unwrap();
    nothing_is_left(&[host], &folders, &display);
}

#[test]
fn a_test_that_fails_with_a_keyring_open_leaves_no_bus_no_daemon_and_no_folder() {
    let mut seen = None;
    fails(WHY, || {
        let keyring = Keyring::new(Keys::Open);
        seen = Some((keyring.pids(), keyring.root().to_path_buf()));
        panic!("{WHY}");
    });
    let (pids, root) = seen.unwrap();
    assert_eq!(pids.len(), 2);
    assert!(pids.iter().all(|pid| proc::ended(*pid)));
    assert!(!root.exists());
}

/// The processes that have `line` in their environment, each with its `HOME`.
fn with(line: &str) -> BTreeMap<i32, PathBuf> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir("/proc").unwrap().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else { continue };
        let env = std::fs::read(entry.path().join("environ")).unwrap_or_default();
        let env: Vec<_> = env.split(|b| *b == 0).map(String::from_utf8_lossy).collect();
        if env.iter().any(|one| one == line) {
            found.insert(pid, env.iter().find_map(|one| one.strip_prefix("HOME=")).unwrap_or_default().into());
        }
    }
    found
}

#[test]
fn an_input_method_that_fails_while_it_starts_leaves_no_bus_no_daemon_and_no_folder() {
    // on a busy machine it can be up before its display is gone: then that was not the case this test is for
    assert!((0..20).any(|_| it_failed_while_it_started()), "it was up each time before its display was gone");
}

/// Whether the input method failed with its display; in any case nothing of it is left.
fn it_failed_while_it_started() -> bool {
    let mut display = Display::new();
    // the same display by a name that no other test uses: what is started for it is known by that
    display.name += ".0";
    let server = display.server_pid();
    let line = format!("DISPLAY={}", display.name);
    let (seen, over) = (Mutex::new(BTreeMap::new()), AtomicBool::new(false));
    let failed = std::thread::scope(|threads| {
        threads.spawn(|| {
            let mut ended = false;
            while !over.load(Ordering::SeqCst) {
                seen.lock().unwrap().extend(with(&line));
                if !ended && seen.lock().unwrap().len() >= 2 {
                    proc::signal(server, 9); // the bus and the daemon are up
                    ended = true;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });
        let failed = catch_unwind(AssertUnwindSafe(|| InputMethod::on(&display)));
        over.store(true, Ordering::SeqCst);
        failed.is_err()
    });
    let seen = seen.into_inner().unwrap();
    assert!(!failed || seen.len() >= 2, "{seen:?}");
    assert!(with(&line).is_empty(), "{:?}", with(&line));
    for home in seen.values() {
        assert!(!home.parent().unwrap().exists(), "{} is still there", home.display());
    }
    failed
}
