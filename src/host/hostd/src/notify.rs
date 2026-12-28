//! Desktop notifications for background sessions (M02-P06, S02; NT-02, SF-02, SF-03).
//!
//! Uses `notify-send` only when it exists on `PATH` (or `LICO_NOTIFY_BIN` in tests) with zero new dependency.
//! Controlled by `notifications` in `settings.json` (default `true`).
//! A click on the notice opens that session (M31-P07x): `notify-send` stays until the notice is clicked or gone, the click is told to the windows in their `status` reply (`opened`), and when no window
//! shows the session within a moment one is started on it.
//! Carries only the sanitized session label (`'name' finished` or `'name' needs approval`) — never transcript lines, approval prompt commands, or credentials.

use lico_os::Bare as _;
use std::ffi::OsString;
use std::path::Path;
use std::io::Read;
use lico_os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::host_settings::{agent_talk_allowed, notifications_enabled, settings_path, update_settings, Patch};
use crate::core::Shared;

const LABEL_CHARS: usize = 40;
/// How long a notice is waited for, and how many are at once: the oldest is let go when there are more (it stays on the desktop, a click on it does nothing).
const NOTICE_LIFE: Duration = Duration::from_secs(30 * 60);
const NOTICES: u64 = 8;
/// How long the windows have to show the session of a clicked notice (they ask the host once a second) before one is started.
const WINDOW_WAIT: Duration = Duration::from_secs(4);

static NEWEST: AtomicU64 = AtomicU64::new(0);
/// The last notice that was clicked: a window opens it once.
static OPENED: Mutex<Option<Click>> = Mutex::new(None);
/// When a window was last started for a click, and how long it has to come up: it opens the newest click itself.
static STARTED: Mutex<Option<Instant>> = Mutex::new(None);
const START_TIME: Duration = Duration::from_secs(10);

struct Click {
    session: String,
    at: u64,              // unix ms
    view: Option<String>, // the view of the window that showed it; none: not shown yet
}

/// The running host and its socket, for a click that comes long after the notice was sent.
static HOST: OnceLock<(Weak<Shared>, String)> = OnceLock::new();

/// Called once when the host starts.
pub fn register(shared: &Arc<Shared>, socket: &str) {
    let _ = HOST.set((Arc::downgrade(shared), socket.to_string()));
}

/// The host itself, for work that begins at the end of a turn and has a thread of its own; none in a test of a part.
pub fn host() -> Option<Arc<Shared>> {
    HOST.get()?.0.upgrade()
}

/// The last clicked notice for the `status` reply, with the view of the one window that is to open it: the newest, until one has shown it. No view: no window shows a session, any may open it.
pub fn opened(shared: &Shared) -> Option<Value> {
    let clicked = OPENED.lock().unwrap();
    let click = clicked.as_ref()?;
    let mut said = json!({"session": click.session, "at": click.at});
    if let Some(view) = click.view.clone().or_else(|| newest_view(shared, None)) {
        said["view"] = json!(view);
    }
    Some(said)
}

/// The view of the window that attached last, of those that show `session` when one is named.
fn newest_view(shared: &Shared, session: Option<&str>) -> Option<String> {
    let views = shared.views.lock().unwrap();
    let of_windows = views.iter().filter(|(_, v)| session.is_none_or(|wanted| v.session == wanted)).filter_map(|(id, v)| Some((v.gui_seq?, id)));
    of_windows.max().map(|(_, id)| id.clone())
}

/// True when any connected `lico gui` window is currently viewing `session_id`.
pub fn has_gui_view(shared: &Shared, session_id: &str) -> bool {
    shared.views.lock().unwrap().values().any(|v| v.gui_seq.is_some() && v.session == session_id)
}

/// Called after dropping the session lock when a running session's turn finishes.
pub fn on_turn_finished(shared: &Shared, session_id: &str, name: Option<&str>, cwd: Option<&str>) {
    let seen = has_gui_view(shared, session_id); // (as it was when the turn ended, not after the hooks)
    crate::hooks::turn_over(shared, session_id);
    if !seen {
        fire(shared, session_id, name, cwd, "finished");
    }
}

/// Whether the talk between sessions (`send` and `history`) goes through with no question to the person: the setting `agent_talk`, read at each call (M31-P07j).
pub fn talk_allowed(shared: &Shared) -> bool {
    agent_talk_allowed(&settings_path(&shared.cfg.handoff_dir))
}

/// Has the person asked about every call of an agent, as before `M31-P07x` (the setting `agent_talk` switched off).
#[cfg(test)]
pub(crate) fn ask_the_person(shared: &Shared) {
    update_settings(&shared.cfg.handoff_dir, Patch { agent_talk: Some(false), ..Patch::default() }).unwrap();
}

/// Called after dropping the session lock when a session adds a pending approval.
pub fn on_approval_needed(shared: &Shared, session_id: &str, name: Option<&str>, cwd: Option<&str>) {
    if !has_gui_view(shared, session_id) {
        fire(shared, session_id, name, cwd, "needs approval");
    }
}

/// A session asked the person a question with the tool `decision` (M31-P07m).
pub fn on_question(shared: &Shared, session_id: &str, name: Option<&str>, cwd: Option<&str>) {
    if !has_gui_view(shared, session_id) {
        fire(shared, session_id, name, cwd, "asks you a question");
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

fn fire(shared: &Shared, session_id: &str, name: Option<&str>, cwd: Option<&str>, event: &'static str) {
    let Some(bin) = notify_bin() else { return };
    let session = session_id.to_string();
    fire_with(&shared.cfg.handoff_dir, bin, session_id, name, cwd, event, move || {
        if let Some((host, socket)) = HOST.get() {
            if let Some(shared) = host.upgrade() {
                open(&shared, socket, &session);
            }
        }
    });
}

fn fire_with(handoff_dir: &Path, bin: OsString, session_id: &str, name: Option<&str>, cwd: Option<&str>, event: &'static str, clicked: impl FnOnce() + Send + 'static) {
    if !notifications_enabled(&settings_path(handoff_dir)) {
        return;
    }
    let body = format_body(session_id, name, cwd, event);
    std::thread::spawn(move || {
        if show(&bin, &body) {
            clicked();
        }
    });
}

/// The person clicked the notice of `session`: the windows are told, and one is started when there is none.
fn open(shared: &Shared, socket: &str, session: &str) {
    if crate::core::find(shared, session).is_none() {
        return; // it was deleted since
    }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    *OPENED.lock().unwrap() = Some(Click { session: session.to_string(), at, view: None });
    let until = Instant::now() + WINDOW_WAIT;
    while Instant::now() < until {
        let shown = newest_view(shared, Some(session));
        let mut clicked = OPENED.lock().unwrap();
        let Some(click) = clicked.as_mut().filter(|c| c.at == at && c.session == session) else { return }; // another notice was clicked since: that one counts
        if shown.is_some() {
            click.view = shown;
            return;
        }
        drop(clicked);
        std::thread::sleep(Duration::from_millis(100));
    }
    if newest_view(shared, None).is_some() {
        return; // a window is there and is busy: it opens the session when it asks next
    }
    let patch = Patch { last_view: Some("session"), last_session: Some(session), ..Patch::default() };
    {
        let mut started = STARTED.lock().unwrap();
        if started.is_some_and(|when| when.elapsed() < START_TIME) || update_settings(&shared.cfg.handoff_dir, patch).is_err() {
            return;
        }
        *started = Some(Instant::now());
    }
    let mut window = Command::new(&shared.cfg.job_bin);
    window.args(window_args(socket, std::env::var("XDG_RUNTIME_DIR").ok().as_deref())).process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Ok(mut child) = window.spawn() {
        let _ = child.wait(); // (this thread is only for it)
    }
}

/// How a window is started: as the person does it, so that it finds the next host by itself; with the socket only when that is not the usual one.
fn window_args<'a>(socket: &'a str, runtime: Option<&str>) -> Vec<&'a str> {
    if runtime.is_some_and(|dir| Path::new(dir).join("lico/host.sock") == Path::new(socket)) { vec!["gui"] } else { vec!["gui", "--socket", socket] }
}

/// Shows the notice and waits for what becomes of it: true when it was clicked. A `notify-send` that knows no actions shows it as before.
fn show(bin: &OsString, body: &str) -> bool {
    let number = NEWEST.fetch_add(1, Ordering::Relaxed) + 1;
    match run_once(bin, &["--action=default=Open", "--app-name=Lico", "Lico", body], number) {
        Some((true, said)) => said.trim() == "default",
        Some((false, _)) => {
            run_once(bin, &["--app-name=Lico", "Lico", body], number);
            false
        }
        None => false,
    }
}

/// Runs the program to its end: whether it ended well and what it printed; none when it is not there or was let go.
fn run_once(bin: &OsString, args: &[&str], number: u64) -> Option<(bool, String)> {
    let mut cmd = Command::new(bin);
    cmd.args(args).env_bare().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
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
                Err(_) => return None, // `notify-send` is optional: missing binary is silently ignored
            }
        }
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut said = String::new();
                let _ = child.stdout.take().map(|out| out.take(64).read_to_string(&mut said));
                return Some((status.success(), said));
            }
            Ok(None) if started.elapsed() < NOTICE_LIFE && NEWEST.load(Ordering::Relaxed) < number + NOTICES => {
                std::thread::sleep(Duration::from_millis(if started.elapsed() < Duration::from_secs(2) { 10 } else { 200 }));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_a_notice_starts_is_one_that_follows_the_host() {
        assert_eq!(window_args("/run/user/1/lico/host.sock", Some("/run/user/1")), ["gui"]);
        assert_eq!(window_args("/tmp/x/host.sock", Some("/run/user/1")), ["gui", "--socket", "/tmp/x/host.sock"]);
        assert_eq!(window_args("/tmp/x/host.sock", None), ["gui", "--socket", "/tmp/x/host.sock"]);
    }

    #[test]
    fn notification_body_uses_only_sanitized_label_and_missing_or_disabled_helper_is_clean() {
        let body = format_body("s1234567890", Some("api\nsecret"), Some("/work/api"), "finished");
        assert_eq!(body, "'api secret' finished");
        assert!(!body.contains("s1234567890"));

        // Missing helper binary: returns cleanly without panicking or leaving children.
        assert!(!show(&OsString::from("/nonexistent/lico_no_such_notify_send"), "'api' finished"));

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
        lico_testkit::stand_in(&bin, &format!("#!/bin/sh\necho \"$*\" >> '{}'\n", out.display()));

        assert!(notifications_enabled(&settings_path(&handoff)), "notifications default to on");
        assert!(!show(&OsString::from(&bin), "'docs' needs approval"), "it went away and was not clicked");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "--action=default=Open --app-name=Lico Lico 'docs' needs approval\n");

        let clicked = dir.join("clicked.sh");
        lico_testkit::stand_in(&clicked, "#!/bin/sh\necho default\n");
        assert!(show(&OsString::from(&clicked), "'docs' finished"));
        // one that knows no actions shows the notice as before, and nothing is taken for a click
        let (old, plain) = (dir.join("old.sh"), dir.join("plain.txt"));
        lico_testkit::stand_in(&old, &format!("#!/bin/sh\ncase \"$1\" in --action*) echo default; exit 1;; esac\necho \"$*\" >> '{}'\necho default\n", plain.display()));
        assert!(!show(&OsString::from(&old), "'docs' finished"));
        assert_eq!(std::fs::read_to_string(&plain).unwrap(), "--app-name=Lico Lico 'docs' finished\n");
        // the oldest is let go when there are too many
        let stays = dir.join("stays.sh");
        lico_testkit::stand_in(&stays, "#!/bin/sh\nexec sleep 60\n");
        let first = NEWEST.fetch_add(1, Ordering::Relaxed) + 1;
        let waits = std::thread::spawn({ let stays = OsString::from(&stays); move || run_once(&stays, &[], first) });
        NEWEST.fetch_add(NOTICES, Ordering::Relaxed);
        assert_eq!(waits.join().unwrap(), None);

        crate::host_settings::set_settings(&handoff, None, Some(false)).unwrap();
        assert!(!notifications_enabled(&settings_path(&handoff)));
        fire_with(&handoff, OsString::from(&bin), "s1111111", Some("docs"), None, "finished", || {});
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(std::fs::read_to_string(&out).unwrap().lines().count(), 1, "nothing fired while disabled");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
