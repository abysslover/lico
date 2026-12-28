//! Finding Local LLM servers on this machine and on an ssh host: the search itself is `lico_far::llm`, the same code on both. This module answers `llm.discover` with it.

pub mod remote;

pub use lico_far::llm::{classify, http, net, run, BUDGET, MAX_PROBED};

use std::path::PathBuf;
use std::sync::OnceLock;

use serde_json::{Map, Value};

use lico_core::core::{Reply, Shared};

static PROC_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// A test gives the host a process table of its own (`--llm-proc-root`); a real run reads `/proc`.
pub fn set_proc_root(root: PathBuf) {
    let _ = PROC_ROOT.set(root);
}

/// The folder a test gave the host as its process table, if it did (a real run reads `/proc`).
pub(crate) fn set_root() -> Option<PathBuf> {
    PROC_ROOT.get().cloned()
}

pub fn proc_root() -> PathBuf {
    PROC_ROOT.get().cloned().unwrap_or_else(|| PathBuf::from("/proc"))
}

/// `llm.discover`: the endpoints of this machine.
pub fn discover(shared: &Shared, request: &Map<String, Value>) -> Reply {
    let all_users = request.get("all_users").and_then(Value::as_bool).unwrap_or(false);
    if let Some(host) = request.get("ssh_host").and_then(Value::as_str) {
        return remote::discover(shared, host, all_users);
    }
    Ok(lico_core::session::obj(run(&proc_root(), all_users, BUDGET)))
}
