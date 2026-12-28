//! One builder of the state the host's tests share (M28-P08): the configuration of a test host in a private folder, and a `Shared` made from any configuration. Seven tests used to write the
//! 25 fields of `Config` and the 11 of `Shared` by hand; a test that needs another value (a program path, a retained count, a text switch) changes it in its own configuration and calls
//! `shared_with`, so a new field of either type is added in one place.

use crate::core::{Config, Shared};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

pub(crate) fn config(dir: &std::path::Path) -> Config {
    std::fs::create_dir_all(dir.join("log")).unwrap();
    std::fs::create_dir_all(dir.join("accounts")).unwrap();
    Config {
        login_bin: None, login_args: Vec::new(), login_timeout: 60, log_dir: dir.join("log"), agent: PathBuf::new(),
        retain: 500, window: 20, queue_bytes: 1 << 20, payload: 4096, max_sessions: 8, codex: PathBuf::new(), codex_args: Vec::new(),
        claude: PathBuf::new(), claude_args: Vec::new(), cred_bin: PathBuf::new(), cred_args: Vec::new(), job_bin: PathBuf::new(),
        cred_dir: dir.join("cred"), workspace_root: dir.join("work"), handoff_dir: dir.join("handoff"),
        accounts_dir: dir.join("accounts"), registry_dir: dir.join("registry"), ssh_bin: PathBuf::new(), ssh_config: None, text: true, realistic_text: false,
    }
}

/// A shared state of the host with the configuration a test gives it (the accounts are read from the configuration's accounts folder, as the host reads them at its start); the registries of
/// programs and parts are filled, as the host's tests always need them.
pub(crate) fn shared_with(cfg: Config) -> Shared {
    crate::seed_for_tests();
    let accounts = crate::accounts::Accounts::load(&cfg.accounts_dir).unwrap();
    Shared {
        cfg, sessions: RwLock::new(Vec::new()), views: Mutex::new(HashMap::new()), started: Instant::now(), pending_creates: AtomicUsize::new(0),
        accounts: crate::slot::Slot::with(Mutex::new(accounts)), logins: Default::default(), clip: Default::default(), calls: Default::default(), panes: Default::default(),
    }
}

/// The usual test host: the configuration of `config` in the folder `dir`.
pub(crate) fn shared(dir: &std::path::Path) -> Arc<Shared> {
    Arc::new(shared_with(config(dir)))
}

/// A shared state whose slots are all empty: what asks for the accounts makes them from the accounts folder of the configuration.
pub(crate) fn shared_with_empty_slots(dir: &std::path::Path) -> Arc<Shared> {
    crate::seed_for_tests();
    Arc::new(Shared {
        cfg: config(dir), sessions: RwLock::new(Vec::new()), views: Mutex::new(HashMap::new()), started: Instant::now(),
        pending_creates: AtomicUsize::new(0), accounts: Default::default(), logins: Default::default(), clip: Default::default(), calls: Default::default(), panes: Default::default(),
    })
}

pub(crate) use lico_calls::test_support::{Scratch, World, ONE, THREE, TWO};

pub(crate) fn world(ids: &[&str]) -> World {
    let dir = Scratch::new("transfer");
    let mut cfg = config(&dir.0);
    cfg.retain = 100;
    cfg.window = 100;
    cfg.text = false;
    let shared = Arc::new(shared_with(cfg));
    World::attach(shared, dir, ids)
}

pub(crate) fn ask(to: &str, text: &str) -> serde_json::Map<String, serde_json::Value> {
    serde_json::json!({"to": to, "text": text}).as_object().unwrap().clone()
}

pub(crate) fn call_in(
    w: &World,
    from: &str,
    args: &serde_json::Map<String, serde_json::Value>,
    window: &Mutex<crate::call_limits::Window>,
    now: Instant,
    held: &Arc<AtomicUsize>,
) -> Result<String, String> {
    crate::calls::send_with(&w.shared, from, args, window, now, held)
}

/// The folder of the tool keys is one for the whole process (`tools::reset`), which is one host: the tests that set it, each a host of its own, go one after the other.
pub fn alone_with_the_tools() -> std::sync::MutexGuard<'static, ()> {
    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ALONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
