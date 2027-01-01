//! Whether an account is signed in (`M25-P23`, D7): asked of the provider's own program in the account's own home, remembered for a while, never read from a login file.
//!
//! MEASURED (2026-11-27, Claude 2.1.332, an empty private home): `claude auth status` prints one JSON object whose `loggedIn` says it (`false` here, `authMethod` `none`, exit 0 either way),
//! and Codex's `login status` ends with a success exit when the account is signed in. For another provider nothing is known (`null`). The answer that does not come within five seconds, or
//! that cannot be read, is no answer: the state stays as it was, because an unknown state is not a signed-out one.
//!
//! The state lives here, in a table of the process (not in `Shared`), kept for five minutes when known and one minute when not. A turn that fails because of the login sets it `false` at
//! once, a good turn sets it `true`, a sign-in that ends well sets it `true` and clears the issue of every session of the account. An ask that began before such a change never undoes it
//! (the epoch of the entry moves with every change).

use lico_os::Bare as _;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::core::{spawn_provider_process, Shared};

const KNOWN_FOR: Duration = Duration::from_secs(300);
const UNKNOWN_FOR: Duration = Duration::from_secs(60);

/// The words after the program (and after `auth` for Claude, which `login.rs` adds) that ask a provider whether the account is signed in; none for a provider with no such command known.
pub fn status_words(provider: &str) -> Option<&'static [&'static str]> {
    match provider {
        "claude" => Some(&["status"]),
        "codex" => Some(&["login", "status"]),
        _ => None,
    }
}

/// What the program's answer says: Codex by its exit, Claude by the `loggedIn` of its JSON (a notice before or after the object is tolerated). Anything else is no answer.
pub fn reading(provider: &str, exit_ok: bool, output: &str) -> Option<bool> {
    match provider {
        "codex" => Some(exit_ok),
        "claude" => {
            let text = output.trim();
            let object = serde_json::from_str::<Value>(text).ok().or_else(|| serde_json::from_str::<Value>(text.get(text.find('{')?..=text.rfind('}')?)?).ok())?;
            object.get("loggedIn")?.as_bool()
        }
        _ => None,
    }
}

struct Entry {
    value: Option<bool>,
    asked: Option<Instant>,
    asking: bool,
    epoch: u64,
}

fn table() -> &'static Mutex<HashMap<String, Entry>> {
    static TABLE: OnceLock<Mutex<HashMap<String, Entry>>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Whether an entry should be asked again: never asked, or asked longer ago than its answer is kept (five minutes for a known state, one minute for an unknown one).
fn due(entry: Option<&Entry>, now: Instant) -> bool {
    match entry {
        None => true,
        Some(e) if e.asking => false,
        Some(e) => e.asked.map_or(true, |at| now.duration_since(at) >= if e.value.is_some() { KNOWN_FOR } else { UNKNOWN_FOR }),
    }
}

/// The state as it is remembered: `Some(true)` signed in, `Some(false)` signed out, `None` not known.
pub fn known(account: &str) -> Option<bool> {
    table().lock().unwrap().get(account).and_then(|e| e.value)
}

/// The state is changed by what happened (a failed turn, a good turn, a sign-in): it is kept as the freshest answer, and an ask in flight can no longer undo it.
pub fn set(account: &str, value: Option<bool>) {
    let mut t = table().lock().unwrap();
    let e = t.entry(account.to_string()).or_insert(Entry { value: None, asked: None, asking: false, epoch: 0 });
    e.value = value;
    e.asked = Some(Instant::now());
    e.epoch += 1;
}

/// A turn failed because of the login (`authentication_failed`): the account is signed out as far as Lico can tell, whatever was known. Other issues say nothing about the login.
pub fn issue_seen(account: Option<&str>, issue: &str) {
    if let (Some(account), "authentication_failed") = (account, issue) {
        set(account, Some(false));
    }
}

/// A turn ended well: the account is signed in.
pub fn turn_worked(account: Option<&str>) {
    if let Some(account) = account {
        set(account, Some(true));
    }
}

fn begin(account: &str) -> u64 {
    let mut t = table().lock().unwrap();
    let e = t.entry(account.to_string()).or_insert(Entry { value: None, asked: None, asking: false, epoch: 0 });
    e.asking = true;
    e.epoch
}

fn finish(account: &str, epoch: u64, answer: Option<bool>) {
    let mut t = table().lock().unwrap();
    if let Some(e) = t.get_mut(account) {
        e.asking = false;
        e.asked = Some(Instant::now());
        if let (Some(value), true) = (answer, e.epoch == epoch) {
            e.value = Some(value);
        }
    }
}

/// The program of the sign-in of `agy` (`M25-P11`): the one the host was told with `--agy`, which is also the program of its sessions. Set once when the host starts.
static AGY: Mutex<Option<PathBuf>> = Mutex::new(None);

pub(crate) fn set_agy_program(program: PathBuf) {
    *AGY.lock().unwrap() = Some(program);
}

pub(crate) fn agy_program() -> PathBuf {
    AGY.lock().unwrap().clone().unwrap_or_else(|| PathBuf::from("agy"))
}

/// The login command line: the provider's own, or the test double given with `--login-bin`.
pub(crate) fn command_of(shared: &Shared, provider: &str, words: &[&str]) -> Command {
    let mut command = if let Some(bin) = &shared.cfg.login_bin {
        let mut c = Command::new(lico_os::resolve_program(bin));
        c.args(&shared.cfg.login_args);
        c
    } else if provider == "claude" {
        Command::new(lico_os::resolve_program(&shared.cfg.claude))
    } else if provider == "agy" {
        Command::new(lico_os::resolve_program(&agy_program()))
    } else {
        Command::new(lico_os::resolve_program(&shared.cfg.codex))
    };
    if shared.cfg.login_bin.is_none() && provider == "claude" {
        command.arg("auth");
    }
    command.args(words);
    command
}

/// The private environment of a login: the account's directories and nothing else of the host's (no display, so the browser is the person's to open).
pub(crate) fn private_environment(command: &mut Command, shared: &Shared, account: &str) -> Result<(), &'static str> {
    let (provider, homes) = {
        let accounts = crate::accounts::of(shared).lock().unwrap();
        let provider = accounts.get(account).ok_or("unknown_account")?.provider.clone();
        let homes = accounts.homes(account).ok_or("unknown_account")?;
        (provider, homes)
    };
    // BROWSER names a harmless command: the provider's own attempt to open the address then does nothing and the window is the only opener (one tab)
    command.env_bare().env_home(&homes.home).env(homes.variable, &homes.provider_home).env("NO_COLOR", "1").env("BROWSER", if cfg!(windows) { "NUL" } else { "/usr/bin/true" });
    if provider == "agy" {
        // Keep isolated account OAuth tokens strictly in the account's private home, never the host OS keyring.
        command.env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1");
    }
    for key in ["PATH", "LANG"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.current_dir(&homes.home);
    Ok(())
}

/// Ask the provider's own program whether the account is signed in, in the account's own home (on its ssh host for a remote account): at most five seconds, no more than 16 KiB of its
/// answer read, `None` when it is not asked for, does not answer in time or says something that cannot be read (`reading`).
fn ask_signed_in(shared: &Shared, account: &str) -> Option<bool> {
    let (provider, ssh_host) = {
        let accounts = crate::accounts::of(shared).lock().unwrap();
        let a = accounts.get(account)?;
        (a.provider.clone(), a.ssh_host.clone())
    };
    let words = status_words(&provider)?;
    let mut command = if let Some(host) = &ssh_host {
        crate::ssh_remote::remote_login_command(shared, host, account, &provider, words, &crate::ssh_port::RemoteHostPort).ok()?
    } else {
        let mut c = command_of(shared, &provider, words);
        private_environment(&mut c, shared, account).ok()?;
        c
    };
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = spawn_provider_process(command).ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = std::io::Read::read_to_end(&mut std::io::Read::take(&mut stdout, 16 * 1024), &mut text);
        let _ = tx.send(String::from_utf8_lossy(&text).to_string());
    });
    let began = Instant::now();
    loop {
        if let Some(status) = child.try_wait().ok()? {
            let output = rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
            return reading(&provider, status.success(), &output);
        }
        if began.elapsed() > Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Ask the program now (at most five seconds) and remember the answer; the answer is returned, `None` when there was none.
pub fn ask_now(shared: &Arc<Shared>, account: &str) -> Option<bool> {
    let epoch = begin(account);
    let answer = ask_signed_in(shared, account);
    finish(account, epoch, answer);
    answer
}

static ON_SIGNED_IN: OnceLock<fn(&Arc<Shared>, &str, Option<String>)> = OnceLock::new();

/// Registers a post-sign-in callback (e.g. background quota pre-warm) from the host root without creating a module cycle.
pub fn register_signed_in_hook(f: fn(&Arc<Shared>, &str, Option<String>)) {
    let _ = ON_SIGNED_IN.set(f);
}

/// Ask in the background, unless an ask is already running for this account.
pub fn refresh(shared: &Arc<Shared>, account: &str) {
    if table().lock().unwrap().get(account).map_or(false, |e| e.asking) {
        return;
    }
    let (shared, account) = (shared.clone(), account.to_string());
    std::thread::spawn(move || {
        if ask_now(&shared, &account) == Some(true) {
            let local_codex = crate::accounts::of(&shared)
                .lock()
                .unwrap()
                .get(&account)
                .is_some_and(|a| a.provider == "codex" && a.ssh_host.is_none());
            if local_codex {
                if let Some(hook) = ON_SIGNED_IN.get() {
                    hook(&shared, "codex", Some(account));
                }
            }
        }
    });
}

/// Ask in the background when the remembered answer is old enough (the list of accounts calls this: it never waits for the program).
pub fn refresh_if_stale(shared: &Arc<Shared>, account: &str) {
    let stale = due(table().lock().unwrap().get(account), Instant::now());
    if stale && !is_remote(shared, account) {
        refresh(shared, account);
    }
}

/// An account on another machine. It is never asked in the background: that would reach a host nobody asked for (the window opens a host's list with no ssh call at all until the person
/// chooses that host). Its state is what a failed turn or a sign-in said, or what `account.login.status` with `check` asked for.
fn is_remote(shared: &Arc<Shared>, account: &str) -> bool {
    crate::accounts::of(shared).lock().unwrap().get(account).map_or(false, |a| a.ssh_host.as_deref().map_or(false, |h| !h.is_empty()))
}

/// Ask for every account once, in the background, when the host starts.
pub fn refresh_all(shared: &Arc<Shared>) {
    let entries = crate::accounts::of(shared).lock().unwrap().entries();
    for id in at_start(&entries) {
        refresh(shared, &id);
    }
}

/// The accounts asked when the host starts: every one that is on this machine (`entries` are the rows of `account.list`).
fn at_start(entries: &[Value]) -> Vec<String> {
    entries.iter().filter(|e| e["ssh_host"].as_str().map_or(true, str::is_empty)).filter_map(|e| e["account"].as_str().map(str::to_string)).collect()
}

/// A sign-in of the account ended well: it is signed in, the issue of every session of the account is gone (their next input goes through), and the program is asked once more to confirm.
pub fn signed_in_now(shared: &Arc<Shared>, account: &str) {
    set(account, Some(true));
    let sessions: Vec<Arc<Mutex<crate::session::Session>>> = shared.sessions.read().unwrap().clone();
    for session in sessions {
        let mut s = session.lock().unwrap();
        if s.account.as_deref() == Some(account) {
            s.account_issue = None;
        }
    }
    let local_provider = crate::accounts::of(shared)
        .lock()
        .unwrap()
        .get(account)
        .filter(|a| a.ssh_host.is_none())
        .map(|a| a.provider.clone());
    if let Some(provider) = local_provider {
        if let Some(hook) = ON_SIGNED_IN.get() {
            hook(shared, &provider, Some(account.to_string()));
        }
    }
    refresh(shared, account);
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/signin/tests.rs"]
mod tests;
