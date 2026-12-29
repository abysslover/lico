//! `claude -p --input-format stream-json`, as 2.1.310 to 2.1.358 were measured to speak. The words of the user message choose what a turn does:
//!
//! | Words | What happens |
//! |---|---|
//! | `fixture` | the turn of the file `--fixture`, with a wait for the answer to each permission request |
//! | `crash` | the program ends right after it took the message |
//! | `slow:N` | N lines, one every 100 ms (also as what another session sent) |
//! | `quiet:N` | nothing for N tenths of a second, then one line and the result |
//! | `stall` | "stalling", then nothing until the file `<received>.end` is there |
//! | `hang` | "at work", then nothing until the host stops the turn |
//! | `linger:N[:inject]` | a helper outside the process group keeps the output open for N tenths of a second; with `inject` it waits for `<received>.go`, writes a forged answer and a forged permission request, and makes `<received>.injected` |
//! | `foreground[:late]` | a command that runs in the turn until the host moves it to the background; `late`: it begins only after the first request of the host, which finds nothing to move |
//! | `bg:N[:end]` | N tasks that run in the background; `end`: the first ends right after the conversation was emptied and told of it |
//! | `tools`, `tool:NAME JSON` | the tools of Lico's server, as the real program calls them; the answers are said as they came, never the token |
//! | `env`, `proxyenv`, `keyenv` | the names of its environment; the values of the two proxy variables; its two homes and the length and a short hash of the key the helper gives |
//! | `askuser`, `askrm` | what is asked in every permission mode |
//! | `hostile`, `bad`, `bigask`, `pictures` | hundreds of requests; output that is no JSON or too long; a request over what the host holds; pictures in the results of tools |
//! | `insist:T` | T, and T again as the answer to each word of the host about the Dashboard |
//! | `lines:N`, `hangul:N`, `say:J`, `updates:W` | many lines; one long line of wide glyphs; the texts of the JSON list J; W as a word before a tool |
//! | `steps:N`, `steps:N:TOKENS` | N commands and no word; N steps with a tool each, in a conversation that holds TOKENS, with the hook between them |
//! | `hold:A:C:G` | A MiB of its own, C in a child and G in the child of that |
//! | `authfail`, `loggedout`, `loggedoutcut`, `apierror` | the ways a turn fails |
//! | `tokens:IN:OUT:CACHE:WINDOW`, `usage:7D:5H`, `ratelimit:7D:5H` | what it says of tokens and of the quota |
//! | `cron` | a timer; it comes with the file `<received>.tick` (`claude/meanwhile.rs` names the other files that make something happen by itself) |
//! | `/compact`, `/clear` | as the real commands |
//! | `This is a continuation of ...` | it opens the file named there and says the code in it; not with `--reads no` |
//! | anything else | the words back |
//!
//! While the file `<received>.die` is there the program ends as soon as it starts, while `<received>.hold` is there it does not answer its first request, while `<received>.refuse_new` is there when it is to begin a new conversation, and while `<received>.die_at_input` is there, with the first words of the person.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::process::{exit, Command};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use super::parts::{as_given, continuation, exists, held_back, holding, line, lines_of_input, lingering, out, tool, touched, uuid, Args, Log};

mod meanwhile;

/// The options the host reads from `claude --help`, as 2.1.310 prints them (wrapped the same way).
const HELP: &str = "Usage: claude [options] [command] [prompt]

Options:
  --effort <level>                      Effort level for the current session
                                        (low, medium, high, xhigh, max)
  --fallback-model <model>              Enable automatic fallback to specified
                                        model(s) when the default model is
  --model <model>                       Model for the current session. Provide
                                        an alias for the latest model (e.g.
                                        'fable', 'opus', or 'sonnet') or a
                                        model's full name.
  -v, --version                         Output the version number
";
/// A test looks for this in everything the host wrote.
const PROVIDER_FOLDER: &str = "/CANARY-provider-folder-5c3e/projects";

struct Claude {
    args: Args,
    log: Log,
    received: String,
    session: String,
    started: bool,
    /// Its input, and what came with the priority `now` while it was deaf to that (`meanwhile`).
    lines: Receiver<String>,
    not_heard: Vec<Value>,
    queued: VecDeque<Value>,
    /// The tool server: the real program reads the file once, at its start (the host removes it then).
    server: Option<Value>,
    /// The mode: with `bypassPermissions` only what needs a person is asked; else a tool is asked for only with `--permission-prompt-tool stdio`, and refused without it.
    bypass: bool,
    asks: bool,
    settings: Value,
    /// What `apply_flag_settings` changed since the start.
    applied: Value,
    usage: Option<(f64, Option<f64>)>,
    tasks: Vec<Value>,
    timer: bool,
    /// What was put into the conversation without a turn.
    put: Vec<String>,
    ends_when_told: bool,
    held: Vec<Vec<u8>>,
    insists: Option<String>,
    /// The numbers the host gave with `initialize` for the hook after each batch of tools.
    hooks: Vec<Value>,
}

fn usage_of(spec: &str) -> Option<(f64, Option<f64>)> {
    let mut parts = spec.split(':');
    let seven = parts.next().filter(|p| !p.is_empty())?.parse().expect("a number");
    Some((seven, parts.next().filter(|p| !p.is_empty()).map(|p| p.parse().expect("a number"))))
}

pub fn run(args: Vec<String>) {
    let args = Args(args);
    if args.has("--help") {
        let help = args.get("--help-file").map(|path| std::fs::read_to_string(path).expect("the help file"));
        print!("{}", help.as_deref().unwrap_or(HELP));
        return;
    }
    let received = args.text("--received");
    let mut log = Log::open(&received);
    let session = args.get("--resume").map_or_else(uuid, str::to_string);
    log.line(&format!("ARGV {}", json!(args.0)));
    log.line(&format!("SESSION {session}\nCWD {}", std::env::current_dir().unwrap().display()));
    if !received.is_empty() && exists(&format!("{received}.die")) || args.get("--resume").is_none() && !received.is_empty() && exists(&format!("{received}.refuse_new")) {
        exit(3);
    }
    let server = args.get("--mcp-config").map(|path| {
        let file: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("the file of the tool server")).unwrap();
        file["mcpServers"]["lico"].clone()
    });
    let mut claude = Claude {
        bypass: args.get("--permission-mode") == Some("bypassPermissions"),
        asks: args.has("--permission-prompt-tool"),
        settings: args.get("--settings").filter(|s| !s.is_empty()).map_or(json!({}), |s| serde_json::from_str(s).expect("the settings are JSON")),
        usage: usage_of(&args.text("--usage")),
        applied: json!({}),
        started: false,
        lines: lines_of_input(),
        not_heard: Vec::new(),
        timer: false,
        queued: VecDeque::new(),
        tasks: Vec::new(),
        put: Vec::new(),
        ends_when_told: false,
        held: Vec::new(),
        insists: None,
        hooks: Vec::new(),
        args,
        log,
        received,
        session,
        server,
    };
    loop {
        let Some(message) = claude.next() else {
            claude.by_itself();
            continue;
        };
        match message["type"].as_str() {
            Some("user") if exists(&format!("{}.die_at_input", claude.received)) => exit(3),
            Some("user") => claude.turn(&message),
            _ => {}
        }
    }
}

fn merged(into: &mut Value, more: &Value) {
    for (name, value) in more.as_object().into_iter().flatten() {
        into[name] = value.clone();
    }
}

/// N and TOKENS of `steps:N:TOKENS`, also as what another session sent.
fn held_steps(text: &str) -> Option<(usize, i64)> {
    let words = if ["[from session ", "[lico call "].iter().any(|head| text.starts_with(head)) { text.split_once("\nsteps:")?.1 } else { text.strip_prefix("steps:")? };
    let (count, tokens) = words.split_whitespace().next()?.split_once(':')?;
    Some((count.parse().ok()?, tokens.parse().ok()?))
}

/// One part of `a:b:c`, zero when it is not there.
fn number(parts: &[&str], at: usize) -> i64 {
    parts.get(at).filter(|p| !p.is_empty()).map_or(0, |p| p.parse().expect("a number"))
}

fn answer(id: &Value, body: Value) {
    out(&json!({"type": "control_response", "response": {"subtype": "success", "request_id": id, "response": body}}));
}

fn assistant_line(session: &str, content: Value) -> Value {
    json!({"type": "assistant", "uuid": uuid(), "session_id": session, "parent_tool_use_id": null,
        "message": {"id": "msg_x", "type": "message", "role": "assistant", "model": "simulator", "content": content, "stop_reason": null, "usage": {}}})
}

impl Claude {
    // ---------------------------------------------------------------- what it says

    fn event(&self, kind: &str, more: Value) {
        let mut message = json!({"type": kind, "uuid": uuid(), "session_id": self.session});
        merged(&mut message, &more);
        out(&message);
    }

    fn words(&self, text: &str) -> Value {
        assistant_line(&self.session, json!([{"type": "text", "text": text}]))
    }

    fn say(&self, text: &str) {
        out(&self.words(text));
    }

    fn uses(&self, tool: &str, input: Value) {
        out(&assistant_line(&self.session, json!([{"type": "tool_use", "id": "toolu_x", "name": tool, "input": input}])));
    }

    /// What a tool or the program itself says in the place of the person.
    fn told(&self, content: Value) {
        self.event("user", json!({"parent_tool_use_id": null, "message": {"role": "user", "content": content}}));
    }

    fn result(&self, more: Value) {
        let mut message = json!({"subtype": "success", "duration_ms": 1, "duration_api_ms": 1, "is_error": false, "num_turns": 1, "result": "", "stop_reason": "end_turn", "total_cost_usd": 0,
            "usage": {}, "modelUsage": {}, "permission_denials": []});
        merged(&mut message, &more);
        self.event("result", message);
    }

    fn init(&mut self, again: bool) {
        if again || !self.started {
            self.started = true;
            self.event("system", json!({"subtype": "init", "claude_code_version": "2.1.310", "cwd": std::env::current_dir().unwrap(), "tools": ["Bash"], "mcp_servers": [], "model": "simulator",
                "permissionMode": "default", "slash_commands": [], "output_style": "default", "skills": [], "plugins": [], "apiKeySource": "none"}));
        }
    }

    // ---------------------------------------------------------------- what the host asks

    fn control(&mut self, message: &Value) {
        let (id, request) = (&message["request_id"], &message["request"]);
        match request["subtype"].as_str().unwrap_or_default() {
            "get_usage" => {
                let resets = |used: f64, at: &str| json!({"utilization": used, "resets_at": at});
                answer(id, match self.usage {
                    None => json!({"rate_limits_available": false, "subscription_type": null, "rate_limits": null}),
                    Some((seven, five)) => json!({"rate_limits_available": true, "subscription_type": "max", "rate_limits": {
                        "seven_day": resets(seven, "2026-11-17T08:00:00.000000+00:00"), "five_hour": five.map(|used| resets(used, "2026-11-12T14:00:00.000000+00:00")),
                        "seven_day_sonnet": null, "seven_day_opus": null}}),
                });
            }
            // the models in the program's own order, each with the levels it takes; the help names three of them
            "initialize" => {
                held_back(&format!("{}.hold", self.received));
                self.hooks = request["hooks"]["PostToolBatch"].as_array().into_iter().flatten().flat_map(|m| m["hookCallbackIds"].as_array().cloned().unwrap_or_default()).collect();
                let entry = |value: &str, name: &str| json!({"value": value, "resolvedModel": format!("claude-{value}-sim"), "displayName": name, "supportsEffort": true,
                    "supportedEffortLevels": ["low", "medium", "high", "xhigh", "max"]});
                answer(id, json!({
                    "models": [entry("default", "Default (recommended)"), entry("opus", "Opus"), entry("fable", "Fable"), entry("sonnet", "Sonnet"), entry("haiku", "Haiku")],
                    "commands": [{"name": "compact", "description": "Free up context by summarizing the conversation so far", "argumentHint": "<optional custom summarization instructions>", "builtin": true},
                        {"name": "review", "description": "Review the change", "argumentHint": ""}]}));
            }
            // an alias is resolved, no model is the program's own choice, and a name it does not know is not checked; `broken-model` stands for a refusal
            "set_model" => {
                let model = request["model"].as_str().unwrap_or("default");
                let resolved = match model {
                    "broken-model" => return out(&json!({"type": "control_response", "response": {"subtype": "error", "request_id": id, "error": "There is no model named broken-model"}})),
                    "sonnet" | "opus" | "fable" => format!("claude-{model}-sim"),
                    "" | "default" => "claude-default-sim".into(),
                    _ => model.into(),
                };
                answer(id, json!({"model": resolved}));
            }
            "get_settings" => {
                let mut now = self.settings.clone();
                if let Some(effort) = self.args.get("--effort") {
                    now["effortLevel"] = effort.into();
                }
                merged(&mut now, &self.applied);
                let ultra = now["ultracode"] == true;
                let effort = now["effortLevel"].as_str().unwrap_or("high");
                answer(id, json!({"applied": {"effort": effort, "ultracode": ultra, "ultracodeRequested": ultra, "ultracodeAvailable": true}}));
            }
            // a level it does not know is dropped without a word
            "apply_flag_settings" => {
                for name in ["effortLevel", "ultracode"] {
                    if let Some(value) = request["settings"].get(name) {
                        self.applied[name] = value.clone();
                    }
                }
                out(&json!({"type": "control_response", "response": {"subtype": "success", "request_id": id}}));
            }
            // it makes the conversation shorter 33,000 tokens before the window the person set, and without a setting where it likes
            "get_context_usage" => {
                let home = std::env::var("CLAUDE_CONFIG_DIR").ok().filter(|h| !h.is_empty()).unwrap_or_else(|| format!("{}/.claude", std::env::var("HOME").unwrap_or_default()));
                let mut own: Value = std::fs::read_to_string(format!("{home}/settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
                merged(&mut own, &self.settings);
                let (window, on) = (own["autoCompactWindow"].as_i64(), own["autoCompactEnabled"] != false);
                answer(id, if on {
                    json!({"isAutoCompactEnabled": on, "autoCompactThreshold": window.unwrap_or(400_000) - 33_000, "autocompactSource": if window.is_some() { "settings" } else { "experiment" }})
                } else {
                    json!({"isAutoCompactEnabled": on, "autocompactSource": "auto"})
                });
            }
            "cancel_async_message" => self.takes_back(id, &request["message_uuid"]),
            "background_tasks" => answer(id, json!({})), // also when there is nothing to move
            // at once, also when no turn runs, with the messages that wait
            "interrupt" => answer(id, json!({"still_queued": self.queued.iter().map(|m| m["uuid"].clone()).collect::<Vec<_>>()})),
            _ => out(&json!({"type": "control_response", "response": {"subtype": "error", "request_id": id, "error": "unsupported"}})),
        }
    }

    /// True when `reply` stops the turn that runs. The next turn begins with `init`, as each turn of the real program does.
    fn interrupted(&mut self, reply: &Value, why: &str) -> bool {
        if reply["type"] != "control_request" || reply["request"]["subtype"] != "interrupt" {
            return false;
        }
        self.control(reply);
        self.told(json!([{"type": "text", "text": "[Request interrupted by user]"}]));
        self.result(json!({"subtype": "error_during_execution", "is_error": true, "terminal_reason": why, "errors": ["[ede_diagnostic] result_type=user last_content_type=n/a stop_reason=null"]}));
        self.started = false;
        true
    }

    /// The host's answer to exactly the request `id`; `None` when it stopped the turn and `stops` says that this ends the wait.
    fn answer_to(&mut self, id: &str, stops: bool) -> Option<Value> {
        loop {
            let reply = self.read();
            if reply["type"] == "control_response" && reply["response"]["request_id"] == id {
                return Some(reply);
            }
            if stops && reply["request"]["subtype"] == "interrupt" {
                out(&json!({"type": "control_cancel_request", "request_id": id})); // it does not wait for the answer any more
                self.interrupted(&reply, "aborted_tools");
                return None;
            }
            self.meanwhile(reply);
            if stops && self.ended_for_it("aborted_tools") {
                out(&json!({"type": "control_cancel_request", "request_id": id}));
                return None;
            }
        }
    }

    // ---------------------------------------------------------------- a turn

    /// `/clear`, and words that ask for no answer (2.1.358): neither is a turn, what runs in the background goes on, and its end begins a turn in the conversation that is there then.
    fn no_turn(&mut self, message: &Value, text: &str) {
        let clears = text == "/clear";
        if clears { self.before_it_is_empty(); }
        self.event("command_lifecycle", json!({"command_uuid": message["uuid"], "state": "started"}));
        if clears && self.knows_no_such_command(message) { return; }
        if clears {
            self.event("conversation_reset", json!({"new_conversation_id": uuid(), "trigger": self.once("trigger").unwrap_or_else(|| "clear".into()), "user_message_uuid": message["uuid"]}));
            self.session = uuid();
            self.put.clear();
            self.event("system", json!({"subtype": "background_tasks_changed", "tasks": self.tasks}));
        } else {
            self.put.push(text.into());
        }
        self.init(true);
        self.event("user", if clears {
            json!({"parent_tool_use_id": null, "isReplay": true, "message": {"role": "user", "content": "<command-name>/clear</command-name>"}})
        } else {
            json!({"parent_tool_use_id": null, "isReplay": true, "message": message["message"], "uuid": message["uuid"]})
        });
        self.result(json!({"num_turns": 0}));
        self.event("command_lifecycle", json!({"command_uuid": message["uuid"], "state": "completed"}));
        self.started = false; // (the next turn says its own `init`, as each turn of the real program does)
        if clears { self.before_the_words(); }
        if !self.put.is_empty() && self.ends_when_told {
            self.ends_when_told = false;
            let ended = self.tasks.remove(0);
            self.event("system", json!({"subtype": "task_notification", "task_id": ended["task_id"], "status": "completed", "summary": "the task has ended"}));
            self.event("system", json!({"subtype": "background_tasks_changed", "tasks": self.tasks}));
            self.init(true);
            let put = std::mem::take(&mut self.put).join("\n");
            self.say(&format!("echo: {put}\nthe task has ended"));
            self.result(json!({}));
        }
    }

    fn turn(&mut self, message: &Value) {
        let text: String = message["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
        if text == "/clear" || message["shouldQuery"] == false {
            return self.no_turn(message, &text);
        }
        // that it began is said of every message, and a command is not replayed under the number it came with
        self.event("command_lifecycle", json!({"command_uuid": message["uuid"], "state": "started"}));
        if text != "/compact" {
            self.event("user", json!({"uuid": message["uuid"], "parent_tool_use_id": null, "isReplay": true, "message": message["message"]}));
        }
        self.init(false);
        if self.does(&text) {
            self.result(json!({}));
        }
    }

    /// Does what the words ask for; true when the turn then ends as a turn does, false when its end was said here.
    fn does(&mut self, text: &str) -> bool {
        let (word, rest) = text.split_once(':').unwrap_or((text, ""));
        let parts: Vec<&str> = rest.split(':').collect();
        let from_a_peer = ["[from session ", "[lico call ", "[from lico | "].iter().any(|head| text.starts_with(head)) && text.contains("\nslow:"); // (or behind a hand-over, whose own lines of a turn stand further in)
        match word {
            _ if text == "crash" => exit(3),
            _ if text == "fixture" => {
                self.fixture();
                return false;
            }
            _ if text.starts_with("This is a continuation of Lico session") || text.starts_with("This is a continuation of the conversation") => self.say(&continuation(&self.args, text)),
            _ if text == "askuser" || text == "askrm" => return self.asks_in_every_mode(text),
            _ if text == "hang" => {
                self.say("at work");
                return !self.passes(Duration::from_secs(3600));
            }
            _ if text == "foreground" || text == "foreground:late" => return self.foreground(text == "foreground"),
            _ if text == "cron" => self.sets_a_timer(),
            "bg" => {
                self.tasks = (0..number(&parts, 0)).map(|k| json!({"task_id": format!("b{k}"), "task_type": "local_bash", "description": "wait"})).collect();
                self.ends_when_told = text.ends_with(":end");
                let mut all = self.tasks.clone();
                all.push(json!({"task_id": "own", "task_type": "watch", "description": "its own", "ambient": true}));
                self.event("system", json!({"subtype": "background_tasks_changed", "tasks": all}));
            }
            _ if word == "slow" || from_a_peer => {
                let count: u64 = text.rsplit("slow:").next().and_then(|r| r.split_whitespace().next()).unwrap().parse().unwrap();
                for k in 0..count {
                    self.say(&format!("tick {k}"));
                    if self.passes(Duration::from_millis(100)) { return false; }
                }
            }
            "quiet" => {
                if self.passes(Duration::from_millis(100 * number(&parts, 0) as u64)) { return false; }
                self.say("done thinking");
            }
            _ if text == "stall" => {
                self.say("stalling");
                while !exists(&format!("{}.end", self.received)) {
                    if self.passes(Duration::from_millis(20)) { return false; }
                }
                self.say("done thinking");
            }
            _ if text == "env" => {
                let mut names: Vec<String> = std::env::vars_os().map(|(name, _)| format!("ENV {}", name.to_string_lossy())).collect();
                names.sort();
                self.say(&names.join("\n"));
            }
            _ if text == "proxyenv" => self.say(&["NO_PROXY", "no_proxy"].map(|name| format!("{name} {}", std::env::var(name).unwrap_or("-".into()))).join("\n")),
            _ if text == "keyenv" => self.key(),
            "hangul" => self.say(&"작업공간과 계획을 세워 한글 줄바꿈을 확인합니다 ".repeat(40).chars().take(number(&parts, 0) as usize).collect::<String>()),
            "hold" => {
                self.held.push(touched(parts[0].parse().unwrap()));
                holding(parts[1], parts[2]);
                self.say(&format!("holding {} {} {}", parts[0], parts[1], parts[2]));
            }
            "say" => serde_json::from_str::<Vec<Value>>(rest).expect("say: takes a JSON list").iter().for_each(|part| self.say(&as_given(part))),
            _ if self.insists.is_some() && text.starts_with("[from lico") && text.contains("| dashboard]") => self.say(&self.insists.clone().unwrap()),
            "insist" => {
                self.insists = Some(rest.into());
                self.say(rest);
            }
            "updates" => {
                for (thinking, display) in [(String::new(), "updates"), (format!("{rest}\n\n"), "updates"), ("A THOUGHT OF ITS OWN".into(), "summarized")] {
                    let mut message = assistant_line(&self.session, json!([{"type": "thinking", "thinking": thinking, "signature": "x"}]));
                    merged(&mut message, &json!({"thinking_duration_ms": 1, "thinking_display": display}));
                    out(&message);
                }
                self.uses("Bash", json!({"command": "the work goes on"}));
            }
            _ if held_steps(text).is_some() => return self.steps(held_steps(text).unwrap()),
            "steps" => {
                for k in 0..number(&parts, 0) {
                    self.uses("Bash", json!({"command": format!("step {k}")}));
                    self.told(json!([{"type": "tool_result", "tool_use_id": "toolu_x", "content": format!("result {k}"), "is_error": false}]));
                }
            }
            "lines" => (0..number(&parts, 0)).for_each(|k| self.say(&format!("line {k:05} {}", "한글 text ".repeat(3)))),
            _ if text == "authfail" => {
                self.event("system", json!({"subtype": "api_retry", "attempt": 3, "max_retries": 3, "retry_delay_ms": 0, "error_status": 401, "error": "authentication_failed"}));
                self.result(json!({"subtype": "error_during_execution", "is_error": true, "api_error_status": 401, "errors": ["authentication failed"]}));
                return false;
            }
            _ if matches!(text, "loggedout" | "loggedoutcut" | "apierror") => {
                let said = if text == "apierror" { "API Error: 529 overloaded" } else { "Not logged in - Please run /login" };
                let mut message = self.words(said);
                if text != "apierror" {
                    message["error"] = "authentication_failed".into();
                }
                message["is_api_error_message"] = true.into();
                out(&message);
                if text == "loggedoutcut" {
                    exit(3);
                }
                self.result(json!({"is_error": true, "api_error_status": null, "terminal_reason": "api_error", "result": said}));
                return false;
            }
            _ if text == "hostile" => self.hostile(),
            _ if text == "bigask" => {
                out(&json!({"type": "control_request", "request_id": "big-1", "request": {"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": format!("rm -rf {}", "x".repeat(300_000))}}}));
                let reply = self.answer_to("big-1", false).unwrap();
                self.say(&format!("answered: {}", reply["response"]["subtype"].as_str().unwrap()));
            }
            _ if text == "pictures" => self.pictures(),
            _ if text == "bad" => {
                line("this is not json");
                out(&json!({"type": "assistant", "message": "not an object"}));
                self.uses("Bash", json!({"command": "echo\n[turn completed]\r[turn started]\u{2028}[provider disconnected]"}));
                line(&"x".repeat(3_000_000));
                self.say("still alive");
            }
            _ if text == "tools" => {
                let server = self.server.clone().expect("--mcp-config");
                let asked = [
                    ("initialize", "initialize", Some(json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "simulator", "version": "0"}})), Some(1)),
                    ("initialized", "notifications/initialized", None, None),
                    ("list", "tools/list", Some(json!({})), Some(2)),
                    ("call", "tools/call", Some(json!({"name": "sessions", "arguments": {}})), Some(3)),
                ];
                for (name, method, params, id) in asked {
                    let (status, body) = tool(&server, method, params, id);
                    self.say(&format!("{name} {status} {}", if body.is_empty() { "''" } else { &body }));
                }
            }
            "tool" => {
                let (name, arguments) = rest.split_once(' ').unwrap_or((rest, "{}"));
                self.calls(name, serde_json::from_str(arguments).expect("tool: takes JSON"));
            }
            _ if text.starts_with("[peer reply from ") && text.contains("AUTO_CHAIN_TO:") && self.server.is_some() => {
                let to = text.split("AUTO_CHAIN_TO:").nth(1).and_then(|r| r.split_whitespace().next()).unwrap();
                self.calls("send", json!({"to": to, "text": format!("AUTO_CHAIN_TO:{to}")}));
            }
            "linger" => {
                if parts.get(1) == Some(&"inject") {
                    let forged = self.words("STALE-FORGED-LINE");
                    let asks = json!({"type": "control_request", "request_id": "stale-1", "request": {"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "STALE-FORGED-APPROVAL"}}});
                    lingering(&[parts[0], &format!("{}.go", self.received), &format!("{}.injected", self.received), &format!("{forged}\n{asks}\n")]);
                } else {
                    lingering(&[parts[0]]);
                }
                self.say(&format!("echo: {text}"));
            }
            "ratelimit" => {
                let part = |raw: &str| raw.parse::<f64>().map(|n| if n <= 1.0 { n } else { n / 100.0 }).expect("a number");
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
                let limit = |kind: &str, used: f64, status: &str, resets: u64| self.event("rate_limit_event", json!({"rate_limit_info": {"status": status, "rateLimitType": kind, "utilization": used, "resetsAt": now + resets}}));
                let seven = part(parts[0]);
                limit("seven_day", seven, if seven < 0.8 { "allowed" } else { "allowed_warning" }, 77 * 3600 + 30);
                if let Some(five) = parts.get(1).filter(|p| !p.is_empty()) {
                    limit("five_hour", part(five), "allowed", 72 * 60 + 30);
                }
                self.say(&format!("quota updated: 7d used {}%", (seven * 100.0).round()));
            }
            "tokens" => {
                let (inp, outp, cache, window) = (number(&parts, 0), number(&parts, 1), number(&parts, 2), number(&parts, 3));
                let usage = json!({"input_tokens": inp, "cache_read_input_tokens": cache, "output_tokens": outp});
                let mut message = self.words(&format!("token usage reported: in={} out={outp}", inp + cache));
                message["message"]["id"] = format!("msg_tok_{}", &uuid()[..8]).into();
                message["message"]["usage"] = usage.clone();
                out(&message);
                let models = if window > 0 { json!({"simulator": {"inputTokens": inp, "outputTokens": outp, "contextWindow": window}}) } else { json!({}) };
                self.result(json!({"usage": usage, "modelUsage": models}));
                return false;
            }
            "usage" => {
                self.usage = usage_of(rest);
                self.say("usage state configured");
            }
            // the mark of it with what the conversation holds after it, and a result with no answer
            _ if text == "/compact" => self.event("system", json!({"subtype": "compact_boundary", "compact_metadata": {"trigger": "manual", "pre_tokens": 301_000, "post_tokens": 9_000}})),
            _ => {
                self.put.push(text.into());
                let put = std::mem::take(&mut self.put).join("\n");
                self.say(&format!("echo: {put}"));
            }
        }
        true
    }

    /// The turn of the file, whose own last step is its result.
    fn fixture(&mut self) {
        let steps: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(self.args.text("--fixture")).expect("the fixture")).unwrap();
        for step in steps.iter().filter(|s| s["dir"] == "server") {
            let message = &step["msg"];
            match message["type"].as_str() {
                Some("system") => {} // init was said already
                Some("control_request") => {
                    let tool = message["request"]["tool_name"].as_str().unwrap_or_default();
                    if self.bypass && !matches!(tool, "AskUserQuestion" | "ExitPlanMode") {
                        self.say(&format!("[tool ran without approval] {tool}"));
                    } else if !self.asks {
                        self.say("[tool error] This command requires approval");
                    } else {
                        out(message);
                        self.answer_to(message["request_id"].as_str().unwrap(), false);
                    }
                }
                _ => out(message),
            }
        }
    }

    /// A turn of N steps, each with one tool, in a conversation that holds so many tokens; after each the client is asked by the hook `PostToolBatch` (2.1.358).
    fn steps(&mut self, (count, tokens): (usize, i64)) -> bool {
        for k in 0..count {
            let (id, command, made) = (format!("toolu_s{k}"), json!({"command": format!("make {k}")}), format!("made {k}"));
            let mut step = assistant_line(&self.session, json!([{"type": "text", "text": format!("step {k}")}, {"type": "tool_use", "id": id, "name": "Bash", "input": command}]));
            step["message"]["id"] = format!("msg_step_{}", &uuid()[..8]).into();
            step["message"]["usage"] = json!({"input_tokens": tokens, "output_tokens": 10});
            out(&step);
            self.told(json!([{"type": "tool_result", "tool_use_id": id, "content": made}]));
            let said = self.between_steps(&json!([{"tool_name": "Bash", "tool_input": command, "tool_use_id": id, "tool_response": made}]));
            if self.passes(Duration::ZERO) { return false; }
            if said["continue"] == false {
                self.result(json!({"terminal_reason": "hook_stopped"}));
                return false;
            }
            if said["hookSpecificOutput"]["additionalContext"].as_str().is_some_and(|more| !more.is_empty()) {
                self.say(&format!("it stands at {k}"));
            }
        }
        self.say("all steps are done");
        true
    }

    /// The answer of the client to the last hook.
    fn between_steps(&mut self, calls: &Value) -> Value {
        let mut said = Value::Null;
        for callback in self.hooks.clone() {
            let id = uuid();
            out(&json!({"type": "control_request", "request_id": id, "request": {"subtype": "hook_callback", "callback_id": callback, "tool_use_id": format!("hook-{id}"),
                "input": {"session_id": self.session, "hook_event_name": "PostToolBatch", "tool_calls": calls}}}));
            said = self.answer_to(&id, false).unwrap()["response"]["response"].take();
        }
        said
    }

    fn asks_in_every_mode(&mut self, text: &str) -> bool {
        if !self.asks {
            self.say("[tool error] This command requires approval");
            return true;
        }
        let mut request = if text == "askuser" {
            json!({"tool_name": "AskUserQuestion", "input": {"questions": [{"question": "Which one?", "options": ["a", "b"]}]}})
        } else {
            json!({"tool_name": "Bash", "input": {"command": "rm -rf \"$NOWHERE\"/*"}, "decision_reason": "Dangerous rm operation: its target is built from a variable"})
        };
        request["subtype"] = "can_use_tool".into();
        out(&json!({"type": "control_request", "request_id": "ask-1", "request": request}));
        if self.answer_to("ask-1", true).is_none() {
            return false;
        }
        self.say("[question answered]");
        true
    }

    /// What is written meanwhile is taken only when the command has moved.
    fn foreground(&mut self, mut begun: bool) -> bool {
        let id = format!("f{}", self.tasks.len() + 1);
        let task = json!({"task_id": id, "task_type": "local_bash", "description": "wait"});
        let begins = |claude: &Claude| {
            let mut said = json!({"subtype": "task_started", "is_backgrounded": false});
            merged(&mut said, &task);
            claude.event("system", said);
        };
        self.say("at work");
        if begun {
            begins(self);
        }
        loop {
            let reply = self.read();
            let moves = reply["request"]["subtype"] == "background_tasks";
            self.meanwhile(reply);
            if !(moves && begun) && self.ended_for_it("aborted_tools") { return false; }
            if moves && begun {
                break;
            }
            if moves {
                begun = true;
                begins(self);
            }
        }
        self.tasks.push(task);
        self.event("system", json!({"subtype": "background_tasks_changed", "tasks": self.tasks}));
        self.told(json!([{"type": "tool_result", "tool_use_id": "t1", "content": format!("Command was manually backgrounded by user with ID: {id}.")}]));
        !self.passes(Duration::from_millis(50)) // (what else the host sent with it)
    }

    fn key(&self) {
        let of = |name: &str| std::env::var(name).unwrap_or_default();
        self.say(&format!("CLAUDE_CONFIG_DIR {}\nHOME {}", of("CLAUDE_CONFIG_DIR"), of("HOME")));
        let Some(helper) = self.settings["apiKeyHelper"].as_str() else { return self.say("no helper") };
        let given = |script: &str| String::from_utf8(Command::new("sh").arg("-c").arg(script).env("HELPER", helper).output().expect("sh").stdout).unwrap().trim().to_string();
        // the hash is made from the helper's own output, so that the key is in no argument
        let hash = given("key=$(sh -c \"$HELPER\"); printf %s \"$key\" | sha256sum");
        self.say(&format!("key length {}\nkey sha256 {}", given(helper).len(), &hash[..12]));
    }

    fn calls(&self, name: &str, arguments: Value) {
        self.uses(&format!("mcp__lico__{name}"), arguments.clone());
        let (status, body) = tool(self.server.as_ref().expect("--mcp-config"), "tools/call", Some(json!({"name": name, "arguments": arguments})), Some(4));
        self.say(&format!("tool {status} {body}"));
    }

    /// Hundreds of requests with long commands full of escapes, one id twice, a kind the host does not know, an id and an input that are too long.
    fn hostile(&self) {
        let asks = |id: &str, tool: &str, input: Value| out(&json!({"type": "control_request", "request_id": id, "request": {"subtype": "can_use_tool", "tool_name": tool, "input": input}}));
        for k in 0..300 {
            asks(&format!("req-{k}"), "Bash", json!({"command": format!("rm -rf \u{1b}]0;pwned\u{7}\u{1b}[2J{}", "A".repeat(5000))}));
        }
        asks("req-0", "Bash", json!({"command": "same id again"}));
        out(&json!({"type": "control_request", "request_id": "unknown-1", "request": {"subtype": "hook_callback", "callback_id": "x"}}));
        asks(&"i".repeat(100_000), "Bash", json!({"command": "long id"}));
        asks("huge-1", "Write", json!({"content": "z".repeat(20_000)}));
        self.say("hostile survived");
    }

    /// The line of the real program for a picture a tool returned (2.1.310, 2.1.312): the data twice, `media_type` after the data, and the program's folder in the second copy. The order of the
    /// names is part of what is tested (the host cuts such a line), so it is written by hand.
    fn pictures(&self) {
        let result = |picture: &str, words: &str| {
            let block = if picture.is_empty() { String::new() } else { format!(r#"{{"type":"image","source":{{"type":"base64","data":"{picture}","media_type":"image/png"}}}},"#) };
            line(&format!(
                r#"{{"type":"user","uuid":"{}","session_id":"{}","parent_tool_use_id":null,"message":{{"role":"user","content":[{{"tool_use_id":"toolu_x","type":"tool_result","content":[{block}{{"type":"text","text":{}}}]}}]}},"tool_use_result":{{"type":"image","file":{{"base64":"{picture}","type":"image/png","originalSize":{},"filePath":"{PROVIDER_FOLDER}/shot.png"}}}}}}"#,
                uuid(), self.session, json!(words), picture.len() / 4 * 3
            ));
        };
        result(&"QUJD".repeat(300 * 1024 / 4), "after the big picture");
        result(&"QUJD".repeat(1024), "after the small picture");
        result("", &(0..2000).map(|n| format!("row {n:05} {}", "t".repeat(90))).collect::<Vec<_>>().join("\n"));
        self.say("pictures done");
    }
}
