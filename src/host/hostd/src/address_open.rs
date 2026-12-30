//! `address.open`: a web address in the person's own browser (`M33-P27`). A session has no display of the person on purpose, so a command-line tool it runs cannot open the page
//! of its sign-in. The host has the display: this one operation hands an address, and nothing else, to the program the system has for it (`xdg-open`; `LICO_OPEN_CMD` instead when it
//! is set). It reads nothing back, presses nothing and gives the session no display. `lico browser own URL` and the tool `pane` (`open`, `kind` `own`) come here; the HTTP door does not.

use serde_json::{json, Map, Value};
use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lico_driver::{Opaque, Ops};

const NAMES: [&str; 1] = ["address.open"];
/// The longest address: a sign-in carries its scopes and its way back in it.
const MAX_ADDRESS: usize = 8 * 1024;
/// How many pages may come up on the person's screen in one minute.
const A_MINUTE: usize = 10;
/// A program that ends with an error this soon has not opened the page; one that runs on is the browser itself.
const REFUSED_WITHIN: Duration = Duration::from_secs(4);

struct Addresses(Mutex<Vec<Instant>>);

/// Whether `address` is one for a browser: `http` or `https`, a host after it, and only signs an address is written with (so it is no option of a program and no second line).
pub(crate) fn is_web(address: &str) -> bool {
    let rest = ["https://", "http://"].iter().find_map(|scheme| address.get(..scheme.len()).filter(|s| s.eq_ignore_ascii_case(scheme)).map(|_| &address[scheme.len()..]));
    address.len() <= MAX_ADDRESS && address.bytes().all(|b| b.is_ascii_graphic()) && rest.is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '['))
}

/// The site of an address, for the host's log: the query of a sign-in stays out of it.
fn site(address: &str) -> &str {
    let rest = address.split_once("://").map_or("", |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    authority.rsplit('@').next().unwrap_or("")
}

/// Starts `program` with the address and waits a little for a refusal.
fn hand_to(program: &OsString, address: &str, patience: Duration) -> Result<(), &'static str> {
    use lico_os::unix::process::CommandExt;
    // a group of its own: a browser that this starts is the person's and does not end with the host
    let mut child = Command::new(program).arg(address).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().map_err(|_| "option_unavailable")?;
    let (tell, told) = sync_channel(1);
    std::thread::spawn(move || {
        let _ = tell.try_send(child.wait().is_ok_and(|status| status.success()));
    });
    match told.recv_timeout(patience) {
        Ok(true) | Err(RecvTimeoutError::Timeout) => Ok(()),
        _ => Err("option_unavailable"),
    }
}

impl Addresses {
    /// One more page now, unless the minute is full.
    fn take(&self, now: Instant) -> Result<(), &'static str> {
        let mut opened = self.0.lock().unwrap_or_else(|p| p.into_inner());
        opened.retain(|at| now.saturating_duration_since(*at) < Duration::from_secs(60));
        if opened.len() >= A_MINUTE {
            return Err("busy");
        }
        opened.push(now);
        Ok(())
    }

    fn open(&self, address: &str) -> Result<Map<String, Value>, &'static str> {
        let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        let program = match set("LICO_OPEN_CMD") {
            Some(own) => Some(own),
            None if set("LICO_NO_AUTO_OPEN").is_some() => return Err("no_display"),
            None if cfg!(windows) => None,
            None if set("DISPLAY").or_else(|| set("WAYLAND_DISPLAY")).is_none() => return Err("no_display"),
            None => Some("xdg-open".into()),
        };
        self.take(Instant::now())?;
        let done = match program {
            Some(program) => hand_to(&program, address, REFUSED_WITHIN),
            None => {
                #[cfg(windows)]
                { lico_os::sys::open_url(address) }
                #[cfg(not(windows))]
                { Err("no_display") }
            }
        };
        eprintln!("lico-host: audit address.open site={} {}", site(address), done.err().unwrap_or("opened"));
        done.map(|()| json!({"opened": true}).as_object().cloned().unwrap_or_default())
    }
}

impl Ops for Addresses {
    fn names(&self) -> &'static [&'static str] {
        &NAMES
    }

    fn valid(&self, _op: &str, request: &Map<String, Value>) -> bool {
        request.keys().all(|key| ["op", "v", "id", "url"].contains(&key.as_str())) && request.get("url").and_then(Value::as_str).is_some_and(is_web)
    }

    fn call(&self, _shared: &Opaque, _op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        self.open(request.get("url").and_then(Value::as_str).ok_or("bad_request")?)
    }

    fn stop(&self) {}
}

pub fn register() {
    lico_driver::register_ops(Arc::new(Addresses(Mutex::new(Vec::new()))));
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/address_open_tests.rs"]
mod tests;
