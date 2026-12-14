//! Thin hostd adapter over `lico_screen::vdisplay`.

use crate::core::{self, Reply, Shared};
use crate::memory::Figure;
use crate::session::State;

pub use lico_screen::vdisplay::{ensure_for_session, stop, stop_all, sweep_idle};

fn check_running(shared: &Shared, session: &str) -> Result<(), &'static str> {
    let found = core::find(shared, session).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    if s.purged {
        Err("unknown_session")
    } else if s.state == State::Exited {
        Err("session_exited")
    } else if s.state == State::Disconnected {
        Err("session_disconnected")
    } else {
        Ok(())
    }
}

fn check_exists(shared: &Shared, session: &str) -> Result<(), &'static str> {
    let found = core::find(shared, session).ok_or("unknown_session")?;
    if found.lock().unwrap().purged {
        return Err("unknown_session");
    }
    Ok(())
}

pub fn ensure(shared: &Shared, session: &str) -> Reply {
    lico_screen::vdisplay::ensure_checked(session, |id| check_running(shared, id))
}

pub fn info(session: &str) -> Option<(String, Figure)> {
    lico_screen::vdisplay::info(session).map(|(disp, m)| {
        (
            disp,
            Figure {
                private_kb: m.private_kb,
                rss_kb: m.rss_kb,
                max_rss_kb: m.max_rss_kb,
                processes: m.processes,
            },
        )
    })
}

pub fn status_op(shared: &Shared, session: &str) -> Reply {
    lico_screen::vdisplay::status_checked(session, |id| check_exists(shared, id))
}

pub fn stop_op(shared: &Shared, session: &str) -> Reply {
    lico_screen::vdisplay::stop_checked(session, |id| check_exists(shared, id))
}

pub fn cli(args: &[String], socket: &str) -> ! {
    lico_screen::vdisplay::cli_with(args, socket, crate::client::call_once, crate::client::expect_ok_pub)
}
