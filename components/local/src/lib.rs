//! The session kind `local` (M16-P06, a component since M28-P06e): a Local LLM server on this machine as a session of its own. This crate asks the model itself (`lico-llm-http`,
//! `lico-llm-wire`), keeps the conversation in an owner-only record (`lico-convo`) and runs the tool loop (`lico-toolloop`). What has to reach the person, or the host's tools, goes
//! through the port [`Surface`], which the host implements for one session; the crate knows nothing of the host's sessions, logs, tools, notices or keyring.

mod model;

#[cfg(test)]
#[path = "../../../tests/components/local/unit/tests.rs"]
mod tests;

use lico_convo::Convo;
use lico_driver::{InputImage, Link, Target};
use lico_llm_http as http;
use lico_llm_wire::{ImagePart, Message, StopReason, StreamError, ToolCall, ToolDef};
use lico_toolloop::{run_turn, Config, Env, Failed, LimitKind, Limits, ModelError, Out, Outcome, Ports, RecordPort, ToolOutcome, ToolPort, TurnEnd};
use serde_json::{json, Map, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const QUEUE: usize = 1024; // the inputs that wait for the turn that runs, in their order: a person who writes is not refused
const MAX_TOOL_DETAIL_BYTES: usize = 2048;
const MAX_TOOL_RESULT_LINES: usize = 20;

fn tool_action_tag(arguments: &Value) -> Option<String> {
    let raw = arguments.get("action").and_then(Value::as_str)?.trim();
    let clean: String = raw.chars().filter(|c| !c.is_control() && !matches!(c, '(' | ')')).take(24).collect();
    let clean = clean.trim();
    if clean.is_empty() { None } else { Some(clean.to_string()) }
}

fn clip_detail(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes.saturating_sub(3);
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &s[..end])
}

fn emit_tool_details(surface: &Arc<dyn Surface>, name: &str, how: &str, arguments: &Value, result: &str) {
    match tool_action_tag(arguments) {
        Some(action) => surface.note(&format!("[tool {name}] {how} ({action})")),
        None => surface.note(&format!("[tool {name}] {how}")),
    }
    surface.note(&format!("> args: {}", clip_detail(&arguments.to_string(), MAX_TOOL_DETAIL_BYTES)));
    if result.is_empty() {
        surface.note("> result: (empty)");
        return;
    }
    let lines: Vec<&str> = result.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    surface.note(&format!("> result: {}", clip_detail(lines[0], MAX_TOOL_DETAIL_BYTES)));
    for line in lines.iter().skip(1).take(MAX_TOOL_RESULT_LINES - 1) {
        surface.note(&format!("> {}", clip_detail(line, MAX_TOOL_DETAIL_BYTES)));
    }
    if lines.len() > MAX_TOOL_RESULT_LINES {
        surface.note(&format!("> [{} more line(s) not shown]", lines.len() - MAX_TOOL_RESULT_LINES));
    }
}

/// The key of a model server, asked for only when the server wants one (the host keeps it in the person's keyring; a test gives a store in memory).
pub trait Keys: Send + Sync {
    /// The key stored for this endpoint, if there is one and the keyring can be asked.
    fn get(&self, addr: SocketAddr) -> Option<String>;
}

/// Where the conversation record of a session is kept.
pub enum RecordAt {
    /// A file of this computer: the component opens it, and `purge` removes it.
    File(std::path::PathBuf),
    /// A place the host opened (the record of a session that works on another computer is kept in the home of that computer); the host removes it.
    Place(Box<dyn lico_convo::Store>),
}

/// What the host gives a session that starts: the model server the person chose, an optional loopback tunnel address to connect to instead of `target.addr`, where the conversation record is kept, and an optional context working directory (`cwd`).
pub struct Begin {
    pub target: Target,
    pub connect_addr: Option<SocketAddr>,
    pub record: RecordAt,
    pub cwd: Option<String>,
}

/// One block of a tool's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnswerBlock {
    Text(String),
    Image { mime: String, data: String },
}

/// What a tool of the host answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Text(String),
    Blocks(Vec<AnswerBlock>),
}

/// What a local session needs of the host that runs it, for one session. The host implements it; the crate calls it from the thread that runs the session's turns.
pub trait Surface: Send + Sync + 'static {
    /// Starts: the target the person chose (the host also names the model in the session's status) and where the record is kept; an `Err` is the answer of the start.
    fn begin(&self) -> Result<Begin, &'static str>;
    /// What the record held when the session started, told once at a start that found something in it (M30-P02): a session opened from a record shows it.
    /// `times` says when each message was said (unix seconds), for the ones the record says it of.
    fn earlier(&self, _messages: &[Message], _times: &[Option<u64>]) {}
    /// Called when the worker takes an input up (`request_id`) and its turn starts: queued inputs keep the busy state accurate, and the host knows which of them wait no longer.
    fn turn_start(&self, _request_id: &str) {}
    /// A line of the host for the window (`[...]`); nothing when the session is gone.
    fn note(&self, text: &str);
    /// A line the model said.
    fn agent_line(&self, line: &str);
    /// The tools the host offers now, as definitions for a model (`vision`: true when the model accepts screenshots).
    fn tools(&self, vision: bool) -> Vec<ToolDef>;
    /// Runs a tool of the host for the model. `Err` is a refusal in words the model reads.
    fn call(&self, name: &str, arguments: &Map<String, Value>, vision: bool) -> Result<Answer, String>;
    /// What one answer of the server used, when the server says it: the tokens the model read for the first time, those of the conversation it had read before, and those it wrote.
    fn used(&self, _fresh: u64, _again: u64, _out: u64) {}
    /// The end of a turn: the plain lines for the window, and everything the host does when a turn ends. `ok` is true for a finished or waiting turn, false for every other end.
    fn finish(&self, ok: bool, lines: &[String]);
}

/// The adapter of the kind `local`, with the place the keys are kept.
pub struct Local {
    keys: Arc<dyn Keys>,
}

impl Local {
    pub fn new(keys: Arc<dyn Keys>) -> Local {
        Local { keys }
    }

    /// Whether the person's choices are enough to make a session: a target with a model.
    pub fn accepts(&self, target: Option<&Target>) -> Result<(), &'static str> {
        match target {
            Some(t) if !t.model.is_empty() => Ok(()),
            _ => Err("bad_request"),
        }
    }

    /// Starts the session's work (also after a restart or a resume): opens the record, starts the thread that runs the turns and returns the handle the host keeps.
    pub fn start(&self, surface: Arc<dyn Surface>) -> Result<Box<dyn Link>, &'static str> {
        let Begin { target, connect_addr, record, cwd } = surface.begin()?;
        let connect_addr = connect_addr.unwrap_or(target.addr);
        // a record in a place of the host is the only place the conversation is kept in, so each line says when it was said; the file of this computer has the log beside it
        let timed = matches!(record, RecordAt::Place(_));
        let (path, found) = match record {
            RecordAt::File(path) => (Some(path.clone()), Convo::open(&path)),
            RecordAt::Place(store) => (None, Convo::open_in(store)),
        };
        let (convo, opened) = match found {
            Ok(done) => done,
            Err(e) => {
                surface.note(&format!("[the conversation record cannot be opened: {}]", describe(&e)));
                return Err("bad_request");
            }
        };
        if opened.repaired_bytes > 0 {
            surface.note(&format!("[the last, unfinished message of the record ({} bytes) was cut off]", opened.repaired_bytes));
        }
        if opened.loaded > 0 {
            surface.earlier(convo.messages(), convo.times());
        }
        let opts = Arc::new(Mutex::new(model::RuntimeOpts {
            effort: target.effort.clone(),
            enable_thinking: target.enable_thinking,
            response_format: target.response_format.clone(),
        }));
        let vision_override = target.vision;
        let (cancel, closing) = (http::Cancel::new(), Arc::new(AtomicBool::new(false)));
        let (tx, rx) = mpsc::sync_channel::<Job>(QUEUE);
        let model = model::HostModel::new(target, connect_addr, cwd, self.keys.clone(), cancel.clone(), surface.clone(), opts.clone());
        let worker = Worker { surface, convo, timed, model, cancel: cancel.clone(), closing: closing.clone() };
        std::thread::Builder::new().name("local-session".into()).spawn(move || worker.run(rx)).map_err(|_| "busy")?;
        Ok(Box::new(Handle { tx: Some(tx), cancel, closing, path, vision_override, opts }))
    }
}

struct Job {
    request_id: String,
    text: String,
    images: Vec<InputImage>,
}

struct Handle {
    tx: Option<SyncSender<Job>>,
    /// Ends the turn that runs.
    cancel: http::Cancel,
    /// The session ends: the worker takes no other turn.
    closing: Arc<AtomicBool>,
    /// The record when it is a file of this computer.
    path: Option<std::path::PathBuf>,
    vision_override: Option<bool>,
    opts: Arc<Mutex<model::RuntimeOpts>>,
}

impl Link for Handle {
    fn send_input(&mut self, request_id: &str, text: &str) -> Result<(), &'static str> {
        self.send_input_with_images(request_id, text, Vec::new())
    }
    fn takes_images(&self) -> bool {
        self.vision_override != Some(false)
    }
    fn send_input_with_images(&mut self, request_id: &str, text: &str, images: Vec<InputImage>) -> Result<(), &'static str> {
        if !images.is_empty() && !self.takes_images() {
            return Err("attachment_unsupported");
        }
        match self.tx.as_ref().ok_or("session_disconnected")?.try_send(Job { request_id: request_id.to_string(), text: text.to_string(), images }) {
            Ok(()) => Ok(()),
            Err(mpsc::TrySendError::Full(_)) => Err("busy"),
            Err(mpsc::TrySendError::Disconnected(_)) => Err("session_disconnected"),
        }
    }
    fn stop(&mut self) {
        self.closing.store(true, Ordering::SeqCst); // before the cancel: the worker clears that one after each turn, and looks at this one then
        self.cancel.cancel();
        self.tx = None; // the worker ends after the turn it is in (which the cancel ends) and does not wait for more
    }
    fn interrupt(&mut self) -> Result<(), &'static str> {
        self.cancel.cancel();
        Ok(())
    }
    fn purge(&mut self) {
        if let Some(path) = &self.path {
            let _ = std::fs::remove_file(path);
        }
    }
    fn choose(&mut self, _token: &str, what: &str, value: &str) -> Result<(), &'static str> {
        if what == "effort" && !value.is_empty() && value.len() <= 16 && value.bytes().all(|b| b.is_ascii_lowercase()) {
            self.opts.lock().unwrap().effort = Some(value.to_string());
            return Ok(());
        }
        Err("option_unavailable")
    }
}

fn describe(e: &lico_convo::Error) -> String {
    match e {
        lico_convo::Error::Corrupt { line } => format!("line {line} is damaged"),
        lico_convo::Error::NotOwnerOnly => "the file can be read by others".into(),
        lico_convo::Error::NotARegularFile => "it is not a regular file".into(),
        lico_convo::Error::Full => "it is full".into(),
        lico_convo::Error::Held => "another Lico has this conversation open, or the connection to it was just lost (try again in a minute)".into(),
        lico_convo::Error::Away => "the computer it is kept on does not answer".into(),
        lico_convo::Error::Changed => "another Lico wrote to it since (close this conversation and open it again)".into(),
        lico_convo::Error::NoRoom => "the disk it is kept on is full".into(),
        other => format!("{other:?}"),
    }
}

struct Worker {
    surface: Arc<dyn Surface>,
    convo: Convo,
    /// The lines of the record say when they were said.
    timed: bool,
    model: model::HostModel,
    cancel: http::Cancel,
    closing: Arc<AtomicBool>,
}

struct Clock<'a> {
    cancel: &'a http::Cancel,
    started: Instant,
}

impl Env for Clock<'_> {
    fn cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}

struct Record<'a>(&'a mut Convo, bool);

impl RecordPort for Record<'_> {
    fn append(&mut self, m: &Message) -> Result<(), String> {
        let at = self.1.then(|| SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs()));
        self.0.append_at(m, at).map_err(|e| describe(&e))
    }
}

/// The host's tools for the loop: the same operations and approvals the other sessions have. The tools that need no approval answer at once, every other tool leaves its card on the
/// session's row and answers that it is pending, which ends the turn (the decision comes back as a message).
struct Tools {
    surface: Arc<dyn Surface>,
    vision: bool,
    max_images: usize,
}

impl ToolPort for Tools {
    fn call(&mut self, call: &ToolCall) -> ToolOutcome {
        let Some(arguments) = call.arguments.as_object() else { return ToolOutcome::Refused("error: the arguments must be a JSON object".into()) };
        match self.surface.call(&call.name, arguments, self.vision) {
            Ok(Answer::Text(text)) => {
                let pending = serde_json::from_str::<Value>(&text).ok().is_some_and(|v| v["status"] == json!("pending"));
                if pending { ToolOutcome::Waiting(text) } else { ToolOutcome::Done(text) }
            }
            Ok(Answer::Blocks(_)) if !self.vision => {
                ToolOutcome::Refused("error: this tool returned an image or non-text block, which this text-only Local LLM session cannot see; do NOT describe or guess any screen, image, or path from it".into())
            }
            Ok(Answer::Blocks(blocks)) => {
                let mut texts = Vec::new();
                let mut images = Vec::new();
                for b in blocks {
                    match b {
                        AnswerBlock::Text(t) => texts.push(t),
                        AnswerBlock::Image { mime, data } => {
                            if images.len() < self.max_images {
                                images.push(ImagePart { mime, data });
                            }
                        }
                    }
                }
                let text = texts.join("\n");
                if images.is_empty() {
                    ToolOutcome::Done(text)
                } else {
                    ToolOutcome::DoneWithImages { text, images }
                }
            }
            Err(error) => ToolOutcome::Refused(error),
        }
    }
}

impl Worker {
    fn run(mut self, rx: Receiver<Job>) {
        while let Ok(job) = rx.recv() {
            if self.closing.load(Ordering::SeqCst) {
                break;
            }
            self.turn(job);
            self.cancel.clear(); // a stop is for the turn it was asked in
        }
    }

    fn turn(&mut self, job: Job) {
        self.surface.turn_start(&job.request_id);
        self.model.ensure_prepared();
        let vision = self.model.vision_capable();
        let max_images = self.model.max_images();
        if !job.images.is_empty() {
            if !vision {
                self.surface.finish(false, &[
                    "[turn failed]".into(),
                    "[error] the model server does not report vision support; recreate with --vision to override".into(),
                ]);
                return;
            }
            if job.images.len() > max_images {
                self.surface.finish(false, &[
                    "[turn failed]".into(),
                    format!("[error] too many images attached ({}); this model allows at most {max_images}", job.images.len()),
                ]);
                return;
            }
        }
        let input = if job.images.is_empty() {
            Message::User(job.text)
        } else {
            Message::UserParts {
                text: job.text,
                images: job.images.into_iter().map(|i| ImagePart { mime: i.mime, data: i.data }).collect(),
            }
        };
        let config = Config { tools: self.surface.tools(vision), limits: Limits::default() };
        let mut history = self.convo.messages().to_vec();
        let mut tools = Tools { surface: self.surface.clone(), vision, max_images };
        let clock = Clock { cancel: &self.cancel, started: Instant::now() };
        let mut pending = String::new();
        let surface = self.surface.clone();
        let end = {
            let mut record = Record(&mut self.convo, self.timed);
            let mut ports = Ports { model: &mut self.model, tools: &mut tools, record: &mut record, env: &clock };
            run_turn(&mut ports, &mut history, input, &config, &mut |out| match out {
                Out::Text(piece) => {
                    pending.push_str(&piece);
                    while let Some(at) = pending.find('\n') {
                        let line: String = pending.drain(..=at).collect();
                        surface.agent_line(line.trim_end_matches(['\n', '\r']));
                    }
                }
                Out::Thinking => {}
                Out::Tool { name, arguments, result, outcome, .. } => {
                    if !pending.is_empty() {
                        let line = std::mem::take(&mut pending);
                        surface.agent_line(line.trim_end_matches(['\n', '\r']));
                    }
                    let how = match outcome {
                        Outcome::Done => "done",
                        Outcome::Waiting => "waiting for the person",
                        Outcome::Refused => "refused",
                    };
                    emit_tool_details(&surface, &name, how, &arguments, &result);
                }
            })
        };
        if !pending.is_empty() {
            self.surface.agent_line(pending.trim_end_matches(['\n', '\r']));
        }
        self.finish(&end);
    }

    /// What the window shows when a turn ends: the host is given the end lines and does the same steps as for the provider adapters (the peer reply, the idle state, the deferred replies, the notice).
    fn finish(&self, end: &TurnEnd) {
        let ok = matches!(end, TurnEnd::Finished(_) | TurnEnd::Waiting);
        self.surface.finish(ok, &end_lines(end, &self.model.target));
    }
}

/// The lines for the end of a turn: a plain word for what happened, and for a failure what the person can do about it.
fn end_lines(end: &TurnEnd, target: &Target) -> Vec<String> {
    let endpoint = match &target.ssh_host {
        Some(host) => format!("{host} ({})", target.addr),
        None => target.addr.to_string(),
    };
    let failure = |f: &lico_llm_wire::Failure| -> Vec<String> {
        use lico_llm_wire::FailureKind as K;
        let first = match f.kind {
            K::KeyNeeded if target.ssh_host.is_some() => "[error] the remote server wants a key; only keyless remote servers are supported over SSH".to_string(),
            K::KeyNeeded => format!("[error] the server wants a key; store one with: lico local-key set {endpoint}"),
            K::ModelMissing => format!("[error] the server has no model {}; make a new session with another model", target.model),
            K::ContextTooLong => "[error] the conversation is longer than the model's window; start a new session or choose a larger window".to_string(),
            K::Busy => "[error] the server is busy; send the message again in a moment".to_string(),
            _ => "[error] the server refused the request".to_string(),
        };
        let mut lines = vec!["[turn failed]".to_string(), first];
        if !f.message.is_empty() {
            lines.push(format!("[server] {}", f.message));
        }
        lines
    };
    match end {
        TurnEnd::Finished(StopReason::Length) => vec!["[turn completed] the answer reached the length the server allows".into()],
        TurnEnd::Finished(_) => vec!["[turn completed]".into()],
        TurnEnd::Waiting => vec!["[waiting for the person]".into()],
        TurnEnd::Cancelled => vec!["[turn stopped]".into()],
        TurnEnd::Limit(kind) => vec![format!(
            "[turn stopped] {}",
            match kind {
                LimitKind::Rounds => "the limit of 8 rounds for one message was reached",
                LimitKind::CallsPerTurn => "the limit of 16 tool calls for one message was reached",
                LimitKind::Time => "the limit of 10 minutes for one message was reached",
                LimitKind::AnswerSize => "the answer was longer than 256 KiB",
            }
        )],
        TurnEnd::Failed(Failed::Model(f)) | TurnEnd::Failed(Failed::Stream(StreamError::Server(f))) => failure(f),
        TurnEnd::Failed(Failed::Stream(StreamError::Truncated)) => vec!["[turn failed]".into(), "[error] the answer was cut; nothing was run".into()],
        TurnEnd::Failed(Failed::Stream(StreamError::Malformed(_))) => vec!["[turn failed]".into(), "[error] the server's answer was not understood; nothing was run".into()],
        TurnEnd::Failed(Failed::Stream(StreamError::TooLarge)) => vec!["[turn failed]".into(), "[error] the server's answer was too large; nothing was run".into()],
        TurnEnd::Failed(Failed::Port(ModelError::Gone)) => vec!["[turn failed]".into(), format!("[error] no server at {endpoint}; the next message tries again")],
        TurnEnd::Failed(Failed::Port(ModelError::Timeout)) => vec!["[turn failed]".into(), "[error] the server did not answer in time".into()],
        TurnEnd::Failed(Failed::Port(ModelError::TooBig { needed, window })) => {
            vec!["[turn failed]".into(), format!("[error] this message needs about {needed} tokens and the window is {window}; send a shorter one")]
        }
        TurnEnd::Failed(Failed::Port(ModelError::Cancelled)) => vec!["[turn stopped]".into()],
        TurnEnd::Failed(Failed::Port(ModelError::Failure(f))) => failure(f),
        TurnEnd::Failed(Failed::Port(ModelError::Other(e))) => vec!["[turn failed]".into(), format!("[error] {e}")],
        TurnEnd::Failed(Failed::Record(e)) => vec!["[turn failed]".into(), format!("[error] the conversation record could not be written: {e}")],
    }
}
