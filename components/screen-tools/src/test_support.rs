//! Test helpers for building isolated `lico_core` `Shared` and `Session` fixtures.

use lico_core::core::{Config, Shared};
use lico_core::session::Session;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new(tag: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let base = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("lico-screen-tools-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes `text` as the executable file `path` (`0700`), through a child process.
///
/// The tests of this component run in threads that start programs. A file this process writes itself is, for a moment, also open for writing in whatever
/// another thread has just forked and not yet replaced by its program, and starting the file in that moment is refused with "Text file busy". It was seen in a
/// gate run of 2026-12-23 (one test of the clipboard picture). A file that only a child ever had open for writing cannot be caught that way.
pub(crate) fn stand_in(path: &Path, text: &str) {
    let mut child = Command::new("sh").arg("-c").arg("umask 077 && cat > \"$1\" && chmod 700 \"$1\"").arg("sh").arg(path).stdin(Stdio::piped()).spawn().expect("sh is there");
    child.stdin.take().expect("its input").write_all(text.as_bytes()).expect("the stand-in is written");
    assert!(child.wait().expect("sh ended").success(), "the stand-in {} was not written", path.display());
}

pub(crate) fn config(dir: &Path) -> Config {
    std::fs::create_dir_all(dir.join("log")).unwrap();
    std::fs::create_dir_all(dir.join("accounts")).unwrap();
    Config {
        login_bin: None,
        login_args: Vec::new(),
        login_timeout: 60,
        log_dir: dir.join("log"),
        agent: PathBuf::new(),
        retain: 100,
        window: 100,
        queue_bytes: 1 << 20,
        payload: 4096,
        max_sessions: 8,
        codex: PathBuf::new(),
        codex_args: Vec::new(),
        claude: PathBuf::new(),
        claude_args: Vec::new(),
        cred_bin: PathBuf::new(),
        cred_args: Vec::new(),
        job_bin: PathBuf::new(),
        cred_dir: dir.join("cred"),
        workspace_root: dir.join("work"),
        handoff_dir: dir.join("handoff"),
        accounts_dir: dir.join("accounts"),
        registry_dir: dir.join("registry"),
        ssh_bin: PathBuf::new(),
        ssh_config: None,
        text: false,
        realistic_text: false,
    }
}

pub(crate) struct World {
    pub(crate) shared: Arc<Shared>,
    pub(crate) dir: Scratch,
}

pub(crate) fn world(ids: &[&str]) -> World {
    let dir = Scratch::new("world");
    let cfg = config(&dir.0);
    let shared = Arc::new(Shared {
        cfg,
        sessions: RwLock::new(Vec::new()),
        views: Mutex::new(HashMap::new()),
        started: Instant::now(),
        pending_creates: AtomicUsize::new(0),
        accounts: Default::default(),
        logins: Default::default(),
        clip: Default::default(),
        calls: Default::default(),
        panes: Default::default(),
    });
    for id in ids {
        let s = Session::new(id.to_string(), false, &dir.0.join("log"), 100, 100);
        shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s)));
    }
    World { shared, dir }
}

impl World {
    pub(crate) fn with<T>(&self, id: &str, f: impl FnOnce(&mut Session) -> T) -> T {
        let found = lico_core::core::find(&self.shared, id).unwrap();
        let mut s = found.lock().unwrap();
        f(&mut s)
    }
}
