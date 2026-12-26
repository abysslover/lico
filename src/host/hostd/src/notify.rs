//! Desktop notifications for background sessions (M02-P06, S02; NT-02, SF-02, SF-03).
//!
//! Uses `notify-send` only when it exists on `PATH` (or `LICO_NOTIFY_BIN` in tests) with zero new dependency.
//! Controlled by `notifications` in `settings.json` (default `true`).
//! Carries only the sanitized session label (`'name' finished` or `'name' needs approval`) — never transcript lines, approval prompt commands, or credentials.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::host_settings::{agent_talk_allowed, notifications_enabled, settings_path};
use crate::core::Shared;

const LABEL_CHARS: usize = 40;
const NOTIFY_WAIT: Duration = Duration::from_secs(3);

/// True when any connected `lico gui` window is currently viewing `session_id`.
pub fn has_gui_view(shared: &Shared, session_id: &str) -> bool {
    shared.views.lock().unwrap().values().any(|v| v.gui_seq.is_some() && v.session == session_id)
}

/// Called after dropping the session lock when a running session's turn finishes.
pub fn on_turn_finished(shared: &Shared, session_id: &str, name: Option<&str>, cwd: Option<&str>) {
    if !has_gui_view(shared, session_id) {
        fire(&shared.cfg.handoff_dir, session_id, name, cwd, "finished");
    }
}

/// Whether the talk between sessions (`send` and `history`) goes through with no question to the person: the setting `agent_talk`, read at each call (M31-P07j).
pub fn talk_allowed(shared: &Shared) -> bool {
    agent_talk_allowed(&settings_path(&shared.cfg.handoff_dir))
}

/// Called after dropping the session lock when a session adds a pending approval.
pub fn on_approval_needed(shared: &Shared, session_id: &str, name: Option<&str>, cwd: Option<&str>) {
    if !has_gui_view(shared, session_id) {
        fire(&shared.cfg.handoff_dir, session_id, name, cwd, "needs approval");
    }
}

/// A session asked the person a question with the tool `decision` (M31-P07m).
pub fn on_question(shared: &Shared, session_id: &str, name: Option<&str>, cwd: Option<&str>) {
    if !has_gui_view(shared, session_id) {
        fire(&shared.cfg.handoff_dir, session_id, name, cwd, "asks you a question");
    }
}

pub fn format_body(session_id: &str, name: Option<&str>, cwd: Option<&str>, event: &str) -> String {
    let raw = crate::transfer_words::label(session_id, name, cwd);
    let label: String = raw
        .chars()
        .filter(|c| !lico_util::shape::dropped(*c as u32))
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(LABEL_CHARS)
        .collect();
    format!("'{label}' {event}")
}

fn notify_bin_from(override_bin: Option<OsString>, dbus_addr: Option<OsString>) -> Option<OsString> {
    if let Some(v) = override_bin {
        return (!v.is_empty()).then_some(v);
    }
    dbus_addr.filter(|v| !v.is_empty())?;
    Some(OsString::from("notify-send"))
}

fn notify_bin() -> Option<OsString> {
    let override_bin = std::env::var_os("LICO_NOTIFY_BIN");
    if cfg!(test) && override_bin.is_none() {
        return None; // Rust unit tests (`cargo test`) never touch the developer's desktop notification daemon
    }
    notify_bin_from(override_bin, std::env::var_os("DBUS_SESSION_BUS_ADDRESS"))
}

pub fn fire(handoff_dir: &Path, session_id: &str, name: Option<&str>, cwd: Option<&str>, event: &'static str) {
    let Some(bin) = notify_bin() else { return };
    fire_with(handoff_dir, bin, session_id, name, cwd, event);
}

fn fire_with(handoff_dir: &Path, bin: OsString, session_id: &str, name: Option<&str>, cwd: Option<&str>, event: &'static str) {
    if !notifications_enabled(&settings_path(handoff_dir)) {
        return;
    }
    let body = format_body(session_id, name, cwd, event);
    std::thread::spawn(move || {
        run_once(&bin, &body);
    });
}

fn run_once(bin: &OsString, body: &str) {
    let mut cmd = Command::new(bin);
    cmd.args(["--app-name=Lico", "Lico", body]).env_clear().stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    for key in ["PATH", "LANG", "DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"] {
        if let Some(val) = std::env::var_os(key) {
            cmd.env(key, val);
        }
    }
    let mut child = {
        let mut attempt = 0;
        loop {
            match cmd.spawn() {
                Ok(child) => break child,
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 20 => {
                    attempt += 1;
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return, // `notify-send` is optional: missing binary is silently ignored
            }
        }
    };
    let deadline = Instant::now() + NOTIFY_WAIT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_body_uses_only_sanitized_label_and_missing_or_disabled_helper_is_clean() {
        let body = format_body("s1234567890", Some("api\nsecret"), Some("/work/api"), "finished");
        assert_eq!(body, "'api secret' finished");
        assert!(!body.contains("s1234567890"));

        // Missing helper binary: returns cleanly without panicking or leaving children.
        run_once(&OsString::from("/nonexistent/lico_no_such_notify_send"), "'api' finished");

        // Without DBUS_SESSION_BUS_ADDRESS (e.g. headless Xvfb), default notify-send is skipped so GLib never autolaunches dbus-daemon.
        assert_eq!(notify_bin_from(None, None), None);
        assert_eq!(notify_bin_from(None, Some(OsString::new())), None);
        assert_eq!(notify_bin_from(None, Some(OsString::from("unix:path=/run/user/1000/bus"))), Some(OsString::from("notify-send")));
        assert_eq!(notify_bin_from(Some(OsString::new()), Some(OsString::from("unix:path=/run/user/1000/bus"))), None);
        assert_eq!(notify_bin_from(Some(OsString::from("/bin/true")), None), Some(OsString::from("/bin/true")));

        // Enabled vs disabled in settings.json with a tiny shell double.
        let dir = std::env::temp_dir().join(format!("lico_notify_{}", lico_util::random::random_hex(6)));
        let handoff = dir.join("handoff");
        std::fs::create_dir_all(&handoff).unwrap();
        let out = dir.join("calls.txt");
        let bin = dir.join("mock_notify.sh");
        lico_testkit::stand_in(&bin, &format!("#!/bin/sh\nprintf '%s|%s|%s\\n' \"$1\" \"$2\" \"$3\" >> '{}'\n", out.display()));

        assert!(notifications_enabled(&settings_path(&handoff)), "notifications default to on");
        run_once(&OsString::from(&bin), "'docs' needs approval");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "--app-name=Lico|Lico|'docs' needs approval\n");

        crate::host_settings::set_settings(&handoff, None, Some(false)).unwrap();
        assert!(!notifications_enabled(&settings_path(&handoff)));
        fire_with(&handoff, OsString::from(&bin), "s1111111", Some("docs"), None, "finished");
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(std::fs::read_to_string(&out).unwrap().lines().count(), 1, "nothing fired while disabled");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
