//! The conversation with `agy acp` as a state machine with no input or output of its own: what comes in (the start, an input of the person, a message of the program, the end of its
//! output, the clock) goes in as a call, and what is to happen comes out as effects that the shell (`lib.rs`) applies to the process and to the session. That keeps the order of the
//! protocol testable without a process: nothing is sent before `initialize` is answered, a conversation is opened (`session/new`, or `session/resume` and `session/load` for a stored
//! one) before the first prompt, an input that is to join the turn that runs is sent into it as soon as the program can take it (M31-P07u) and any other waits for the end of that turn, and a
//! request that must be answered has a deadline.

use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use super::map::{Approval, Mapper, Rec};
use lico_driver::InputImage;
use lico_text::lines;

#[path = "handed.rs"]
mod handed;
#[path = "shorter.rs"]
mod shorter;

use crate::lives::Lives;
use shorter::{compacts, Shorter};
#[cfg(test)]
pub(crate) use shorter::{ALONE, ENDS, SETTLES, THINKS};

/// The version of the Agent Client Protocol this host speaks (the record `capabilities.json` pins it).
pub const PROTOCOL: u64 = 1;
/// How long `initialize` may take, and how long opening a conversation may take (a stored one is read from disk).
pub const INIT_WAIT: Duration = Duration::from_secs(20);
pub const OPEN_WAIT: Duration = Duration::from_secs(60);
/// How long an idle swarm/helper turn stays quiet after an answer before being treated as resting (M33-P99).
pub(crate) const SWARM_REST_SETTLE: Duration = Duration::from_secs(2);
/// Maximum queued non-`/compact` inputs promoted to join per rest cycle, preventing unbounded replay bursts (M33-P99).
pub(crate) const MAX_REST_PROMOTE: usize = 4;

/// What is to be done; the shell applies the effects in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// A message for the program.
    Send(Value),
    /// A line of the transcript.
    Rec(Rec),
    /// An input of the person was written to the program, the program has taken it up, or it failed.
    Submitted(String),
    Observed(String),
    Failed(String),
    /// The id of the conversation (to be kept, so that a restart can bring it back) and the model the program names.
    Session(String),
    Model(String),
    /// What the turn has used so far, as the program counts it (M31-P07d): the tokens read (with those read from and written to its cache) and the tokens written.
    /// The tokens of the turn so far: everything the model read, how much of it came from the cache, and what it wrote.
    Usage { input: u64, again: u64, output: u64 },
    /// What the conversation holds and the size of its window, as the program says it (M31-P07f; 0: it does not know).
    Fill { used: u64, size: u64 },
    /// A turn ended: how (`ok` only for a turn that was completed), and whether another input is already going out.
    Turn { ok: bool, more: bool },
    /// The words of one input went into the turn that runs (M31-P07u): the program closed the earlier prompt and goes on under the later one, so there is one input less and no end of a turn.
    Joined,
    /// A `/compact` made the conversation its gist, and the program wrote the sign of it (M36-P08): how much it holds now comes with the next answer (M31-P07v).
    Compacted,
    /// A `/compact` was answered, and no sign came of it (M36-P08): the conversation is as it was. `blind`: no sign can be seen here, so nobody knows.
    NotCompacted { blind: bool },
    /// The conversation was made short for the host (`Conn::shorten`), or, without `done`, is as it was. `open`: a turn runs. The host says in the same step how it goes on (`Applied::lead`).
    Shortened { done: bool, open: bool },
    /// A prompt is answered that was no input, or gave way to one: no turn ended, and no words of anybody joined.
    Passed,
    /// An input was not sent as a prompt of its own and will not be: a `/compact` that a short conversation has no use for, or words of the host that another one carries.
    Unsent(String),
    /// A permission request that waits for the person (only when the conversation was made to ask).
    Approval(Approval),
    /// What the program offers for its model and its effort, and what it runs on (M25-P14): from the answer that opened the conversation.
    Offer(lico_offered::Offered),
    /// The conversation is open, a new one or an earlier one: from here on the program takes prompts (M36-P01).
    Open,
    /// The commands of the conversation, which the program says after it is open and again when they change (M31-P07y).
    Commands(Vec<lico_offered::Command>),
    /// The answer of the program to a switch of the model or of the effort (`what` is `model` or `effort`, `value` what was asked): the host call waits for `token`.
    Chosen { token: String, what: String, value: String, result: Result<Value, String> },
    /// The turn is open and the agent works at nothing: it waits for these tool calls, which run in the background (M31-P10): the number of each and what it is. None: it works again, or the turn ends.
    Rests(Vec<(String, String)>),
    /// The turn stays open while swarm/helpers live with zero open tool calls and the model has settled (M33-P99).
    SwarmRests(bool),
    /// The connection cannot go on: the program is ended.
    Fatal,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Idle,
    Init,
    Opening,
    Ready,
    Dead,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    New,
    Resume,
    Load,
}

impl Way {
    fn method(self) -> &'static str {
        match self {
            Way::New => "session/new",
            Way::Resume => "session/resume",
            Way::Load => "session/load",
        }
    }
}

/// An input that was taken and not yet sent. `joins`: it is to go into the turn that runs, and not to wait for its end.
struct Waiting {
    request_id: String,
    text: String,
    joins: bool,
    pictures: Vec<InputImage>,
}

impl Waiting {
    fn compacts(&self) -> bool {
        compacts(&self.text)
    }
}

/// A prompt that was sent and not yet answered.
struct Flight {
    /// The id of the request, and the words, kept until the program took them (it refuses a prompt while a permission waits, and the words are then sent again).
    id: Value,
    text: String,
    request_id: String,
    observed: bool,
    /// Its pictures, for the same reason; let go as soon as the program took the prompt up.
    pictures: Vec<InputImage>,
    /// The note this prompt carried (M25-P39): given back when the program refused the prompt, which then was never in its conversation.
    note: Option<String>,
}

/// Whether a message of the program shows that it took the prompt up: a word, a thought, a plan or a tool call of the turn, or a permission request. The updates of the session
/// itself (the commands it offers, the usage, the mode) arrive right after `session/new`, when the first prompt may already be out, and prove nothing about it.
fn took_up(message: &Value) -> bool {
    match message.get("method").and_then(Value::as_str) {
        Some("session/request_permission") => true,
        Some("session/update") => {
            let kind = message.get("params").and_then(|p| p.get("update")).and_then(|u| u.get("sessionUpdate")).and_then(Value::as_str);
            matches!(kind, Some("agent_message_chunk" | "agent_thought_chunk" | "plan" | "tool_call" | "tool_call_update"))
        }
        _ => false,
    }
}

/// The tokens of the turn so far, when a message of the program is a usage update that counts them (`_meta.antigravity.turnUsage` of agy 1.6.4; an update without it, as the one right
/// after the conversation is opened, says nothing).
pub(crate) fn usage_of(message: &Value) -> Option<(u64, u64, u64)> {
    let update = message.get("params").filter(|_| message.get("method").and_then(Value::as_str) == Some("session/update"))?.get("update")?;
    let turn = update.pointer("/_meta/antigravity/turnUsage").filter(|_| update.get("sessionUpdate").and_then(Value::as_str) == Some("usage_update"))?;
    let count = |key: &str| turn.get(key).and_then(Value::as_u64).unwrap_or(0);
    let input = count("inputTokens").saturating_add(count("cachedReadTokens")).saturating_add(count("cachedWriteTokens"));
    turn.get("inputTokens").and(turn.get("outputTokens")).map(|_| (input, count("cachedReadTokens"), count("outputTokens")))
}

/// What the conversation holds and the size of its window, when a message of the program is a usage update (`used` and `size` of ACP).
pub(crate) fn fill_of(message: &Value) -> Option<(u64, u64)> {
    let update = update_of(message, "usage_update")?;
    let said = |key: &str| update.get(key).and_then(Value::as_u64).unwrap_or(0);
    Some((said("used"), said("size")))
}

/// The update of the conversation that this message is, when it is one of `kind`.
pub(crate) fn update_of<'a>(message: &'a Value, kind: &str) -> Option<&'a Value> {
    let update = message.get("params").filter(|_| message.get("method").and_then(Value::as_str) == Some("session/update"))?.get("update")?;
    (update.get("sessionUpdate").and_then(Value::as_str) == Some(kind)).then_some(update)
}

pub struct Conn {
    mapper: Mapper,
    phase: Phase,
    next_id: u64,
    cwd: String,
    /// The conversation to bring back, as the registry kept it.
    stored: Option<String>,
    can_resume: bool,
    can_load: bool,
    way: Way,
    open_id: Option<Value>,
    queue: VecDeque<Waiting>,
    /// The turn that runs: one prompt, and for the moment until the program closes the earlier one, the one that joins it.
    flights: Vec<Flight>,
    /// The program refused to take words into its turn: they are tried again when it goes on.
    refused: bool,
    deadline: Option<(Instant, &'static str)>,
    /// The permission requests that wait for the person.
    held: Vec<Approval>,
    /// The switches sent and not yet answered: the id of the request -> (token, what, value).
    choosing: HashMap<String, (String, String, String)>,
    /// What the host tells the program of where it is (M25-P39): it goes once, in front of the words of the first prompt after this start, as a block of embedded context (the program has no
    /// start note of its own that the host may set, and a note it was given stays in its conversation).
    note: Option<String>,
    /// Whether the program said in its `initialize` reply that it takes embedded context in a prompt (`promptCapabilities.embeddedContext`): the protocol lets a block of it be sent only then.
    can_embed: bool,
    /// Whether it said that it takes a picture in a prompt (`promptCapabilities.image`).
    can_see: bool,
    /// The MCP servers the program is given when it opens the conversation (M25-P40): the stdio entries it starts itself (`name`, `command`, `args`, `env`). None for a session that is offered no tool.
    servers: Vec<Value>,
    /// The version of the program that speaks (`clientInfo.version` of `initialize`): the host's, given by the host (`Begin::client_version`); a component that read its own would tell the program the version of the component.
    client_version: &'static str,
    /// What `Effect::Rests` said last.
    rests: usize,
    /// When an idle swarm/helper turn finishes settling as resting (M33-P99).
    rest_at: Option<Instant>,
    /// Whether the swarm/helper turn is currently settled as resting.
    settled_rest: bool,
    /// What `Effect::SwarmRests` said last.
    swarm_rested: bool,
    /// What would end with the program.
    lives: Lives,
    /// A `/compact` that is out, or to go out.
    shorter: Shorter,
}

impl Conn {
    pub fn new(cwd: String, stored: Option<String>, ask: bool) -> Conn {
        Conn {
            mapper: Mapper::new(ask),
            phase: Phase::Idle,
            next_id: 0,
            cwd,
            stored,
            can_resume: false,
            can_load: false,
            way: Way::New,
            open_id: None,
            queue: VecDeque::new(),
            flights: Vec::new(),
            refused: false,
            deadline: None,
            held: Vec::new(),
            choosing: HashMap::new(),
            note: None,
            can_embed: false,
            can_see: false,
            servers: Vec::new(),
            client_version: "",
            rests: 0,
            rest_at: None,
            settled_rest: false,
            swarm_rested: false,
            lives: Lives::default(),
            shorter: Shorter::default(),
        }
    }

    /// The version of the program that speaks, for `clientInfo` of `initialize` (set before `start`).
    pub fn set_client_version(&mut self, version: &'static str) {
        self.client_version = version;
    }

    /// The servers for `session/new`, `session/load` and `session/resume` of this start (`agy::bot_server`).
    pub fn set_servers(&mut self, servers: Vec<Value>) {
        self.servers = servers;
    }

    /// The note for the first prompt after this start (`bots::note_for_agy`): one line, which the reader of the program's store cuts out of the words of the person again.
    pub fn set_note(&mut self, note: Option<String>) {
        self.note = note;
    }

    fn send(&mut self, out: &mut Vec<Effect>, message: Value) {
        self.mapper.host_message(&message);
        out.push(Effect::Send(message));
    }

    fn request(&mut self, out: &mut Vec<Effect>, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = json!(self.next_id);
        self.send(out, json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    pub fn start(&mut self, now: Instant) -> Vec<Effect> {
        let mut out = Vec::new();
        if self.phase != Phase::Idle {
            return out;
        }
        self.phase = Phase::Init;
        self.deadline = Some((now + INIT_WAIT, "initialize"));
        let params = json!({
            "protocolVersion": PROTOCOL,
            "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
            "clientInfo": {"name": "lico", "version": self.client_version},
        });
        self.request(&mut out, "initialize", params);
        out
    }

    /// An input that is a turn of its own: it waits behind the turn that is running, and behind the opening of the conversation.
    pub fn input(&mut self, request_id: &str, text: &str) -> Vec<Effect> {
        self.take(request_id, text, false, Vec::new())
    }

    /// An input that goes into the turn that runs, so that an agent that waits for its own work hears the person at once (M31-P07u); with no turn, it begins one.
    /// Its pictures stand before the words, in their order (M33-P19).
    pub fn join(&mut self, request_id: &str, text: &str, pictures: Vec<InputImage>) -> Vec<Effect> {
        self.take(request_id, text, true, pictures)
    }

    fn take(&mut self, request_id: &str, text: &str, joins: bool, pictures: Vec<InputImage>) -> Vec<Effect> {
        let mut out = Vec::new();
        if self.phase == Phase::Dead {
            out.push(Effect::Failed(request_id.to_string()));
            return out;
        }
        self.shorter.heard |= !compacts(text);
        self.queue.push_back(Waiting { request_id: request_id.to_string(), text: text.to_string(), joins, pictures });
        self.pump(&mut out);
        self.say_rest(&mut out);
        out
    }

    /// Sends the next input when the program can take it. Into a turn that runs, that is when it took up the prompt before (two sent at once reach its model in any order) and waits for no
    /// permission (it refuses words then): both measured with agy 1.6.4.
    fn pump(&mut self, out: &mut Vec<Effect>) {
        if self.makes_way(out) {
            return;
        }
        let at = match self.flights.as_slice() {
            _ if self.phase != Phase::Ready => None,
            [] if self.lives.asks() => self.queue.iter().position(|waiting| self.may_answer(waiting)), // (the next words are the answer to its question)
            [] => Some(0),
            [running] if running.observed && self.held.is_empty() && !self.refused => {
                let rests = self.mapper.rests() > 0 || self.settled_rest;
                self.queue.iter().position(|waiting| waiting.joins || rests && !waiting.compacts())
            }
            _ => None,
        };
        let Some(Waiting { request_id, text, pictures, .. }) = at.and_then(|at| self.queue.remove(at)) else { return };
        self.rest_at = None;
        self.settled_rest = false;
        self.shorter.behind.retain(|id| *id != request_id);
        let mut blocks = Vec::with_capacity(pictures.len() + 2);
        if self.can_see {
            for picture in &pictures {
                let mut block = json!({"type": "image", "mimeType": picture.mime});
                block["data"] = Value::String(picture.data.clone());
                blocks.push(block);
            }
            blocks.push(json!({"type": "text", "text": text}));
        } else if pictures.is_empty() {
            blocks.push(json!({"type": "text", "text": text}));
        } else {
            blocks.push(json!({"type": "text", "text": format!("{text}\n[{} picture(s) came with this, and this agy takes none: say so]", pictures.len())}));
        }
        let note = self.note.take().filter(|_| self.can_embed);
        if let Some(note) = &note {
            blocks.insert(0, json!({"type": "resource", "resource": {"uri": lico_agy_store::NOTE_URI, "mimeType": "text/plain", "text": note}}));
        }
        let params = json!({"sessionId": self.session_id(), "prompt": blocks});
        let id = self.request(out, "session/prompt", params);
        self.lives.told(&text);
        if compacts(&text) {
            self.compact_is_out();
        }
        self.flights.push(Flight { id, text, request_id: request_id.clone(), observed: false, pictures, note });
        out.push(Effect::Submitted(request_id));
    }

    /// The answer to one of two prompts that are open (`at`): the program took the later one into its turn and closed the earlier, or it refused the later one, which then waits and is sent again.
    fn joined(&mut self, out: &mut Vec<Effect>, at: usize, message: &Value, cut: bool) {
        let failed = message.get("error").is_some_and(Value::is_object);
        let flight = self.flights.remove(at);
        let passes = flight.ours() || self.flights[0].ours() || at == 0 && self.shorter.lead.as_ref() == Some(&self.flights[0].request_id); // (nobody's words went into the turn)
        if failed && at == 1 {
            self.mapper.drop_request(&flight.id);
            if flight.ours() {
                self.again();
                self.refused = true;
                return;
            }
            self.note = flight.note.or(self.note.take());
            self.shorter.behind.push(flight.request_id.clone()); // (it asks something, and these words were written before it did)
            self.queue.push_front(Waiting { request_id: flight.request_id, text: flight.text, joins: true, pictures: flight.pictures });
            self.refused = true;
            return;
        }
        if failed {
            self.mapper.agent_message(message, cut); // the turn before failed: that is said, and the later prompt goes on
        } else {
            self.mapper.drop_request(&flight.id); // the turn goes on: no line says that it ended
            self.mapper.flush();
        }
        self.drain_records(out);
        for taken in self.flights.iter_mut().filter(|f| !f.observed) {
            taken.observed = true;
            taken.pictures = Vec::new(); // the earlier prompt is closed because this one was taken
            if !taken.ours() {
                out.push(Effect::Observed(taken.request_id.clone()));
            }
        }
        out.push(if passes { Effect::Passed } else { Effect::Joined });
        self.pump(out);
    }

    /// The conversation, once it is open.
    pub fn conversation(&self) -> Option<&str> {
        self.stored.as_deref()
    }

    /// The inputs that were taken and that the program has not begun on.
    pub fn line(&self) -> Vec<String> {
        let sent = self.flights.iter().filter(|flight| !flight.observed && !flight.ours()).map(|flight| &flight.request_id);
        sent.chain(self.queue.iter().map(|waiting| &waiting.request_id)).cloned().collect()
    }

    fn session_id(&self) -> String {
        self.stored.clone().unwrap_or_default()
    }

    fn open(&mut self, out: &mut Vec<Effect>, now: Instant, way: Way) {
        self.phase = Phase::Opening;
        self.way = way;
        self.deadline = Some((now + OPEN_WAIT, way.method()));
        let mut params = json!({"cwd": self.cwd, "mcpServers": self.servers});
        let names: Vec<&Value> = self.servers.iter().filter_map(|server| server.get("name")).collect();
        if !names.is_empty() {
            params["_meta"] = json!({"antigravity": {"eagerMcpServers": names}}); // else agy 1.6.4 shows its model no tool of the server, only `call_mcp_tool` (measured, M31-P07t)
        }
        if way != Way::New {
            params["sessionId"] = json!(self.stored.clone().unwrap_or_default());
        }
        let id = self.request(out, way.method(), params);
        self.open_id = Some(id);
    }

    fn fatal(&mut self, out: &mut Vec<Effect>, line: &str) {
        self.phase = Phase::Dead;
        self.deadline = None;
        self.mapper.flush();
        self.drain_records(out);
        out.push(Effect::Rec(Rec::Note(line.to_string())));
        self.fail_queue(out); // no switch is open here: the deadlines are of the start and of the opening, and a switch is taken only when the conversation is open
        out.push(Effect::Fatal);
    }

    /// A switch that the program never answered (it ended first) is refused, so that the host call does not wait for the clock.
    fn end_choosing(&mut self, out: &mut Vec<Effect>) {
        let mut open: Vec<(String, String, String)> = self.choosing.drain().map(|(_, v)| v).collect();
        open.sort();
        out.extend(open.into_iter().map(|(token, what, value)| Effect::Chosen { token, what, value, result: Err("the program ended".to_string()) }));
    }

    /// A switch of the model (`what` is `model`) or of the effort (`effort`) to `value`, for the host call that waits on `token`. Only an idle, open conversation takes one; the program's own
    /// option is `model` or `thought_level`, and its answer to the request is what the host reads.
    pub fn choose(&mut self, token: &str, what: &str, value: &str) -> Vec<Effect> {
        let mut out = Vec::new();
        let config = match what {
            "model" => "model",
            "effort" => "thought_level",
            _ => return vec![Effect::Chosen { token: token.to_string(), what: what.to_string(), value: value.to_string(), result: Err("bad request".to_string()) }],
        };
        if self.phase != Phase::Ready || !self.flights.is_empty() {
            out.push(Effect::Chosen { token: token.to_string(), what: what.to_string(), value: value.to_string(), result: Err("busy".to_string()) });
            return out;
        }
        let params = json!({"sessionId": self.session_id(), "configId": config, "value": value});
        let id = self.request(&mut out, "session/set_config_option", params);
        self.choosing.insert(id.to_string(), (token.to_string(), what.to_string(), value.to_string()));
        out
    }

    /// The inputs that were taken and never written to the program did not reach it: they are failed, so that the person may send them again. (One that was written stays as it
    /// is: whether the program took it up is not known, and an ambiguous input is never sent a second time by the host.)
    fn fail_queue(&mut self, out: &mut Vec<Effect>) {
        out.extend(self.queue.drain(..).map(|waiting| Effect::Failed(waiting.request_id)));
    }

    fn drain_records(&mut self, out: &mut Vec<Effect>) {
        let mapped = self.mapper.take();
        out.extend(mapped.records.into_iter().map(|rec| Effect::Rec(self.of_nobody(rec))));
    }

    /// A message of the program, parsed. `cut` says that the reader cut a string of it.
    pub fn agent(&mut self, now: Instant, message: &Value, cut: bool) -> Vec<Effect> {
        let mut out = Vec::new();
        if self.phase == Phase::Dead || self.phase == Phase::Idle {
            return out;
        }
        // a stored conversation that `session/resume` could not bring back is tried with `session/load` before anything is said about it
        let refused_open = message.get("method").is_none() && message.get("error").is_some_and(Value::is_object) && message.get("id").is_some() && message.get("id") == self.open_id.as_ref();
        if self.phase == Phase::Opening && self.way == Way::Resume && self.can_load && refused_open {
            self.mapper.drop_request(message.get("id").unwrap());
            self.open(&mut out, now, Way::Load);
            return out;
        }
        if self.phase == Phase::Ready {
            self.lives.hears(message);
        }
        if self.ends_unsigned(&mut out, now, message) {
            return out;
        }
        let closes = message.get("id").filter(|_| self.flights.len() == 2 && message.get("method").is_none());
        if let Some(at) = closes.and_then(|id| self.flights.iter().position(|f| &f.id == id)) {
            self.joined(&mut out, at, message, cut);
            return out;
        }
        self.mapper.agent_message(message, cut);
        let mapped = self.mapper.take();
        let took_up = took_up(message);
        out.extend(usage_of(message).map(|(input, again, output)| Effect::Usage { input, again, output }));
        out.extend(fill_of(message).map(|(used, size)| Effect::Fill { used, size }));
        out.extend(update_of(message, "available_commands_update").map(|u| Effect::Commands(lico_offered::commands_of_agy(u))));
        out.extend(mapped.records.into_iter().map(|rec| Effect::Rec(self.of_nobody(rec))));
        for approval in mapped.approvals {
            self.held.push(approval.clone());
            out.push(Effect::Approval(approval));
        }
        for response in mapped.responses {
            self.send(&mut out, response);
        }
        if took_up {
            if let [flight] = self.flights.as_mut_slice() { // with two open, what is said may still be of the earlier one
                if !std::mem::replace(&mut flight.observed, true) {
                    flight.pictures = Vec::new();
                    if !flight.ours() {
                        out.push(Effect::Observed(flight.request_id.clone()));
                    }
                }
            }
            self.refused = false;
            self.pump(&mut out);
        }
        self.says_after_it(&mut out, now, message);
        for answered in mapped.answered {
            if self.phase == Phase::Dead {
                break;
            }
            self.answered(&mut out, now, &answered.method, &answered.id, (answered.failed, &answered.reason), &answered.result);
        }
        if self.flights.is_empty() && self.phase != Phase::Dead {
            self.mapper.flush(); // words after the end of a turn are not held back for the next one
            self.drain_records(&mut out);
        }
        if self.can_swarm_rest() {
            if !self.settled_rest {
                self.rest_at.get_or_insert(now + SWARM_REST_SETTLE);
            }
        } else {
            self.rest_at = None;
            if !self.mapper.has_answered() || self.flights.is_empty() || self.mapper.rests() > 0 || !self.held.is_empty() || self.lives.asks() {
                self.settled_rest = false;
            }
        }
        self.say_rest(&mut out);
        out
    }

    fn answered(&mut self, out: &mut Vec<Effect>, now: Instant, method: &str, id: &Value, (failed, reason): (bool, &str), result: &Value) {
        match (self.phase, method) {
            (Phase::Init, "initialize") => {
                self.deadline = None;
                if failed {
                    return self.fatal(out, "[error] agy did not start its conversation protocol");
                }
                if result.get("protocolVersion").and_then(Value::as_u64) != Some(PROTOCOL) {
                    let seen = result.get("protocolVersion").map_or("none".to_string(), |v| lico_text::clip(&lico_text::sanitize(&v.to_string()), 20));
                    return self.fatal(out, &format!("[error] agy speaks protocol version {seen}; this Lico speaks {PROTOCOL}"));
                }
                let caps = result.get("agentCapabilities");
                self.can_load = caps.and_then(|c| c.get("loadSession")).and_then(Value::as_bool) == Some(true);
                self.can_embed = caps.and_then(|c| c.get("promptCapabilities")).and_then(|p| p.get("embeddedContext")).and_then(Value::as_bool) == Some(true);
                self.can_see = caps.and_then(|c| c.pointer("/promptCapabilities/image")).and_then(Value::as_bool) == Some(true);
                self.can_resume = caps.and_then(|c| c.get("sessionCapabilities")).and_then(|c| c.get("resume")).is_some_and(|r| !r.is_null());
                let way = match (&self.stored, self.can_resume, self.can_load) {
                    (None, _, _) => Way::New,
                    (Some(_), true, _) => Way::Resume,
                    (Some(_), false, true) => Way::Load,
                    (Some(_), false, false) => return self.fatal(out, "[error] this agy cannot bring an earlier conversation back; start a new session"),
                };
                self.open(out, now, way);
            }
            (Phase::Opening, m) if m == self.way.method() && Some(id) == self.open_id.as_ref() => {
                self.deadline = None;
                if failed {
                    let line = if self.way == Way::New { "[error] agy could not start a conversation" } else { "[error] agy could not bring this conversation back; start a new session" };
                    return self.fatal(out, line);
                }
                if self.way == Way::New {
                    let Some(session) = result.get("sessionId").and_then(Value::as_str).filter(|id| lico_util::shape::valid_provider_session(id)) else {
                        return self.fatal(out, "[error] agy gave no usable conversation id");
                    };
                    self.stored = Some(session.to_string());
                    out.push(Effect::Session(session.to_string()));
                    if let Some(model) = result.get("models").and_then(|m| m.get("currentModelId")).and_then(Value::as_str) {
                        let model = lico_text::clip(&lico_text::sanitize(model), 60);
                        if !model.is_empty() {
                            out.push(Effect::Model(model));
                        }
                    }
                }
                let offered = lico_offered::from_agy(result); // a result without the options (an older program, a resumed conversation) offers nothing and the window says so
                if offered.ready {
                    out.push(Effect::Offer(offered));
                }
                self.phase = Phase::Ready;
                out.push(Effect::Open);
                self.pump(out);
            }
            (Phase::Ready, "session/set_config_option") => {
                if let Some((token, what, value)) = self.choosing.remove(&id.to_string()) {
                    let result = if failed { Err(if reason.is_empty() { "refused".to_string() } else { reason.to_string() }) } else { Ok(result.clone()) };
                    out.push(Effect::Chosen { token, what, value, result });
                }
            }
            (Phase::Ready, "session/prompt") => {
                let Some(flight) = self.flights.pop() else { return };
                let ok = !failed && result.get("stopReason").and_then(Value::as_str) == Some("end_turn");
                if result.get("stopReason").and_then(Value::as_str) == Some("cancelled") {
                    self.lives.cancelled();
                }
                if !flight.observed && !flight.ours() {
                    if failed {
                        self.note = flight.note; // the program never took the prompt up, so it never had the note: the next prompt carries it
                    }
                    out.push(if failed { Effect::Failed(flight.request_id) } else { Effect::Observed(flight.request_id) }); // an input the program refused was never taken up
                }
                self.compact_ends(out, ok);
            }
            _ => {}
        }
    }

    fn end_turn(&mut self, out: &mut Vec<Effect>, ok: bool) {
        self.held.clear(); // a request the turn left unanswered is over with it: the program does not wait for it any more
        self.mapper.forget_pending();
        self.refused = false;
        self.rest_at = None;
        self.settled_rest = false;
        (self.shorter.failed, self.shorter.heard, self.shorter.stops) = (false, false, false);
        self.mapper.turn_over();
        self.say_rest(out);
        let asks = self.lives.asks(); // (its question ended the turn, and the person answers it)
        out.push(Effect::Turn { ok, more: self.queue.iter().any(|waiting| !asks || self.may_answer(waiting)) });
        self.pump(out);
    }

    fn can_swarm_rest(&self) -> bool {
        self.phase == Phase::Ready
            && self.flights.len() == 1
            && self.flights[0].observed
            && self.held.is_empty()
            && self.mapper.has_answered()
            && self.mapper.rests() == 0
            && self.lives.holds()
            && !self.lives.asks()
            && !self.shorter.out.as_ref().is_some_and(|s| s.ours)
            && self.shorter.told.is_none()
    }

    /// Says when the agent begins to wait for its own work and when it stops. Its turn may stay open for days then, so what waited for the end of it joins now, paced to `MAX_REST_PROMOTE` per cycle (M33-P47, M33-P99).
    fn say_rest(&mut self, out: &mut Vec<Effect>) {
        if self.shorter.out.as_ref().is_some_and(|sent| sent.ours) || self.shorter.told.is_some() {
            return; // (the words of the host are no work, and what runs is as it was)
        }
        let rests = self.mapper.rests();
        let prev_rests = std::mem::replace(&mut self.rests, rests);
        let prev_swarm = std::mem::replace(&mut self.swarm_rested, self.settled_rest);
        if prev_rests != rests {
            out.push(Effect::Rests(self.mapper.running()));
        }
        if prev_swarm != self.settled_rest {
            out.push(Effect::SwarmRests(self.settled_rest));
        }
        let entered = (rests > 0 && prev_rests != rests) || (self.settled_rest && !prev_swarm);
        if entered {
            self.shorter.failed &= !std::mem::take(&mut self.shorter.heard); // (what was said since has its answer)
            for waiting in self.queue.iter_mut().filter(|waiting| !waiting.compacts()).take(MAX_REST_PROMOTE) {
                waiting.joins = true;
            }
            self.pump(out);
            self.say_rest(out);
        }
    }

    /// An answer of the person to a permission request that was put to them.
    pub fn answer(&mut self, request_id: &Value, allow: bool) -> Vec<Effect> {
        let mut out = Vec::new();
        let Some(at) = self.held.iter().position(|a| &a.request_id == request_id) else { return out };
        let approval = self.held.remove(at);
        if self.phase != Phase::Dead && self.mapper.waiting(request_id) {
            self.send(&mut out, super::map::answer(&approval, allow));
        }
        self.refused = false;
        self.pump(&mut out); // words that waited for this answer
        out
    }

    /// Ends the turn that runs (`session/cancel`, a notification): the program answers the prompt with `cancelled`, and the inputs that wait go on. The protocol asks for an answer to every
    /// permission that is open then: each is answered `cancelled`, which allows nothing.
    pub fn interrupt(&mut self) -> Vec<Effect> {
        let mut out = Vec::new();
        if self.phase != Phase::Ready || self.flights.is_empty() {
            return out;
        }
        let params = json!({"sessionId": self.session_id()});
        self.shorter.stops = true;
        self.send(&mut out, json!({"jsonrpc": "2.0", "method": "session/cancel", "params": params}));
        for approval in std::mem::take(&mut self.held) {
            if self.mapper.waiting(&approval.request_id) {
                self.send(&mut out, json!({"jsonrpc": "2.0", "id": approval.request_id, "result": {"outcome": {"outcome": "cancelled"}}}));
            }
        }
        out
    }

    /// A line of the program that could not be held or read: it is said in the transcript with its size.
    pub fn omitted(&mut self, bytes: usize) -> Vec<Effect> {
        if self.phase == Phase::Dead {
            return Vec::new();
        }
        vec![Effect::Rec(Rec::Note(lines::omitted_line(bytes)))]
    }

    /// The moment a request that must be answered runs out, if one is waiting.
    pub fn due(&self) -> Option<Instant> {
        self.deadline.map(|(at, _)| at).into_iter().chain(self.settles()).chain(self.shorter.seen).chain(self.rest_at).min()
    }

    pub fn expired(&mut self, now: Instant) -> Vec<Effect> {
        let mut out = Vec::new();
        if let Some((_, what)) = self.deadline.filter(|(at, _)| *at <= now) {
            self.fatal(&mut out, &format!("[error] agy did not answer {what} in time"));
        }
        if self.settles().is_some_and(|at| at <= now) {
            self.settled(&mut out, now);
        }
        if self.rest_at.is_some_and(|at| at <= now) {
            self.rest_at = None;
            if self.can_swarm_rest() {
                self.settled_rest = true;
                self.say_rest(&mut out);
            }
        }
        out
    }

    /// The output of the program ended: what was said and not yet written as a line is written.
    pub fn closed(&mut self) -> Vec<Effect> {
        let mut out = Vec::new();
        if self.phase == Phase::Dead {
            return out;
        }
        self.phase = Phase::Dead;
        self.deadline = None;
        self.rest_at = None;
        self.settled_rest = false;
        self.mapper.flush();
        self.drain_records(&mut out);
        self.fail_queue(&mut out);
        self.end_choosing(&mut out);
        out
    }
}
