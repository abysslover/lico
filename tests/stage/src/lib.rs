//! The stage the tests of the real program play on (M33-P42): a private folder, the built `lico` as a host in it, a client of its socket, its durable log, and the stand-ins of the three programs.
//!
//! What a test starts is stopped when its value is dropped, also when the test fails. Nothing here looks at the person's own home, settings, sign-ins or memory.

mod conn;
mod display;
mod host;
pub mod menus;
mod place;
pub mod proc;
mod programs;
pub mod protocol;
mod record;
mod session_bus;
mod silent_mount;
mod window;

pub use conn::{Conn, Ends};
pub use display::{Display, Shot, LIGHT};
pub use host::{host, Host, Start};
pub use place::{build, repo, short_base, Folder};
pub use programs::{argv, calls, claude_args, folders_of, new_session, received, said_by_the_person, sent, texts_of, Programs};
pub use proc::Proc;
pub use record::{echoes, lines, records, registered};
pub use session_bus::{InputMethod, Keyring, Keys};
pub use silent_mount::SilentMount;
pub use window::{centre, Desk, Ground, Window, TEXT_X};

use std::time::{Duration, Instant};

/// Asks `check` again and again until it has an answer; panics after `upto`.
#[track_caller]
pub fn wait_upto<T>(upto: Duration, mut check: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + upto;
    let mut pause = Duration::from_millis(5);
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(Instant::now() < end, "the condition was not reached in {upto:?}");
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(50));
    }
}

#[track_caller]
pub fn wait_for<T>(check: impl FnMut() -> Option<T>) -> T {
    wait_upto(Duration::from_secs(20), check)
}

/// As `wait_for`, for a condition that only holds or does not.
#[track_caller]
pub fn wait_until(mut check: impl FnMut() -> bool) {
    wait_for(|| check().then_some(()))
}
