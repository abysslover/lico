//! The driver port (M16-P06, a component since M28-P06c): how a kind of session that is not a provider program (today: `local`, a model server on this machine) plugs into the host without the
//! hubs (`core`, `session`, `folders`, ...) naming it, and how an adapter (the terminal, the browser, the board) serves operations besides its sessions. The hubs ask this crate for the driver of a
//! session's kind; the driver registers itself once, at start-up, from the root. This crate depends on nothing of the program: the host's own types reach a driver as `Opaque` handles that the driver,
//! which knows them, downcasts. Keeping the port this small is what keeps the driver's own dependencies on the hubs out of the cycle the hubs form.

use serde_json::{Map, Value};
use std::any::Any;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

/// The host's `Arc<Shared>` and `Arc<Mutex<Session>>`, type-erased.
pub type Opaque = Arc<dyn Any + Send + Sync>;

/// The wire format of a model server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    OpenAi,
    Ollama,
}

/// Where a `local` session's `pane` terminal connects when the model server is reached over SSH.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaneHost {
    #[default]
    Auto,
    Local,
    Ssh,
}

impl PaneHost {
    pub fn word(self) -> &'static str {
        match self {
            PaneHost::Auto => "auto",
            PaneHost::Local => "local",
            PaneHost::Ssh => "ssh",
        }
    }
}

pub fn parse_pane_host(text: &str) -> Option<PaneHost> {
    match text {
        "auto" => Some(PaneHost::Auto),
        "local" => Some(PaneHost::Local),
        "ssh" => Some(PaneHost::Ssh),
        _ => None,
    }
}

pub fn parse_response_format(text: &str) -> Option<&'static str> {
    match text {
        "text" => Some("text"),
        "json_object" => Some("json_object"),
        _ => None,
    }
}

/// An inline image handed to a driver link with user input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputImage {
    pub mime: String,
    pub data: String,
    pub size: u64,
}

/// Where a local session's model is: a loopback address, the format, the model, the window the person chose (0: not chosen), an optional SSH host alias, and optional vision/pane/inference overrides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub addr: SocketAddr,
    pub api: Api,
    pub model: String,
    pub context_tokens: u32,
    pub ssh_host: Option<String>,
    pub pane_host: PaneHost,
    pub vision: Option<bool>,
    pub effort: Option<String>,
    pub enable_thinking: Option<bool>,
    pub response_format: Option<String>,
}

impl Target {
    pub fn simple(addr: SocketAddr, api: Api, model: impl Into<String>) -> Target {
        Target {
            addr,
            api,
            model: model.into(),
            context_tokens: 0,
            ssh_host: None,
            pane_host: PaneHost::Auto,
            vision: None,
            effort: None,
            enable_thinking: None,
            response_format: None,
        }
    }
}

/// What the next build of the host needs to go on with a program that runs (M31-P12): what its adapter says of it, and the numbers of the two descriptors that are to stay open.
pub struct Given {
    pub said: Value,
    /// The program's input and its output.
    pub input: i32,
    pub output: i32,
}

/// The work that makes a `Given`: it is done with nothing locked, by the time it is given at the latest.
pub type HandOver = Box<dyn FnOnce(std::time::Instant) -> Option<Given> + Send>;

/// Who is told how a wish came out.
pub type Told = Box<dyn FnOnce(bool) + Send>;

/// What a program that runs holds and waits for (`Link::stand`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stand {
    /// Something would end with the program: a turn, work beside it, a helper, a timer, a goal, or it is not known that there is none.
    pub holds: bool,
    /// Work that was seen to begin and not to end runs beside the turn.
    pub runs: bool,
    /// A question of the program is open: the next words it is given are the answer.
    pub asks: bool,
    /// The conversation could not be made shorter when that was tried last, and nothing was said to it since.
    pub not_shortened: bool,
}

/// What a session of a driver kind holds while it is alive.
pub trait Link: Send {
    /// The host is about to become another build of itself, and the pipes of its programs are shut to further lines: how what runs goes over. None (a kind whose work is in the host itself): it is
    /// ended and brought back.
    fn hand_over(&mut self) -> Option<HandOver> {
        None
    }
    /// Queues one input of the person (or a notice of the host); never blocks and never takes the session's lock, which the caller holds.
    fn send_input(&mut self, request_id: &str, text: &str) -> Result<(), &'static str>;
    /// Queues one input that is to reach the program now, also while a turn runs (M31-P07u): a kind whose program takes words into its running turn gives them to it, and any other treats them as `send_input`.
    fn join_input(&mut self, request_id: &str, text: &str) -> Result<(), &'static str> {
        self.send_input(request_id, text)
    }
    /// Whether this session kind can receive image attachments with user input.
    fn takes_images(&self) -> bool {
        false
    }
    /// Queues one input together with inline images; defaults to delegating plain text or refusing images with `attachment_unsupported`.
    fn send_input_with_images(&mut self, request_id: &str, text: &str, images: Vec<InputImage>) -> Result<(), &'static str> {
        if images.is_empty() {
            self.send_input(request_id, text)
        } else {
            Err("attachment_unsupported")
        }
    }
    /// Ends the work (a closed session, a stopping host); what the session keeps on disk stays.
    fn stop(&mut self);
    /// Removes what the driver keeps for the session on disk (the session is deleted).
    fn purge(&mut self);
    /// Whether the work is still there: a driver whose program ended before the host kept the link says no, and the host then does not take the session for a running one.
    fn alive(&self) -> bool {
        true
    }
    /// The person's answer (`allow` or not) to a request of the program that the session lists as an approval; the work answers the program with exactly that and nothing wider.
    /// Never blocks and never takes the session's lock. A kind that puts nothing to the person has no approval to answer.
    fn answer(&mut self, _approval_id: i64, _allow: bool) -> Result<(), &'static str> {
        Err("unknown_approval")
    }
    /// The turn that runs now is to end (M31-P07r); the session and the inputs that wait stay. Never blocks and never takes the session's lock. A kind that cannot refuses.
    fn interrupt(&mut self) -> Result<(), &'static str> {
        Err("option_unavailable")
    }
    /// A switch of the program's model (`what` is `model`) or effort (`effort`) to `value` (M25-P14): the request goes to the program and its answer is given to `offered::answer` with `token`.
    /// Never blocks and never takes the session's lock. A kind whose program has no such choice (a local model server) refuses.
    fn choose(&mut self, _token: &str, _what: &str, _value: &str) -> Result<(), &'static str> {
        Err("option_unavailable")
    }
    /// What the program holds and waits for now (M36-P08), as its link knows it. Nothing for a kind that cannot make its conversation shorter in the program that runs.
    fn stand(&self) -> Stand {
        Stand::default()
    }
    /// These inputs, given to it before or after this, are no answer to a question of its program: they were written before it asked. Only a later one is.
    fn no_answers(&mut self, _request_ids: Vec<String>) {}
    /// The inputs that were given to it and that its program has not begun on, by their request ids.
    fn has(&self) -> Vec<String> {
        Vec::new()
    }
    /// The conversation is to be made short in the program that runs, for a new context that the host hands it (M36-P08). `tell` hears whether it was, after the host was told; it is let go of when
    /// the program ends first. An error: nothing was asked of the program. Never blocks and never takes the session's lock.
    fn shorten(&mut self, _tell: Told) -> Result<(), &'static str> {
        Err("option_unavailable")
    }
}

pub trait Driver: Send + Sync {
    /// The `kind` of `session.create` this driver serves.
    fn kind(&self) -> &'static str;
    /// Whether the person's choices are enough to make a session (the code is the answer of `session.create`).
    fn accepts(&self, target: Option<&Target>) -> Result<(), &'static str>;
    /// Whether a session of this kind runs in a folder, as a provider session does: the one the person chose, else a scratch workspace of its own. Then it takes no target and no model.
    fn takes_folder(&self) -> bool {
        false
    }
    /// Whether a target-backed driver (`local`) optionally remembers a context working directory (`cwd`, local or on `target.ssh_host`) without creating a scratch folder.
    fn accepts_cwd(&self) -> bool {
        false
    }
    /// Starts the session's work (also after a restart or a resume); `shared` and `session` are the host's `Arc<Shared>` and `Arc<Mutex<Session>>`.
    fn start(&self, shared: &Opaque, session: &Opaque) -> Result<Box<dyn Link>, &'static str>;
    /// The program `pid` that the build before started goes on as the session's (see `Link::hand_over`).
    fn take_over(&self, _shared: &Opaque, _session: &Opaque, _pid: u32, _said: &Value, _input: std::fs::File, _output: std::fs::File) -> Result<Box<dyn Link>, &'static str> {
        Err("session_disconnected")
    }
}

/// Whether `kind` is one the driver of a model server is registered under: `local`, or the name a test registers its own under (`local-...`, so that tests do not share
/// one). No other kind takes a `Target`, on this computer or on another one. The hubs ask this of the port and never of the adapter (M30-P08).
pub fn local_kind(kind: &str) -> bool {
    kind == "local" || kind.starts_with("local-")
}

/// `ADDRESS:PORT` with a loopback address (`127.0.0.1`, `[::1]`) and a port from 1 to 65535: nothing else is an endpoint of a local session.
pub fn parse_endpoint(text: &str) -> Option<SocketAddr> {
    if text.len() > 64 || !text.is_ascii() {
        return None;
    }
    let addr: SocketAddr = text.parse().ok()?;
    (addr.ip().is_loopback() && addr.port() != 0).then_some(addr)
}

/// `openai` or `ollama`.
pub fn parse_api(text: &str) -> Option<Api> {
    match text {
        "openai" => Some(Api::OpenAi),
        "ollama" => Some(Api::Ollama),
        _ => None,
    }
}

impl Api {
    pub fn word(self) -> &'static str {
        match self {
            Api::OpenAi => "openai",
            Api::Ollama => "ollama",
        }
    }
}

static DRIVERS: Mutex<Vec<Arc<dyn Driver>>> = Mutex::new(Vec::new());

/// Makes `driver` the one of its kind (a second registration of a kind replaces the first).
pub fn register(driver: Arc<dyn Driver>) {
    let mut all = DRIVERS.lock().unwrap();
    all.retain(|d| d.kind() != driver.kind());
    all.push(driver);
}

pub fn get(kind: &str) -> Option<Arc<dyn Driver>> {
    DRIVERS.lock().unwrap().iter().find(|d| d.kind() == kind).cloned()
}

/// Operations that an adapter serves besides its sessions (the browser's `browser.open` and the like): the hubs hand a request whose name an adapter lists to the adapter, for
/// the socket and for `POST /v1` alike, and tell it when the host stops. The port names no operation itself.
pub trait Ops: Send + Sync {
    /// Every operation name this adapter serves.
    fn names(&self) -> &'static [&'static str];
    /// Whether `request` is a well-formed `op` (unknown fields are not): the one check both doors use.
    fn valid(&self, op: &str, request: &Map<String, Value>) -> bool;
    /// Runs a valid `op`; `shared` is the host's `Arc<Shared>`. The error is a code of the protocol.
    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str>;
    /// The host is stopping: end whatever this adapter runs (processes, threads, files it made).
    fn stop(&self);
    /// The host is about to become another build of itself: what the next one needs to go on with what this adapter runs, and the numbers of the descriptors that are to stay open. An adapter
    /// that hands nothing over ends what it runs.
    fn hand_over(&self, _until: std::time::Instant) -> Option<(Value, Vec<i32>)> {
        self.stop();
        None
    }
    /// The other side of it, once, before any operation.
    fn take_over(&self, _said: &Value) {}
}

static OPS: Mutex<Vec<Arc<dyn Ops>>> = Mutex::new(Vec::new());

/// Registers an adapter's operations (a second registration that lists a name replaces the first one that listed it).
pub fn register_ops(ops: Arc<dyn Ops>) {
    let mut all = OPS.lock().unwrap();
    all.retain(|o| !o.names().iter().any(|n| ops.names().contains(n)));
    all.push(ops);
}

fn serving(op: &str) -> Option<Arc<dyn Ops>> {
    OPS.lock().unwrap().iter().find(|o| o.names().contains(&op)).cloned()
}

/// `Some(valid)` when an adapter serves `op`, `None` when none does.
pub fn ops_valid(op: &str, request: &Map<String, Value>) -> Option<bool> {
    serving(op).map(|o| o.valid(op, request))
}

/// Whether an adapter serves `op`.
pub fn ops_served(op: &str) -> bool {
    serving(op).is_some()
}

/// `Some(reply)` when an adapter serves `op`, `None` when none does.
pub fn ops_call(shared: &Opaque, op: &str, request: &Map<String, Value>) -> Option<Result<Map<String, Value>, &'static str>> {
    serving(op).map(|o| o.call(shared, op, request))
}

static LISTENING: Mutex<Vec<u16>> = Mutex::new(Vec::new());

/// The host tells the port which TCP port it listens on (its loopback HTTP door): an adapter that lets a page reach loopback must never let it reach these.
pub fn note_listening(port: u16) {
    let mut all = LISTENING.lock().unwrap();
    if !all.contains(&port) {
        all.push(port);
    }
}

/// The TCP ports this host listens on.
pub fn listening() -> Vec<u16> {
    LISTENING.lock().unwrap().clone()
}

/// The host is stopping: every adapter is told (the list is copied first, so that an adapter may register or take its time without holding the port's lock).
pub fn stop_all() {
    let all: Vec<Arc<dyn Ops>> = OPS.lock().unwrap().clone();
    for ops in all {
        ops.stop();
    }
}

/// `Ops::hand_over` of every adapter: what each said, by the first of its names, and all the descriptors.
pub fn hand_over_all(until: std::time::Instant) -> (Map<String, Value>, Vec<i32>) {
    let all: Vec<Arc<dyn Ops>> = OPS.lock().unwrap().clone();
    let (mut said, mut open) = (Map::new(), Vec::new());
    for ops in all {
        if let Some((words, fds)) = ops.hand_over(until) {
            said.insert(ops.names()[0].to_string(), words);
            open.extend(fds);
        }
    }
    (said, open)
}

/// `Ops::take_over` of every adapter that is still there under a name it had.
pub fn take_over_all(said: &Map<String, Value>) {
    for (name, words) in said {
        if let Some(ops) = serving(name) {
            ops.take_over(words);
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/components/driver/unit/tests.rs"]
mod tests;
