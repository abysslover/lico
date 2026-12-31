//! The tool connection of a Claude session: a small JSON-RPC server on the loopback that the program in the session is told about by
//! `--mcp-config FILE`. The host binds it at the first Claude session and keeps it for its life. Every provider process gets a key of its own
//! (a key id and a secret, in memory and in the config file, nowhere else); the key ends with the process, the session or its generation.
//! The checks come in the order of `http.rs`: the head first (Host, Origin, credential, rate), the body only for a request that has passed.

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use lico_os::fd::AsRawFd;
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use lico_procs::DOORS;

use crate::core::{self, Shared};
use crate::http::{self, Bucket};
use crate::mcp::{self, Answer, Outcome};

mod handed; // the listener and the keys for the next build of the host (M31-P12)
pub use handed::{hand_over, take_over};

const MAX_BODY: usize = 128 * 1024;
const TOO_LARGE: &str = "too_large: the request is over 128 KiB; split the text into parts, or write it to a file and ask the person to hand it over";
const _: () = assert!(MAX_BODY == 128 * 1024, "the words of TOO_LARGE say 128 KiB");
const MAX_CONNECTIONS: usize = 32;
const STACK: usize = 256 * 1024; // a connection only parses a small message and writes a small answer
const DEADLINE: Duration = Duration::from_secs(5);
const RATE_PER_SECOND: f64 = 100.0;
const BURST: f64 = 50.0;
const FAILED_PER_SECOND: f64 = 20.0;
const NOTED_PER_SECOND: f64 = 5.0; // the lines the host writes for refusals have a budget of their own: a guesser cannot fill the log
const NOTED_BURST: f64 = 20.0;
const CONFIG_SUFFIX: &str = ".mcp.json";

struct Key {
    session: String,
    generation: u64,
    secret: String,
    begun: bool, // the program has said `initialize` with it: it has read its config file by then
    limited: bool, // the key reaches the tools of talk, `bot` and `decision`, and no other (M25-P40, M31-P06b: a program that starts its MCP servers itself); its file stays while the key lives
}

/// Why a credential was not accepted. The word goes to the host's log with the refusal; it names a session when the key is known, and never shows the key or the secret.
#[derive(Debug, PartialEq)]
enum Refusal {
    Malformed,
    UnknownKey,
    WrongSecret(String),
    SessionGone(String),
    StaleGeneration { session: String, made_for: u64, now: u64 },
}

impl Refusal {
    fn describe(&self) -> String {
        match self {
            Refusal::Malformed => "malformed".into(),
            Refusal::UnknownKey => "unknown_key".into(),
            Refusal::WrongSecret(session) => format!("wrong_secret session={session}"),
            Refusal::SessionGone(session) => format!("session_gone session={session}"),
            Refusal::StaleGeneration { session, made_for, now } => format!("stale_generation session={session} key_generation={made_for} generation={now}"),
        }
    }
}

/// The keys that are valid now, by key id. A session has at most one: a new key replaces the one before it.
#[derive(Default)]
struct Table {
    keys: HashMap<String, Key>,
}

pub struct Grant {
    pub key: String,
    pub path: PathBuf,
}

/// The file a session's config is written to: the id of a session is plain (letters, digits, dash, underscore), so it cannot leave the folder.
fn file_of(dir: &Path, session: &str) -> std::io::Result<PathBuf> {
    if session.is_empty() || session.len() > 64 || !session.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    Ok(dir.join(format!("{session}{CONFIG_SUFFIX}")))
}

fn write_config(path: &Path, port: u16, key: &str, secret: &str) -> std::io::Result<()> {
    let config = json!({"mcpServers": {"lico": {"type": "http", "url": format!("http://127.0.0.1:{port}/mcp"), "headers": {"Authorization": format!("Bearer {key}.{secret}")}}}});
    // O_EXCL: a file that is there is never followed or written into
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    lico_os::restrict_private(path); file.write_all(config.to_string().as_bytes())
}

/// The key id and the secret of an `Authorization` header, when they have the shape the host makes.
fn parse(header: &str) -> Option<(&str, &str)> {
    let (key, secret) = header.strip_prefix("Bearer ")?.split_once('.')?;
    (key.len() == 32 && secret.len() == 64).then_some((key, secret))
}

impl Table {
    fn issue(&mut self, dir: &Path, port: u16, session: &str, generation: u64) -> std::io::Result<Grant> {
        let path = file_of(dir, session)?;
        self.keys.retain(|_, k| k.session != session);
        let _ = std::fs::remove_file(&path);
        let (key, secret) = (lico_util::random::random_hex(16), lico_util::random::random_hex(32));
        write_config(&path, port, &key, &secret)?;
        self.keys.insert(key.clone(), Key { session: session.to_string(), generation, secret, begun: false, limited: false });
        Ok(Grant { key, path })
    }

    /// A limited key (`mcp::Reach::Limited`), with the config file the stdio relay of the program reads (`mcp_stdio`). The program starts the relay itself, and may start it again, so the file is not taken at the
    /// first `initialize` as a Claude config is: it stays until the key ends (`release`, `forget`, `clear`, a newer key).
    fn issue_limited(&mut self, dir: &Path, port: u16, session: &str, generation: u64) -> std::io::Result<Grant> {
        let grant = self.issue(dir, port, session, generation)?;
        if let Some(key) = self.keys.get_mut(&grant.key) {
            key.limited = true;
        }
        Ok(grant)
    }

    /// Whether the key of a credential is a limited one. A credential that is not known counts as limited, so nothing between the check of a credential and the answer can widen what it may do.
    fn limited(&self, header: &str) -> bool {
        parse(header).and_then(|(key, _)| self.keys.get(key)).is_none_or(|k| k.limited)
    }

    fn issue_token(&mut self, dir: &Path, session: &str, generation: u64) -> (String, String) {
        self.keys.retain(|_, k| k.session != session);
        if let Ok(path) = file_of(dir, session) {
            let _ = std::fs::remove_file(path);
        }
        let (key, secret) = (lico_util::random::random_hex(16), lico_util::random::random_hex(32));
        let bearer = format!("{key}.{secret}");
        self.keys.insert(key.clone(), Key { session: session.to_string(), generation, secret, begun: false, limited: false });
        (key, bearer)
    }

    /// The session and generation a credential belongs to, or why it belongs to none.
    fn check(&self, header: &str) -> Result<(String, u64), Refusal> {
        let (key, secret) = parse(header).ok_or(Refusal::Malformed)?;
        let known = self.keys.get(key).ok_or(Refusal::UnknownKey)?;
        if http::constant_time_eq(secret.as_bytes(), known.secret.as_bytes()) {
            Ok((known.session.clone(), known.generation))
        } else {
            Err(Refusal::WrongSecret(known.session.clone()))
        }
    }

    fn lookup(&self, header: &str) -> Option<(String, u64)> {
        self.check(header).ok()
    }

    /// Whether the program of `session` has said `initialize` with its key: its tools are there.
    fn joined(&self, session: &str) -> bool {
        self.keys.values().any(|k| k.session == session && k.begun)
    }

    /// The first `initialize` of a key: the program has read its config file and keeps what it read (measured with the real program), so the file goes now. The key stays valid.
    fn begin(&mut self, dir: &Path, header: &str) {
        if self.lookup(header).is_none() {
            return; // only a credential that is whole and exact is the program's
        }
        let Some(known) = parse(header).and_then(|(key, _)| self.keys.get_mut(key)) else { return };
        if known.limited {
            return; // its program starts the relay again when it likes: the file stays, and a program with a limited key is not on the connection that `works` speaks of
        }
        if !std::mem::replace(&mut known.begun, true) {
            if let Ok(path) = file_of(dir, &known.session) {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// The end of the process a key was made for. A key that a newer one has replaced is gone already, and what the newer one made is left alone.
    fn release(&mut self, dir: &Path, key: &str) {
        if let Some(gone) = self.keys.remove(key) {
            if let Ok(path) = file_of(dir, &gone.session) {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    fn forget(&mut self, dir: &Path, session: &str) {
        self.keys.retain(|_, k| k.session != session);
        if let Ok(path) = file_of(dir, session) {
            let _ = std::fs::remove_file(path);
        }
    }

    fn clear(&mut self, dir: &Path) {
        self.keys.clear();
        remove_configs(dir);
    }
}

fn remove_configs(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().ends_with(CONFIG_SUFFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[derive(Default)]
struct State {
    table: Table,
    dir: Option<PathBuf>,
    port: Option<u16>,
    listener: Option<Arc<TcpListener>>,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// At host start: the folder of the config files exists, owner-only, and holds none of an earlier host's (their keys died with it).
pub fn reset(dir: PathBuf) -> std::io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    lico_os::restrict_private(&dir); remove_configs(&dir);
    state().dir = Some(dir);
    Ok(())
}

/// A new key for the provider process that is about to start, and its config file. The listener is bound here, the first time.
pub fn issue(shared: &Arc<Shared>, session: &str, generation: u64) -> Result<Grant, &'static str> {
    let mut state = state();
    let dir = state.dir.clone().ok_or("busy")?;
    let port = ensure_listener(&mut state, shared)?;
    state.table.issue(&dir, port, session, generation).map_err(|_| "busy")
}

/// A limited key for the program of an agy session (M25-P40, M31-P06b), and the config file its stdio relay reads. It ends with `release` of the process, as the others do.
pub fn issue_limited(shared: &Arc<Shared>, session: &str, generation: u64) -> Result<Grant, &'static str> {
    let mut state = state();
    let dir = state.dir.clone().ok_or("busy")?;
    let port = ensure_listener(&mut state, shared)?;
    state.table.issue_limited(&dir, port, session, generation).map_err(|_| "busy")
}

/// Issue a loopback MCP bearer token `(key, port, bearer)` for a local `codex app-server` process (configured via `-c` + `LICO_MCP_TOKEN`, no config file on disk).
pub fn issue_codex(shared: &Arc<Shared>, session: &str, generation: u64) -> Result<(String, u16, String), &'static str> {
    let mut state = state();
    let dir = state.dir.clone().ok_or("busy")?;
    let port = ensure_listener(&mut state, shared)?;
    let (key, bearer) = state.table.issue_token(&dir, session, generation);
    Ok((key, port, bearer))
}

fn ensure_listener(state: &mut State, shared: &Arc<Shared>) -> Result<u16, &'static str> {
    match state.port {
        Some(port) => Ok(port),
        None => listen(state, shared, TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "busy")?),
    }
}

fn listen(state: &mut State, shared: &Arc<Shared>, listener: TcpListener) -> Result<u16, &'static str> {
    let port = listener.local_addr().map_err(|_| "busy")?.port();
    let (listener, shared) = (Arc::new(listener), shared.clone());
    let accepts = listener.clone();
    thread::Builder::new().stack_size(STACK).spawn(move || serve(&accepts, shared, port)).map_err(|_| "busy")?;
    (state.port, state.listener) = (Some(port), Some(listener));
    Ok(port)
}

/// Whether the program of `session` is on the tool connection now, so that a notice can send it to `read_handoff`. A program that has the tool `bot` alone is not: it has no `read_handoff`.
pub fn works(session: &str) -> bool {
    state().table.joined(session)
}

/// The program with this credential has sent `initialize` (see `Table::begin`).
fn begin(header: &str) {
    let mut state = state();
    if let Some(dir) = state.dir.clone() {
        state.table.begin(&dir, header);
    }
}

/// The provider process a key was made for has ended (or never started).
pub fn release(key: &str) {
    let mut state = state();
    if let Some(dir) = state.dir.clone() {
        state.table.release(&dir, key);
    }
}

/// A session is closed or deleted: whatever keys it has end now.
pub fn forget(session: &str) {
    let mut state = state();
    if let Some(dir) = state.dir.clone() {
        state.table.forget(&dir, session);
    }
    drop(state);
    crate::vdisplay::stop(session);
    crate::computer::real::revoke(session);
}

/// The host stops: no key and no config file is left.
pub fn clear() {
    let mut state = state();
    if let Some(dir) = state.dir.clone() {
        state.table.clear(&dir);
    }
    drop(state);
    crate::vdisplay::stop_all();
    crate::computer::real::stop_all();
}

/// The caller of a credential, when it is still the live process of its session: the session exists, is not deleted, and is of the generation the key was made for.
fn caller(shared: &Shared, header: &str) -> Result<String, Refusal> {
    let key = state().table.check(header)?;
    live(shared, key)
}

/// The session a key was made for, when it is still the one the key was made for.
fn live(shared: &Shared, (session, generation): (String, u64)) -> Result<String, Refusal> {
    let Some(found) = core::find(shared, &session) else { return Err(Refusal::SessionGone(session)) };
    let s = found.lock().unwrap();
    if s.purged {
        Err(Refusal::SessionGone(session))
    } else if s.generation != generation {
        Err(Refusal::StaleGeneration { session, made_for: generation, now: s.generation })
    } else {
        Ok(session)
    }
}

/// The line the host writes for a refused credential: the status and the reason, never the credential or any part of it.
fn refusal_line(status: u16, why: &Refusal) -> String {
    format!("lico-host: tool refused {status} reason={}", why.describe())
}

/// The line for a refusal, when the log's own budget has room: a caller that guesses cannot fill the log.
fn noted(limits: &Limits, status: u16, why: &Refusal) -> Option<String> {
    http::take(&limits.noted, NOTED_PER_SECOND, NOTED_BURST).then(|| refusal_line(status, why))
}

fn mcp_rename(shared: &Arc<Shared>, caller: &str, arguments: &Map<String, Value>) -> Result<String, String> {
    crate::call_limits::counted(crate::call_limits::window(), caller, Instant::now())?;
    let Some(raw) = arguments.get("name").and_then(Value::as_str) else {
        return Err("bad_request: rename needs `name` (at most 60 characters; empty clears the name)".into());
    };
    if !crate::wire::valid_name(raw) {
        return Err("bad_request: name may be at most 60 characters, with no control or invisible characters".into());
    }
    let done = crate::folders::rename(shared, caller, raw).map_err(|code| crate::call_limits::refusal(code))?;
    Ok(json!({"renamed": true, "session": caller, "name": done["name"]}).to_string())
}

/// The other sessions of the host that run a provider (not the caller, not a purged one), as `tools_sessions` words them.
fn sessions(shared: &Arc<Shared>, caller: &str) -> String {
    let list: Vec<_> = shared.sessions.read().unwrap().clone();
    let rows = list.iter().filter_map(|s| {
        let s = s.lock().unwrap();
        // a name was checked where it came in (create, rename, the registry): at most 60 characters, no control or hidden character
        (s.id != caller && !s.purged && !s.provider.is_empty()).then(|| crate::tools_sessions::row(&s.id, s.settings.name.as_deref(), &s.provider, core::state_name(&s), s.busy, s.settings.cwd.as_deref()))
    });
    crate::tools_sessions::answer(rows.collect(), crate::pane::agent_tab::rows(shared))
}

pub(crate) fn run(shared: &Arc<Shared>, caller: &str, name: &str, arguments: &Map<String, Value>) -> Result<Answer, String> {
    match name {
        "sessions" => Ok(Answer::Text(sessions(shared, caller))),
        "send" | "history" if crate::pane::agent_tab::named(arguments) => crate::pane::agent_tab::run(shared, caller, name, arguments),
        "send" => {
            let res = crate::calls::send(shared, caller, arguments);
            if res.is_ok() {
                if let Some(f) = core::find(shared, caller) {
                    f.lock().unwrap().peer_turn.sent_in_turn = true;
                }
            }
            res.map(Answer::Text)
        }
        "broadcast" => crate::broadcast::mcp_broadcast(shared, caller, arguments).map(Answer::Text),
        "fleet" => crate::hooks::tool(shared, caller, name, arguments).unwrap_or_else(|| Err("unknown tool".into())).map(Answer::Text),
        "create" => crate::create::create(shared, caller, arguments).map(Answer::Text),
        "history" => crate::history::history(shared, caller, arguments).map(Answer::Text),
        "read_handoff" => crate::inbox_read::read_handoff(shared, caller, arguments).map(Answer::Text),
        "rename" => mcp_rename(shared, caller, arguments).map(Answer::Text),
        "capture" => crate::screen_tools_host::capture(shared, caller, arguments),
        "clipboard_read" => crate::screen_tools_host::clipboard_read(shared, caller, arguments),
        "clipboard_write" => crate::screen_tools_host::clipboard_write(shared, caller, arguments),
        "computer" => crate::screen_tools_host::computer(shared, caller, arguments),
        "pane" => crate::pane::pane(shared, caller, arguments),
        "llm_endpoints" => crate::llm::tool::llm_endpoints(shared, caller, arguments).map(Answer::Text),
        "decision" if crate::hooks::offers_tool(shared, caller, name) => crate::hooks::tool(shared, caller, name, arguments).unwrap_or_else(|| Err("unknown tool".into())).map(Answer::Text),
        _ => Err("unknown tool".into()),
    }
}

struct Limits {
    rate: Mutex<Bucket>,
    failed: Mutex<Bucket>,
    noted: Mutex<Bucket>,
}

/// Answer without reading more of the request, then read what the client still sends so that it can see the answer.
fn refuse(stream: &mut TcpStream, status: u16, extra: &str, message: &str) {
    http::write_response(stream, status, &mcp::failure(Value::Null, -32000, message), extra);
    http::drain(stream);
}

fn serve_one(mut stream: TcpStream, shared: &Arc<Shared>, port: u16, limits: &Limits) {
    let _ = stream.set_read_timeout(Some(DEADLINE));
    let _ = stream.set_write_timeout(Some(DEADLINE));
    let head = match http::read_head(&mut stream) {
        Ok(head) => head,
        Err(status) => return refuse(&mut stream, status, "", "bad request"),
    };
    // Host and Origin, then the credential, then the rate, all on the head: the body (up to 128 KiB, and the client may never send it) is read only for
    // a request that has passed. A program does not send an Origin; a page in a browser does, so any Origin is refused.
    let request = &head.request;
    if !matches!(http::header(request, "host"), Some(h) if h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}")) || http::header(request, "origin").is_some() {
        return refuse(&mut stream, 403, "", "forbidden");
    }
    let credential = http::header(request, "authorization").unwrap_or("").to_string();
    let session = match caller(shared, &credential) {
        Ok(session) => session,
        Err(why) => {
            // failed attempts have a small budget of their own, so guessing is slow and cannot starve a real caller
            let (status, extra, message) = if http::take(&limits.failed, FAILED_PER_SECOND, FAILED_PER_SECOND) {
                (401, "WWW-Authenticate: Bearer\r\n", "unauthorized")
            } else {
                (429, "Retry-After: 1\r\n", "too many requests")
            };
            if let Some(line) = noted(limits, status, &why) {
                eprintln!("{line}");
            }
            return refuse(&mut stream, status, extra, message);
        }
    };
    if !http::take(&limits.rate, RATE_PER_SECOND, BURST) {
        return refuse(&mut stream, 429, "Retry-After: 1\r\n", "too many requests");
    }
    if request.path != "/mcp" {
        return refuse(&mut stream, 404, "", "not found");
    }
    if request.method != "POST" {
        return refuse(&mut stream, 405, "Allow: POST\r\n", "method not allowed");
    }
    let request = match http::read_body(&mut stream, head, MAX_BODY) {
        Ok(request) => request,
        Err(status) => return refuse(&mut stream, status, "", if status == 413 { TOO_LARGE } else { "bad request" }),
    };
    // the person's setting is read for each message, so that switching it needs no restart (SF-06)
    let mut switches = mcp::Switches::read(&shared.cfg.handoff_dir);
    switches.decision = crate::hooks::offers_tool(shared, &session, "decision"); // a session in a folder of this machine has a project to ask in (M27-P02)
    let reach = if state().table.limited(&credential) { mcp::Reach::Limited } else { mcp::Reach::Whole }; // read for each request from the key: a relay that is changed or replaced cannot widen it (M25-P40)
    let catalog = if request.body.windows(10).any(|w| w == b"initialize") { mcp::read_catalog_instruction() } else { None };
    let big = match mcp::handle_scoped_with_catalog(&request.body, switches, reach, catalog.as_deref(), &mut |name, arguments| run(shared, &session, name, arguments), &mut || begin(&credential)) {
        Outcome::Accepted => {
            http::write_response(&mut stream, 202, "", "");
            false
        }
        Outcome::Reply(text) => {
            let b = text.len() >= 65_536;
            http::write_response(&mut stream, 200, &text, "");
            b
        }
        Outcome::Malformed(text) => {
            http::write_response(&mut stream, 400, &text, "");
            false
        }
    };
    if big {
        lico_util::heap::trim_heap();
    }
}

fn serve(listener: &TcpListener, shared: Arc<Shared>, port: u16) {
    let active = Arc::new(AtomicUsize::new(0));
    let limits = Arc::new(Limits {
        rate: Mutex::new(Bucket { tokens: BURST, at: Instant::now() }),
        failed: Mutex::new(Bucket { tokens: FAILED_PER_SECOND, at: Instant::now() }),
        noted: Mutex::new(Bucket { tokens: NOTED_BURST, at: Instant::now() }),
    });
    loop {
        let Some(pass) = DOORS.next(listener.as_raw_fd()) else { lico_procs::rest() }; // the next build of the host takes what waits here
        let Ok((mut stream, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(50)); // out of descriptors or a failed accept: do not spin
            continue;
        };
        if active.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            http::write_response(&mut stream, 503, &mcp::failure(Value::Null, -32000, "busy"), "");
            continue;
        }
        active.fetch_add(1, Ordering::Relaxed);
        let (shared, limits, counter) = (shared.clone(), limits.clone(), active.clone());
        let spawned = thread::Builder::new().stack_size(STACK).spawn(move || {
            let _pass = pass;
            serve_one(stream, &shared, port, &limits);
            counter.fetch_sub(1, Ordering::Relaxed);
        });
        if spawned.is_err() {
            active.fetch_sub(1, Ordering::Relaxed); // no thread to be had: the connection is dropped
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/tools_tests.rs"]
mod tests;
