use lico_core::core::{Config, Shared};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

extern "C" {
    fn umask(mask: u32) -> u32;
}

pub(crate) fn usual_umask() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        unsafe { umask(0o022) };
    });
}

pub(crate) struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        usual_umask();
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "lico-host-fs-{tag}-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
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
        retain: 500,
        window: 20,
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
        text: true,
        realistic_text: false,
    }
}

pub(crate) fn shared_with(cfg: Config) -> Shared {
    Shared {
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
    }
}

pub(crate) fn shared(dir: &Path) -> Arc<Shared> {
    Arc::new(shared_with(config(dir)))
}
