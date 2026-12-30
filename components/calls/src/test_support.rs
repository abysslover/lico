//! Test-only fixture builders (`World`, `Scratch`, `ONE`, `TWO`, `THREE`) for `lico-calls` and `lico-host` tests.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Instant;

use lico_core::core::{self, Config, Reply, Shared};
use lico_core::hooks::{AfterPeerDeliver, ExplicitPeerReply, Part, PeerDeliver, PerformRequest, PersonInput, PersonRoute};
use lico_core::session::Session;
use serde_json::{Map, Value};

use crate::port::CallsHost;

pub const ONE: &str = "s0123456789abcdef";
pub const TWO: &str = "s1111111111111111";
pub const THREE: &str = "s2222222222222222";

pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let base = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("lico-calls-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if std::fs::remove_dir_all(&self.0).is_ok() {
            return;
        }
        #[cfg(unix)]
        make_tree_writable(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
fn make_tree_writable(path: &Path) {
    use lico_os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(path) else { return };
    if meta.file_type().is_symlink() {
        return;
    }
    let mut perms = meta.permissions();
    let extra = if meta.is_dir() { 0o700 } else { 0o600 };
    let mode = perms.mode();
    if mode & extra != extra {
        perms.set_mode(mode | extra);
        let _ = std::fs::set_permissions(path, perms);
    }
    if meta.is_dir() {
        if let Ok(rd) = std::fs::read_dir(path) {
            for entry in rd.flatten() {
                make_tree_writable(&entry.path());
            }
        }
    }
}

pub struct World {
    pub shared: Arc<Shared>,
    pub dir: Scratch,
    inputs: HashMap<String, Receiver<String>>,
}

impl World {
    /// Attaches test session input receivers onto an existing `Shared` (used by `lico-host` tests).
    pub fn attach(shared: Arc<Shared>, dir: Scratch, ids: &[&str]) -> Self {
        std::fs::create_dir_all(&shared.cfg.log_dir).unwrap();
        let mut inputs = HashMap::new();
        for id in ids {
            let (tx, rx): (SyncSender<String>, Receiver<String>) = sync_channel(8);
            let mut s = Session::new(id.to_string(), false, &shared.cfg.log_dir, 100, 100);
            s.input_tx = Some(tx);
            shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s)));
            inputs.insert(id.to_string(), rx);
        }
        Self { shared, dir, inputs }
    }

    pub fn with<T>(&self, id: &str, f: impl FnOnce(&mut Session) -> T) -> T {
        let found = core::find(&self.shared, id).unwrap();
        let mut s = found.lock().unwrap();
        f(&mut s)
    }

    /// The text the session was handed, as the program would get it.
    pub fn delivered(&self, id: &str) -> Option<String> {
        let line = self.inputs[id].try_recv().ok()?;
        let hex = line.split(' ').nth(2).unwrap();
        Some(String::from_utf8(lico_util::hex::unhex(hex).unwrap()).unwrap())
    }

    pub fn files(&self, id: &str) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![self.dir.0.join("handoff").join(id)];
        while let Some(path) = stack.pop() {
            for entry in std::fs::read_dir(&path).into_iter().flatten().flatten() {
                match entry.file_type() {
                    Ok(t) if t.is_dir() => stack.push(entry.path()),
                    Ok(_) => out.push(entry.path()),
                    Err(_) => {}
                }
            }
        }
        out
    }
}

fn test_config(path: &Path) -> Config {
    std::fs::create_dir_all(path.join("log")).unwrap();
    std::fs::create_dir_all(path.join("accounts")).unwrap();
    Config {
        login_bin: None,
        login_args: Vec::new(),
        login_timeout: 60,
        log_dir: path.join("log"),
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
        cred_dir: path.join("cred"),
        workspace_root: path.join("work"),
        handoff_dir: path.join("handoff"),
        accounts_dir: path.join("accounts"),
        registry_dir: path.join("registry"),
        ssh_bin: PathBuf::new(),
        ssh_config: None,
        text: false,
        realistic_text: false,
    }
}

#[derive(Default)]
struct TestHost {
    claude_homes: Mutex<HashMap<String, PathBuf>>,
}

impl TestHost {
    fn instance() -> &'static Arc<Self> {
        static INST: OnceLock<Arc<TestHost>> = OnceLock::new();
        INST.get_or_init(|| Arc::new(Self::default()))
    }
}

impl CallsHost for TestHost {
    fn on_approval_needed(&self, _shared: &Shared, _session_id: &str, _name: Option<&str>, _cwd: Option<&str>) {}

    fn rename_session(&self, shared: &Shared, session: &str, name: &str) -> Reply {
        let found = core::find(shared, session).ok_or("unknown_session")?;
        let mut s = found.lock().unwrap();
        s.settings.name = (!name.is_empty()).then(|| name.to_string());
        Ok(Map::new())
    }

    fn claude_home(&self, _shared: &Shared, account: Option<&str>) -> Option<PathBuf> {
        if let Some(id) = account {
            return self.claude_homes.lock().unwrap().get(id).cloned().filter(|p| p.is_absolute());
        }
        std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".claude")))
            .filter(|p| p.is_absolute())
    }

    fn pasted_take(&self, _shared: &Shared, attachment: Option<&str>, supported: bool) -> Result<Option<lico_core::program::Picture>, &'static str> {
        match attachment {
            None => Ok(None),
            Some(_) if !supported => Err("option_unavailable"),
            Some(_) => Err("bad_request"),
        }
    }

    fn pasted_echo(&self, text: &str, _picture: Option<&lico_core::program::Picture>) -> String {
        text.to_string()
    }
}

struct CallsTestPart;

impl Part for CallsTestPart {
    fn entry_late(&self, _shared: &Shared, entry: &mut Value, s: &lico_core::session::Session) {
        crate::pending::annotate(entry, s);
    }

    fn status_prepare(&self, shared: &Shared) {
        crate::pending::sweep_all(shared);
    }

    fn waits(&self, s: &lico_core::session::Session) -> bool {
        s.waits_for_person()
    }

    fn status_host(&self, shared: &Shared, reply: &mut Map<String, Value>) {
        reply.insert("calls".into(), serde_json::json!(crate::call_room::status_json(shared)));
    }

    fn session_renamed(&self, shared: &Shared, _session: &str) {
        crate::call_room::sync_labels(shared);
    }

    fn perform(&self, shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        match req.tool {
            "send" => Some(crate::calls::perform_send(shared, req.caller, req.target, req.who, req.text)),
            "history" => Some(crate::history::perform(shared, req.caller, req.target, req.text)),
            _ => None,
        }
    }

    fn pending_notice(&self, shared: &Shared, session: &str, id: i64, words: &str) {
        crate::input::send_pending_notice(shared, session, id, words);
    }

    fn route_person_input(&self, shared: &Shared, input: &PersonInput<'_>) -> PersonRoute {
        crate::mention_route::route_person_input(shared, input)
    }

    fn before_peer_deliver(&self, shared: &Shared, deliver: &PeerDeliver<'_>) -> Option<(Option<String>, u32)> {
        crate::calls::before_peer_deliver(shared, deliver)
    }

    fn format_explicit_peer_reply(&self, shared: &Shared, reply: &ExplicitPeerReply<'_>) -> Option<String> {
        Some(crate::calls::format_explicit_peer_reply(shared, reply))
    }

    fn after_peer_deliver(&self, shared: &Shared, outcome: &AfterPeerDeliver<'_>) {
        crate::calls::after_peer_deliver(shared, outcome);
    }
}

/// Registers isolated `CallsHost` and `lico_core::hooks` parts once for standalone `lico-calls` tests.
pub fn seed_standalone() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        crate::port::register_host(TestHost::instance().clone());
        lico_core::hooks::register(Arc::new(CallsTestPart));
    });
}

/// Registers a test Claude home for an account id in `TestHost` (standalone `lico-calls` tests).
pub fn register_claude_home(account: &str, home: PathBuf) {
    TestHost::instance().claude_homes.lock().unwrap().insert(account.to_string(), home);
}

/// Builds an isolated `World` with `seed_standalone()` active.
pub fn world(ids: &[&str]) -> World {
    seed_standalone();
    let dir = Scratch::new("transfer");
    let cfg = test_config(&dir.0);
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
    World::attach(shared, dir, ids)
}
