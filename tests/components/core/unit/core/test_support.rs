//! What the tests of the operations share: a state built by hand in a folder of its own, sessions with lines in them, and what a connection was sent.

use super::*;
use std::path::Path;

/// The times of a stop in a test: its rules are the same, and the process is gone a third of a second after the reply (the registry keeps the
/// time it has for a stop of the host: a part that writes at once is not waited for).
pub const SHORT_STOP: StopTimes = StopTimes { reply_delay: Duration::from_millis(20), deadline: Duration::from_millis(300), ..STOP_TIMES };

pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_core_ops_{name}_{}", random_hex(6)));
    std::fs::create_dir_all(dir.join("log")).unwrap();
    dir
}

pub fn shared(dir: &Path) -> Arc<Shared> {
    let cfg = Config {
        login_bin: None, login_args: Vec::new(), login_timeout: 60, log_dir: dir.join("log"), agent: PathBuf::new(), retain: 1000, window: 100,
        queue_bytes: 1 << 20, payload: 4096, max_sessions: 8, codex: PathBuf::new(), codex_args: Vec::new(), claude: PathBuf::new(),
        claude_args: Vec::new(), cred_bin: PathBuf::new(), cred_args: Vec::new(), job_bin: PathBuf::new(), cred_dir: dir.join("cred"), workspace_root: dir.join("work"),
        handoff_dir: dir.join("handoff"), accounts_dir: dir.join("accounts"), registry_dir: dir.join("registry"), ssh_bin: PathBuf::new(), ssh_config: None, text: false,
        realistic_text: false,
    };
    Arc::new(Shared {
        cfg, sessions: RwLock::new(Vec::new()), views: Mutex::new(HashMap::new()), started: Instant::now(), pending_creates: AtomicUsize::new(0),
        accounts: Default::default(), logins: Default::default(), clip: Default::default(), calls: Default::default(), panes: Default::default(),
    })
}

/// A session of the state with `lines` lines said (`line 0`, `line 1`, ...), of which the newest `window` are held in memory and all are in its record.
pub fn add(shared: &Shared, id: &str, lines: usize, window: usize) -> Arc<Mutex<Session>> {
    let mut session = Session::new(id.to_string(), false, &shared.cfg.log_dir, shared.cfg.retain, window);
    for n in 0..lines {
        session.append(format!("line {n}").into_bytes());
    }
    let session = Arc::new(Mutex::new(session));
    shared.sessions.write().unwrap().push(session.clone());
    session
}

/// What a connection was sent since the last look, each line read as JSON.
pub fn sent(sub: &Sub) -> Vec<Value> {
    sub.drain().iter().map(|line| serde_json::from_str(line).unwrap()).collect()
}

/// The numbers of the lines among what was sent, in the order they came.
pub fn seqs(sent: &[Value]) -> Vec<i64> {
    sent.iter().filter(|m| m["ev"] == "rec").map(|m| m["seq"].as_i64().unwrap()).collect()
}

/// How many times a connection was told to begin again.
pub fn overflows(sent: &[Value]) -> usize {
    sent.iter().filter(|m| m["ev"] == "overflow").count()
}

/// The files of the record of a session are made empty: what a reader finds when the lines it was promised are no longer there.
pub fn empty_the_record(shared: &Shared, id: &str) {
    for entry in std::fs::read_dir(&shared.cfg.log_dir).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&format!("{id}.")) {
            std::fs::OpenOptions::new().write(true).truncate(true).open(entry.path()).unwrap();
        }
    }
}
