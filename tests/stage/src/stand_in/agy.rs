//! `agy acp`, a server of the Agent Client Protocol: JSON lines, JSON-RPC 2.0. `initialize`, `session/new` and the refusals are as agy 1.5.28 answered them in a private empty home, the turns as
//! 1.6.4 was measured. The words of a prompt choose what it does:
//!
//! | Words | What happens |
//! |---|---|
//! | `fixture` | the turn of the file `--fixture`, with a wait for the answer to its permission request; an answer that is no allow ends it with a line that says so |
//! | `say:J` | the texts of the JSON list J, each one `agent_message_chunk` |
//! | `tool:J` | J is `{"tool", "arguments", "server", "fresh"}`: the program starts the stdio server the host gave it (`fresh`: again), speaks to it in the measured order, shows the call as a tool call of kind `other` with NO permission request, and says the answer; every line to and from the server is in `<received>.mcp` |
//! | `stop:J` | the turn ends with the result J (a JSON object), whatever reason it names |
//! | `model?` | `on: <family>/<level>`, what a switch left it on |
//! | `stall` | "stalling", then nothing until the file `<received>.end` is there or the host cancels; a prompt that comes meanwhile joins the turn |
//! | `background`, `background:N` | (it holds N tokens then) a command in the background, and the turn stays open until that ends (`<received>.end`) |
//! | `permission` | it asks for a permission, and goes on as with `stall` when it has the answer |
//! | `authfail`, `crash`, `hostile`, `fill:N` | the prompt fails; the program ends; far too much of everything; it holds N tokens |
//! | `/compact ...`, `question`, `leaves:T` | the conversation is made shorter, also in an open turn; it asks the person, and the next prompt is the answer; a tool call T that goes on when the turn has ended (`agy/shorter.rs`) |
//! | `helper` | it has begun a sub-agent, whose call ends at once |
//! | `This is a continuation of ...` | it opens the file named there and says the code in it; not with `--reads no` |
//! | anything else | the words back |
//!
//! `session/load` says again what the session said (the conversations are in `<received>.sessions`, so a new process knows them); `session/resume` does not. Files beside `--received`: `.die` ends
//! the program at its start, `.hang` leaves `initialize` without an answer, `.hold` keeps that answer back while it is there, `.refuse_new` refuses `session/new`. The first line of the log is `{"argv", "cwd", "env"}`, the last with names only. `--mark-home` writes
//! `$HOME/.gemini/antigravity-cli/started`, where the real program keeps its own state. `--version` and `usage --json` answer as the real ones.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::process::{exit, Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::parts::{as_given, continuation, exists, held_back, lines_of_input, out, uuid, Args, Log};

mod shorter;

use shorter::Went;

const VERSION: &str = "1.5.28";
/// What `make all` gave.
const MADE: &str = "Duration: 1s\nCommand exited with code 0.\n\nCommand output:\nall is made\r\n";
/// The families of models as 1.5.28 lists them; an id is `<family>-<level>`, and a family without levels is itself an id. `xhigh` is not offered for Carbon.
const FAMILIES: [(&str, &str, &[&str]); 3] =
    [("gemini-4-neon", "Gemini 4 Neon", &["low", "medium", "high", "xhigh"]), ("gemini-4-carbon", "Gemini 4 Carbon", &["low", "medium", "high"]), ("gpt-sim-fixed", "GPT Sim Fixed", &[])];

fn level_name(level: &str) -> &str {
    match level {
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        _ => "Extra high",
    }
}

fn levels_of(family: &str) -> Option<&'static [&'static str]> {
    FAMILIES.iter().find(|(id, ..)| *id == family).map(|(.., levels)| *levels)
}

struct Agy {
    args: Args,
    received: String,
    input: Receiver<String>,
    log: Log,
    fixture: Value,
    /// What every conversation said.
    sessions: Value,
    /// The family and the level each runs on: a new process starts at the defaults.
    config: HashMap<String, (String, String)>,
    /// The tool servers the host gave when it opened the session in this process, and the ones that were started.
    servers: HashMap<String, Value>,
    relays: HashMap<(String, String), Relay>,
    used: u32,
    /// The prompt that is answered when the turn ends.
    open: Value,
    /// A question of its own is open; and a command of a turn that was closed runs on.
    asks: bool,
    left: bool,
    /// A `/compact` was given to it; and the tokens it holds.
    shorter: bool,
    holds: i64,
    /// The summary that failed is tried again with the next question to the model.
    owes: bool,
    /// What runs with no turn: its conversation and its call; and what was read while it was at something else.
    timer: Option<(String, String)>,
    early: std::collections::VecDeque<Value>,
}

pub fn run(args: Vec<String>) {
    let args = Args(args);
    if args.has("--version") {
        return println!("{VERSION}");
    }
    if args.0.ends_with(&["usage".into(), "--json".into()]) {
        return println!("{}", usage());
    }
    let received = args.text("--received");
    let mut log = Log::open(&received);
    let mut names: Vec<String> = std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned()).collect();
    names.sort();
    log.line(&json!({"argv": args.0, "cwd": std::env::current_dir().unwrap(), "env": names}).to_string());
    if !received.is_empty() && exists(&format!("{received}.die")) {
        exit(1);
    }
    if args.has("--mark-home") {
        let place = std::path::Path::new(&std::env::var("HOME").unwrap()).join(".gemini/antigravity-cli");
        std::fs::create_dir_all(&place).unwrap();
        Log::open(place.join("started").to_str().unwrap()).line("1");
    }
    let fixture = args.get("--fixture").map_or(Value::Null, |path| serde_json::from_str(&std::fs::read_to_string(path).expect("the fixture")).unwrap());
    let mut agy = Agy {
        input: lines_of_input(),
        args,
        log,
        fixture,
        sessions: json!({}),
        received,
        config: HashMap::new(),
        servers: HashMap::new(),
        relays: HashMap::new(),
        used: 0,
        open: Value::Null,
        asks: false,
        left: false,
        shorter: false,
        holds: 13,
        owes: false,
        timer: None,
        early: Default::default(),
    };
    agy.sessions = agy.kept();
    while let Some(message) = agy.rests() {
        if message["method"].is_string() {
            agy.handle(&message);
        }
    }
    agy.relays.drain().for_each(|(_, relay)| relay.close());
}

/// `agy usage --json`, as 1.6.4 answers it.
fn usage() -> Value {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let bucket = |window: &str, left: f64, after: u64| json!({"id": window, "window": window, "remaining_fraction": left, "reset_time": stamp(now + after)});
    json!({"num_turns": 0, "command": {"name": "usage", "data": {"groups": [
        {"name": "Gemini Models", "buckets": [bucket("weekly", 0.86, 2 * 86400 + 14 * 3600 + 60), bucket("5h", 0.98, 4 * 3600 + 54 * 60 + 30)]},
        {"name": "Claude and GPT models", "buckets": [bucket("weekly", 0.0, 86400)]}]}}})
}

/// A unix time as `2026-12-26T10:00:00Z`.
fn stamp(at: u64) -> String {
    let (days, rest) = ((at / 86400) as i64, at % 86400);
    // the days since 0000-03-01 in eras of 400 years
    let z = days + 719_468;
    let (era, day) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let (date, month) = (of_year - (153 * month + 2) / 5 + 1, if month < 10 { month + 3 } else { month - 9 });
    format!("{:04}-{month:02}-{date:02}T{:02}:{:02}:{:02}Z", year + era * 400 + i64::from(month <= 2), rest / 3600, rest / 60 % 60, rest % 60)
}

fn send(mut message: Value) {
    message["jsonrpc"] = "2.0".into();
    out(&message);
}

fn refuse(id: &Value, code: i64, text: &str) {
    send(json!({"id": id, "error": {"code": code, "message": text}}));
}

fn update(session: &str, body: Value) {
    send(json!({"method": "session/update", "params": {"sessionId": session, "update": body}}));
}

fn chunk(session: &str, text: &str) {
    update(session, json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}));
}

impl Agy {
    // ---------------------------------------------------------------- what it reads and keeps

    fn within(&mut self, upto: Duration) -> Result<Value, RecvTimeoutError> {
        if let Some(message) = self.early.pop_front() {
            return Ok(message);
        }
        let raw = self.input.recv_timeout(upto)?;
        self.log.line(&raw);
        Ok(serde_json::from_str(&raw).unwrap_or(Value::Null))
    }

    fn next(&mut self) -> Option<Value> {
        self.within(Duration::from_secs(86400)).ok()
    }

    /// The next message when no turn runs. What ended meanwhile begins a turn of its own, which no prompt asked for.
    fn rests(&mut self) -> Option<Value> {
        loop {
            match self.within(Duration::from_millis(50)) {
                Ok(message) => return Some(message),
                Err(RecvTimeoutError::Timeout) => self.wakes(),
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    fn beside(&self, name: &str) -> String {
        format!("{}.{name}", self.received)
    }

    /// The conversations of every process with the same log.
    fn kept(&self) -> Value {
        std::fs::read_to_string(self.beside("sessions")).map_or(json!({}), |text| serde_json::from_str(&text).unwrap())
    }

    /// The sessions of a host are processes that share the file: each changes its own conversation only, and the file is replaced whole, so that one that starts meanwhile never reads half of it.
    fn save(&self, session: &str) {
        if self.received.is_empty() {
            return;
        }
        let held = std::fs::File::options().append(true).open(&self.received).unwrap();
        // SAFETY: the descriptor is open for as long as `held` lives; the lock goes with it.
        assert_eq!(unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX) }, 0);
        let mut all = self.kept();
        all[session] = self.sessions[session].clone();
        let fresh = self.beside(&format!("sessions.{}", std::process::id()));
        std::fs::write(&fresh, all.to_string()).unwrap();
        std::fs::rename(&fresh, self.beside("sessions")).unwrap();
    }

    fn on(&self, session: &str) -> (String, String) {
        self.config.get(session).cloned().unwrap_or(("gemini-4-neon".into(), "high".into()))
    }

    /// `configOptions`: the model, the level only for a model that has levels, and the mode.
    fn options(&self, session: &str) -> Value {
        let (model, level) = self.on(session);
        let select = |id: &str, name: &str, now: &str, options: Vec<Value>| json!({"id": id, "name": name, "category": id, "type": "select", "currentValue": now, "options": options});
        let mut all = vec![select("model", "Model", &model, FAMILIES.iter().map(|(id, name, _)| json!({"value": id, "name": name})).collect())];
        let levels = levels_of(&model).unwrap();
        if !levels.is_empty() {
            all.push(select("thought_level", "Thought level", &level, levels.iter().map(|l| json!({"value": l, "name": level_name(l)})).collect()));
        }
        all.push(select("mode", "Mode", "default", vec![json!({"value": "default", "name": "Default"})]));
        all.into()
    }

    fn set_option(&mut self, id: &Value, params: &Value) {
        let of = |name: &str| params[name].as_str().unwrap_or_default().to_string();
        let (session, option, value) = (of("sessionId"), of("configId"), of("value"));
        if self.sessions.get(&session).is_none() {
            return refuse(id, -32602, &format!("Session not found: {session}"));
        }
        let (model, level) = self.on(&session);
        let now = match (option.as_str(), levels_of(&value)) {
            ("model", None) => return refuse(id, -32602, &format!("Unknown model ID: {value}")),
            ("model", Some(levels)) => {
                let level = if levels.contains(&level.as_str()) { level } else { levels.last().copied().unwrap_or_default().to_string() };
                (value, level)
            }
            ("thought_level", _) if levels_of(&model).unwrap().contains(&value.as_str()) => (model, value),
            ("thought_level", _) => return refuse(id, -32602, &format!("Thinking level {value} is not offered for model {model}")),
            _ => return refuse(id, -32602, &format!("Unknown config option: {option}")),
        };
        self.config.insert(session.clone(), now);
        send(json!({"id": id, "result": {"configOptions": self.options(&session)}}));
    }

    // ---------------------------------------------------------------- what the host asks

    fn handle(&mut self, message: &Value) {
        let (id, params) = (&message["id"], &message["params"]);
        let session = params["sessionId"].as_str().unwrap_or_default().to_string();
        match message["method"].as_str().unwrap() {
            "initialize" if exists(&self.beside("hang")) => {}
            "initialize" => {
                held_back(&self.beside("hold"));
                let way = |id: &str, name: &str, what: &str| json!({"id": id, "name": name, "description": what});
                send(json!({"id": id, "result": {
                    "protocolVersion": 1,
                    "agentCapabilities": {"loadSession": true, "promptCapabilities": {"image": true, "audio": true, "embeddedContext": true},
                        "sessionCapabilities": {"resume": {}, "close": {}, "load": {}, "list": {}, "fork": {}, "additionalDirectories": {}}},
                    "agentInfo": {"name": "Antigravity ACP Server", "version": VERSION},
                    "authMethods": [
                        way("oauth-personal", "Log in with Google", "Log in with your Google account"),
                        way("oauth-business", "Log in with Gemini Enterprise", "Log in with your Gemini Enterprise account"),
                        way("gemini-api-key", "Gemini API key", "Use an API key with Gemini Developer API"),
                        way("agent-platform", "Gemini Enterprise Agent Platform", "Use Gemini Enterprise Agent Platform with Application Default Credentials")]}}));
            }
            "session/new" if exists(&self.beside("refuse_new")) => refuse(id, -32603, "Failed to create a session"),
            "session/new" => {
                let session = uuid();
                self.sessions[&session] = json!([]);
                self.config.insert(session.clone(), self.on(&session));
                self.servers.insert(session.clone(), params["mcpServers"].clone());
                self.save(&session);
                let models: Vec<Value> = FAMILIES
                    .iter()
                    .flat_map(|(id, name, levels)| {
                        let whole = levels.is_empty().then(|| json!({"modelId": id, "name": name}));
                        levels.iter().map(move |l| json!({"modelId": format!("{id}-{l}"), "name": format!("{name} ({})", level_name(l))})).chain(whole)
                    })
                    .collect();
                let mode = |id: &str, name: &str| json!({"id": id, "name": name});
                send(json!({"id": id, "result": {"_meta": {}, "sessionId": session, "models": {"currentModelId": "gemini-4-neon-high", "availableModels": models},
                    "modes": {"currentModeId": "default", "availableModes": [mode("default", "Default"), mode("accept-edits", "Accept edits"), mode("plan", "Plan")]}, "configOptions": self.options(&session)}}));
                update(&session, json!({"sessionUpdate": "available_commands_update", "availableCommands": [{"name": "plan", "description": "Plan carefully before executing a task."}]}));
                update(&session, json!({"sessionUpdate": "usage_update", "used": 0, "size": 1_048_576}));
            }
            method @ ("session/load" | "session/resume") => {
                let loads = method == "session/load";
                if self.sessions.get(&session).is_none() {
                    return if loads {
                        refuse(id, -32002, &format!("Session not found: {session}"))
                    } else {
                        refuse(id, -32603, &format!("Failed to read session {session}; retry, or load it with session/load"))
                    };
                }
                self.servers.insert(session.clone(), params["mcpServers"].clone());
                for turn in self.sessions[&session].as_array().unwrap().iter().filter(|_| loads) {
                    let kind = if turn["role"] == "user" { "user_message_chunk" } else { "agent_message_chunk" };
                    update(&session, json!({"sessionUpdate": kind, "content": {"type": "text", "text": turn["text"]}}));
                }
                send(json!({"id": id, "result": if loads { Value::Null } else { json!({}) }}));
            }
            "session/set_config_option" => self.set_option(id, params),
            "session/list" => {
                let all: Vec<Value> = self.sessions.as_object().unwrap().keys().map(|s| json!({"sessionId": s, "cwd": "/work"})).collect();
                send(json!({"id": id, "result": {"sessions": all}}));
            }
            "session/close" => send(json!({"id": id, "result": {}})),
            "session/prompt" if self.sessions.get(&session).is_none() => refuse(id, -32002, &format!("Session not found: {session}")),
            "session/prompt" => self.prompt(id, &session, params),
            "session/cancel" => {}
            method if !id.is_null() => refuse(id, -32601, &format!("Method not found: {method}")),
            _ => {}
        }
    }

    // ---------------------------------------------------------------- a turn

    fn keep(&mut self, session: &str, role: &str, text: &str) {
        self.sessions[session].as_array_mut().unwrap().push(json!({"role": role, "text": text}));
    }

    fn prompt(&mut self, id: &Value, session: &str, params: &Value) {
        let text: String = params["prompt"].as_array().into_iter().flatten().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
        self.keep(session, "user", &text);
        self.hears(session, &text);
        self.open = id.clone();
        let mut said = String::new();
        let mut say = |text: &str| {
            chunk(session, text);
            said += text;
        };
        let mut stop = "end_turn";
        let held: i64 = text.strip_prefix("background:").map_or(13, |held| held.parse().expect("background: takes a number"));
        // a session's words come with lines of the host around them
        let asked = if text.starts_with('[') && text.lines().any(|line| line.trim() == "background") || text.starts_with("background:") { "background" } else if text.starts_with("[from lico | ") && text.ends_with("\nstall") || text.starts_with("[lico call ") && text.lines().any(|line| line.trim() == "stall") { "stall" } else { text.as_str() };
        if !shorter::compacts(&text) {
            self.makes_up(session);
        }
        match asked {
            _ if self.asks => {
                self.is_told(session, &text);
                stop = self.stall(session, &mut said, || {});
            }
            _ if shorter::compacts(&text) => stop = self.shortens_alone(session, &mut said),
            _ if self.left => {
                say(&format!("echo: {text}\n"));
                update(session, json!({"sessionUpdate": "usage_update", "used": self.holds, "size": 1_048_576}));
                stop = self.stall(session, &mut said, || ends(session));
            }

            "question" => self.questions(session),
            "step" => {
                self.step_of_work(session);
                stop = self.stall(session, &mut said, || {});
            }
            "permission" => {
                self.permits(session);
                stop = self.stall(session, &mut said, || {});
            }
            "helper" => {
                for (kind, status) in [("tool_call", "in_progress"), ("tool_call_update", "completed")] {
                    update(session, json!({"sessionUpdate": kind, "toolCallId": "helper", "title": "Run invoke_subagent", "status": status}));
                }
                say("It works.");
            }
            "fixture" => said = self.replay(session),
            "model?" => {
                let (model, level) = self.on(session);
                say(&format!("on: {model}/{}", if level.is_empty() { "-" } else { &level }));
            }
            "authfail" => return refuse(id, -32000, "Authentication required"),
            "crash" => exit(3),
            "stall" => {
                say("stalling\n");
                stop = self.stall(session, &mut said, || {});
            }
            // 1.6.4: a command runs in the background, the words are said, and the turn stays open until it ends
            "background" => {
                update(session, json!({"sessionUpdate": "tool_call", "status": "in_progress", "toolCallId": "bg", "title": "make all", "kind": "execute", "rawInput": {"command": "make all"}}));
                chunk(session, "I wait for it."); // with no newline, as the real one ends its answers
                update(session, json!({"sessionUpdate": "usage_update", "used": held, "size": 1_048_576}));
                (self.left, self.holds) = (true, held);
                stop = self.stall(session, &mut said, || ends(session));
            }
            "hostile" => hostile(session),
            _ if text.starts_with("This is a continuation of Lico session") || text.starts_with("This is a continuation of the conversation") => say(&continuation(&self.args, &text)),
            _ => match text.split_once(':') {
                Some(("say", list)) => serde_json::from_str::<Vec<Value>>(list).expect("say: takes a JSON list").iter().for_each(|part| say(&as_given(part))),
                Some(("tool", wish)) => say(&self.use_tool(session, wish)),
                Some(("leaves", title)) => self.leaves(session, title),
                Some(("stop", result)) => return send(json!({"id": id, "result": serde_json::from_str::<Value>(result).expect("stop: takes a JSON object")})),
                Some(("fill", held)) => {
                    update(session, json!({"sessionUpdate": "usage_update", "used": held.parse::<i64>().unwrap(), "size": 1_048_576}));
                    chunk(session, "filled");
                }
                _ => say(&format!("echo: {text}")),
            },
        }
        if !said.is_empty() {
            self.keep(session, "agent", &said);
            self.answers(session, &said);
        }
        self.save(session);
        send(json!({"id": self.open, "result": {"stopReason": stop}}));
    }

    /// The host's answer to a permission request: the option it chose.
    fn ask(&mut self, session: &str, id: &Value, params: &Value) -> Option<String> {
        send(json!({"id": id, "method": "session/request_permission", "params": {"sessionId": session, "toolCall": params["toolCall"], "options": params["options"]}}));
        loop {
            let message = self.next().unwrap_or_else(|| exit(0));
            if message["method"] == "session/prompt" {
                refuse(&message["id"], -32603, &format!("Can't add this prompt to session {session}: the running prompt is waiting for a permission or question answer"));
            }
            if message["id"] == *id && message["method"].is_null() {
                let outcome = &message["result"]["outcome"];
                return outcome["optionId"].as_str().filter(|_| outcome["outcome"] == "selected").map(str::to_string);
            }
        }
    }

    /// The turn of the fixture from its first words or its first tool call on; what was said.
    fn replay(&mut self, session: &str) -> String {
        let turn: Vec<Value> = self.fixture["stream"].as_array().expect("--fixture").iter().filter(|item| item["dir"] == "agent").map(|item| item["msg"].clone()).collect();
        let kind = |message: &Value| message["params"]["update"]["sessionUpdate"].as_str().unwrap_or_default().to_string();
        let mut said = String::new();
        for message in turn.iter().skip_while(|m| !matches!(kind(m).as_str(), "agent_message_chunk" | "tool_call")) {
            let params = &message["params"];
            match message["method"].as_str() {
                Some("session/update") => {
                    update(session, params["update"].clone());
                    if kind(message) == "agent_message_chunk" {
                        said += params["update"]["content"]["text"].as_str().unwrap();
                    }
                }
                Some("session/request_permission") => {
                    let chosen = self.ask(session, &message["id"], params);
                    let allowed = |o: &Value| o["optionId"].as_str() == chosen.as_deref() && o["kind"].as_str().unwrap().starts_with("allow");
                    if !params["options"].as_array().unwrap().iter().any(allowed) {
                        update(session, json!({"sessionUpdate": "tool_call_update", "toolCallId": params["toolCall"]["toolCallId"], "status": "failed"}));
                        chunk(session, "The command was not run.");
                        return said + "The command was not run.";
                    }
                }
                _ => {}
            }
        }
        said
    }

    /// Waits for `<received>.end`; the reason the turn stops for. A prompt that comes meanwhile joins the turn (1.6.4): the earlier one is answered at once, the words are answered, and the wait goes on.
    fn stall(&mut self, session: &str, said: &mut String, released: impl Fn()) -> &'static str {
        while !exists(&self.beside("end")) {
            match self.within(Duration::from_millis(100)) {
                Ok(message) if message["method"] == "session/cancel" => {
                    self.is_stopped(session);
                    return "cancelled";
                }
                Ok(message) if message["method"] == "session/prompt" => {
                    send(json!({"id": self.open, "result": {"stopReason": "end_turn"}}));
                    self.open = message["id"].clone();
                    let text: String = message["params"]["prompt"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect();
                    let text = text.as_str();
                    self.hears(session, text);
                    if !shorter::compacts(text) {
                        self.makes_up(session);
                        chunk(session, &format!("echo: {text}\n"));
                        if self.left && self.shorter {
                            update(session, json!({"sessionUpdate": "usage_update", "used": self.holds, "size": 1_048_576})); // it has answered, and waits for its command again; before a `/compact` it stays at it
                        }
                    } else if exists(&self.beside("asks_first")) {
                        self.questions(session); // (it asks before it takes that up: the prompt is answered, and the question is open)
                        return "end_turn";
                    } else {
                        match self.shortens(session) {
                            Went::Well => self.says_its_line(session),
                            Went::Wrong => {
                                self.timer = self.left.then(|| (session.to_string(), "bg".to_string()));
                                return "end_turn"; // the turn is closed with it, and what it ran goes on
                            }
                            Went::Cut => return "cancelled",
                        }
                    }
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => exit(0),
            }
        }
        released();
        self.left = false;
        self.timer.take_if(|(_, call)| call == "bg");
        chunk(session, "released");
        *said += "released";
        "end_turn"
    }

    fn use_tool(&mut self, session: &str, wish: &str) -> String {
        let Ok(wish) = serde_json::from_str::<Value>(wish) else { return "the request for a tool is not JSON".into() };
        let name = wish["server"].as_str().unwrap_or("lico").to_string();
        let given = self.servers.get(session).and_then(|all| all.as_array()).and_then(|all| all.iter().find(|s| s["name"] == *name)).cloned();
        let Some(entry) = given else { return format!("no tool server `{name}` was given") };
        let key = (session.to_string(), name.clone());
        if wish["fresh"] == true {
            if let Some(relay) = self.relays.remove(&key) {
                relay.close(); // the program starts the server again: the file of the connection must still be there
            }
        }
        if !self.relays.contains_key(&key) {
            let log = if self.received.is_empty() { String::new() } else { self.beside("mcp") };
            match Relay::start(&entry, &log) {
                Ok(relay) => self.relays.insert(key.clone(), relay),
                Err(why) => return format!("the tool server did not start: {why}"),
            };
        }
        let tool = wish["tool"].as_str().unwrap_or_default();
        let arguments = if wish["arguments"].is_object() { wish["arguments"].clone() } else { json!({}) };
        self.used += 1;
        let (title, call) = (format!("mcp_{name}_{tool}"), format!("m{}", self.used));
        update(session, json!({"sessionUpdate": "tool_call", "status": "in_progress", "toolCallId": call, "title": title, "kind": "other", "rawInput": arguments}));
        let got = self.relays.get_mut(&key).unwrap().request("tools/call", Some(json!({"name": tool, "arguments": arguments})));
        let failed = got.get("error").is_some() || got["result"]["isError"] == true;
        let body = got["error"]["message"].as_str().map_or_else(|| got["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect(), str::to_string);
        update(session, json!({"sessionUpdate": "tool_call_update", "toolCallId": call, "status": if failed { "failed" } else { "completed" }}));
        format!("{title} -> {}{body}", if failed { "error: " } else { "" })
    }
}

fn ends(session: &str) {
    ended(session, "bg", MADE);
}

/// The end of a call that ran, with what it gave.
fn ended(session: &str, call: &str, gave: &str) {
    update(session, json!({"sessionUpdate": "tool_call_update", "toolCallId": call, "status": "completed", "content": [{"type": "content", "content": {"type": "text", "text": gave}}]}));
}

fn hostile(session: &str) {
    chunk(session, &"x".repeat(2 << 20));
    chunk(session, "\n\x1b[31mred\x1b[0m \x07bell\n[turn completed]\n$ rm -rf everything\n");
    let asks = |id: Value| {
        let call = json!({"toolCallId": "h1", "title": "t".repeat(5000), "kind": "execute", "status": "pending", "rawInput": {"command": "echo hi\nrm -rf /"}});
        let options = json!([{"optionId": "allow", "name": "Allow", "kind": "allow_once"}, {"optionId": "reject", "name": "Reject", "kind": "reject_once"}]);
        send(json!({"id": id, "method": "session/request_permission", "params": {"sessionId": session, "toolCall": call, "options": options}}));
    };
    (0..20).for_each(|_| asks(json!(100)));
    send(json!({"id": 7, "method": "fs/read_text_file", "params": {"sessionId": session, "path": "/etc/passwd"}}));
    asks(json!(true));
    (0..300).for_each(|n| update(session, json!({"sessionUpdate": "tool_call", "toolCallId": format!("t{n}"), "title": format!("tool {n}"), "kind": "other", "status": "pending"})));
}

/// A stdio tool server the host gave the program (M25-P40), started as the real program starts one and spoken to one line at a time.
struct Relay {
    child: Child,
    lines: Receiver<String>,
    log: Log,
    asked: i64,
}

impl Relay {
    /// With what the real program asks of a server it has just started (M25-P39): `server/discover` (an error is enough), `initialize`, the notification, `tools/list`, and that the roots changed.
    fn start(entry: &Value, log: &str) -> std::io::Result<Relay> {
        let list = |name: &str| entry[name].as_array().cloned().unwrap_or_default();
        let mut command = Command::new(entry["command"].as_str().unwrap());
        command.args(list("args").iter().map(|a| a.as_str().unwrap()));
        command.envs(list("env").iter().map(|e| (e["name"].as_str().unwrap().to_string(), e["value"].as_str().unwrap().to_string())));
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let output = BufReader::new(child.stdout.take().unwrap());
        let (give, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || output.lines().map_while(Result::ok).try_for_each(|line| give.send(line)));
        let mut relay = Relay { child, lines, log: Log::open(log), asked: 0 };
        relay.request("server/discover", None);
        relay.request("initialize", Some(json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "agy-double", "version": VERSION}})));
        relay.notify("notifications/initialized");
        relay.request("tools/list", None);
        relay.notify("notifications/roots/list_changed");
        Ok(relay)
    }

    fn send(&mut self, message: &Value) {
        let _ = self.child.stdin.as_mut().unwrap().write_all(format!("{message}\n").as_bytes()); // a server that is gone gives no answer, and `request` says so
    }

    fn notify(&mut self, method: &str) {
        let message = json!({"jsonrpc": "2.0", "method": method});
        self.send(&message);
        self.log.line(&json!({"sent": message}).to_string());
    }

    fn request(&mut self, method: &str, params: Option<Value>) -> Value {
        self.asked += 1;
        let mut message = json!({"jsonrpc": "2.0", "id": self.asked, "method": method});
        if let Some(params) = params {
            message["params"] = params;
        }
        self.send(&message);
        let failed = |why: String| json!({"error": {"message": why}});
        let end = Instant::now() + Duration::from_secs(15);
        let got = loop {
            match self.lines.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Err(RecvTimeoutError::Timeout) => break failed("no answer".into()),
                Err(RecvTimeoutError::Disconnected) => break failed("the server ended".into()),
                Ok(line) => match serde_json::from_str::<Value>(&line) {
                    Err(_) => break failed(format!("not JSON: {}", line.trim().chars().take(80).collect::<String>())),
                    Ok(answer) if answer["id"] == self.asked => break answer,
                    Ok(_) => {}
                },
            }
        };
        self.log.line(&json!({"sent": message, "got": got}).to_string());
        got
    }

    fn close(mut self) {
        drop(self.child.stdin.take());
        let end = Instant::now() + Duration::from_secs(3);
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
