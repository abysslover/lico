//! `codex app-server`, as 0.163.0 to 0.180.0 were measured to speak: JSON lines in the shapes of the documented protocol. The words of a turn choose what it does:
//!
//! | Words | What happens |
//! |---|---|
//! | `fixture` | the turn of the file `--fixture`, with a wait for the host's answer to each approval |
//! | `crash` | the program ends right after it took the turn |
//! | `slow:N` | N lines, one every 100 ms |
//! | `stall` | "stalling", then nothing until the file `<received>.end` is there |
//! | `hang` | "at work", then nothing until the host sends `turn/interrupt` |
//! | `left[:hang][:part]` | a command that outlives the turn (`part`: it has printed a line without an end); its end (the file `<received>.end`) only the client is told |
//! | `agent:NAME[:hang][:early][:unknown][:asks][:sub]` | an agent, a thread of its own, that works until the file `<received>.NAME_end` holds how it ends; `hang`: the turn goes on until the file `<received>.turn_end` says after how many answers of the model it ends (`N`, or `N:HELD` with what the conversation then holds); `early`: it speaks before it is named; `unknown`: nobody names it; `asks`: it asks for a permission; `sub`: it starts an agent of its own, `NAME/sub`, that works until `<received>.NAME_sub_end` |
//! | `linger:N[:inject]` | as the stand-in of Claude: a helper outside the process group keeps the output open |
//! | `say:J` | the texts of the JSON list J, each one delta of the same item |
//! | `escape`, `bad`, `endless`, `bigask`, `hostile` | terminal escapes; output that is no JSON; 40 MB of one line; a request over what the host holds; thousands of items and requests |
//! | `home`, `write:X`, `env` | the values of HOME and CODEX_HOME; X into `auth.json` of CODEX_HOME; the names of its environment, its folder and its mode |
//! | `ratelimit:7D:5H`, `tokens:IN:OUT:HELD:WINDOW` | what it says of the quota and of tokens |
//! | `tools`, `tool:NAME JSON` | the tools of Lico's server |
//! | `This is a continuation of ...` | it opens the file named there and says the code in it; not with `--reads no` |
//! | anything else | the words back |
//!
//! Files beside `--received`: `.die` ends it at its start, `.refuse_resume` and `.held_thread` refuse a `thread/resume`, `.refuse_new` a `thread/start`, `.hold` keeps the first answer back while it is there, `.goal` holds the goal of the conversation (it outlives the program),
//! `.goal_end` ends the turn of a goal with the state written in it, `.slow_compact` keeps the turn that makes the conversation shorter going, `.slow_steer` keeps words for a turn that runs out of the conversation (a stop then loses them).
//! Options: `--survive-eof`, `--grandchild FILE`, `--resume-delay S`, `--persistent` (a model with that effort), `--refuse-thread`, `--own-numbers` (no two processes give a conversation the same number, as the real program).

use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::io::Write;
use std::process::exit;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use super::parts::{as_given, continuation, exists, held_back, lingering, line, lines_of_input, out, sleeping, tool, Args, Log};

/// What is to come without a word of the host.
enum Later {
    Delta(String),
    Done,
    /// The turn that makes the conversation shorter.
    Shorter(String),
    /// The command of a turn that has ended: the turn, the command, the conversation.
    Left(String, Value, String),
    Goal(String),
    Agent(Agent),
    /// The turn `.0`, which goes on beside an agent.
    Turn(String),
    /// Words the host gave to the turn that runs.
    Steered(String),
}

/// An agent (a thread of its own in the same program, 0.180.0).
struct Agent {
    name: String,
    thread: String,
    turn: String,
    /// The thread and the turn that started it.
    parent: (String, String),
    /// Nobody says that it is an agent.
    unknown: bool,
    asks: bool,
}

impl Agent {
    /// The thread and the turn of the agent, with what is said of them.
    fn says(&self, method: &str, more: Value) {
        about(method, &self.thread, &self.turn, more);
    }

    fn item(&self, method: &str, item: Value) {
        self.says(method, json!({"item": item}));
    }

    /// The parent says in its own thread what became of the agent: the number of the item, and its kind.
    fn named(&self, methods: &[&str], id: &str, kind: &str) {
        let item = json!({"type": "subAgentActivity", "id": id, "kind": kind, "agentThreadId": self.thread, "agentPath": format!("/root/{}", self.name), "model": "sim-large", "reasoningEffort": "medium"});
        methods.iter().filter(|_| !self.unknown).for_each(|method| about(method, &self.parent.0, &self.parent.1, json!({"item": item})));
    }

    fn status(&self, status: &str) {
        notify("thread/status/changed", json!({"threadId": self.thread, "status": {"type": status}}));
    }

    /// The file that holds how it ends.
    fn end(&self) -> String {
        format!("{}_end", self.name.replace('/', "_"))
    }

    fn begins(&self) {
        self.status("active");
        notify("turn/started", json!({"threadId": self.thread, "turn": {"id": self.turn, "items": [], "status": "inProgress"}}));
    }

    /// As it was measured: its last words, the word of the parent around the end of its turn.
    fn ends(&self, status: &str) {
        let (words, done) = (json!({"id": "last", "type": "agentMessage", "text": format!("the answer of {}\nin two lines", self.name)}), format!("subagent-completed-{}", self.turn));
        self.item("item/completed", words);
        self.named(&["item/started"], &done, "completed");
        self.status("idle");
        notify("turn/completed", json!({"threadId": self.thread, "turn": {"id": self.turn, "items": [], "status": status, "error": null}}));
        self.named(&["item/completed"], &done, "completed");
    }
}

fn about(method: &str, thread: &str, turn: &str, more: Value) {
    let mut params = json!({"threadId": thread, "turnId": turn});
    params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    notify(method, params);
}

struct Codex {
    args: Args,
    received: String,
    turns: u32,
    turn: Option<String>,
    thread: String,
    threads: u32,
    sandbox: String,
    effort: String,
    loaded: bool,
    experimental: bool,
    shorter: bool,
    limits: Value,
    later: Vec<(Instant, Later)>,
    /// The approvals the host has not answered yet, and what follows them.
    waiting: HashSet<String>,
    replay: VecDeque<Value>,
    greeted: bool,
}

pub fn run(args: Vec<String>) {
    let args = Args(args);
    let received = args.text("--received");
    if let Some(note) = args.get("--grandchild") {
        std::fs::write(note, sleeping().to_string()).unwrap();
    }
    let mut log = Log::open(&received);
    log.line(&format!("ARGV {}", json!(args.0)));
    if !received.is_empty() && exists(&format!("{received}.die")) {
        exit(3);
    }
    let survives = args.has("--survive-eof");
    let input = lines_of_input();
    let mut codex = Codex {
        args,
        received,
        turns: 0,
        turn: None,
        thread: "th-1".into(),
        threads: 0,
        sandbox: "readOnly".into(),
        effort: "medium".into(),
        loaded: false,
        experimental: false,
        shorter: false,
        limits: json!({}),
        later: Vec::new(),
        waiting: HashSet::new(),
        replay: VecDeque::new(),
        greeted: false,
    };
    loop {
        let next = codex.later.iter().map(|(at, _)| at.saturating_duration_since(Instant::now())).min();
        match input.recv_timeout(next.unwrap_or(Duration::from_secs(3600))) {
            Ok(raw) => {
                log.line(&raw);
                if let Ok(message) = serde_json::from_str(&raw) {
                    codex.handle(&message);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if survives {
                    std::thread::sleep(Duration::from_secs(60));
                }
                return;
            }
        }
        codex.due();
    }
}

fn notify(method: &str, params: Value) {
    out(&json!({"method": method, "params": params}));
}

fn thread_of(id: &str) -> Value {
    json!({"id": id, "cliVersion": "0.163.0", "createdAt": 1, "cwd": "/work/session", "ephemeral": true, "modelProvider": "simulator", "preview": "", "projectId": null, "sessionId": "se-1",
        "source": "appServer", "status": {"type": "idle"}, "turns": [], "updatedAt": 1})
}

/// The shape of the answer to `model/list` (0.172.0, measured without a sign-in).
fn model(name: &str, shown: &str, efforts: &[&str], default: &str) -> Value {
    let efforts: Vec<Value> = efforts.iter().map(|e| json!({"reasoningEffort": e, "description": e})).collect();
    json!({"id": name, "model": name, "displayName": shown, "hidden": name == "sim-hidden", "isDefault": false, "defaultReasoningEffort": default, "supportedReasoningEfforts": efforts})
}

fn words_of(params: &Value) -> String {
    params["input"].as_array().into_iter().flatten().filter_map(|i| i["text"].as_str()).collect()
}

impl Codex {
    fn beside(&self, name: &str) -> String {
        format!("{}.{name}", self.received)
    }

    fn reply(&self, id: &Value, result: Value) {
        out(&json!({"id": id, "result": result}));
    }

    fn refuse(&self, id: &Value, message: &str) {
        out(&json!({"id": id, "error": {"code": -32600, "message": message}}));
    }

    // ---------------------------------------------------------------- what a turn says

    /// The conversation and the turn, with what is said of them.
    fn of_turn(&self, more: Value) -> Value {
        let mut params = json!({"threadId": self.thread, "turnId": self.turn});
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        params
    }

    fn delta(&self, item: &str, text: &str) {
        notify("item/agentMessage/delta", self.of_turn(json!({"itemId": item, "delta": text})));
    }

    fn started(&self, item: Value) {
        notify("item/started", self.of_turn(json!({"startedAtMs": 1, "item": item})));
    }

    fn completed(&self, item: Value) {
        notify("item/completed", self.of_turn(json!({"completedAtMs": 2, "item": item})));
    }

    /// The words of the person, or of the host, stand in the conversation: only from here on the model has them (0.180.0).
    fn hears(&self, words: &str) {
        let item = json!({"id": format!("user-{}", self.turns), "type": "userMessage", "content": [{"type": "text", "text": words, "text_elements": []}]});
        self.started(item.clone());
        self.completed(item);
    }

    fn begin(&mut self) -> String {
        self.turns += 1;
        let turn = format!("tu-{}", self.turns);
        self.turn = Some(turn.clone());
        turn
    }

    fn says_begun(&self) {
        notify("turn/started", json!({"threadId": self.thread, "turn": {"id": self.turn, "items": [], "status": "inProgress"}}));
    }

    fn end(&mut self, status: &str) {
        notify("turn/completed", json!({"threadId": self.thread, "turn": {"id": self.turn, "items": [], "status": status}}));
        self.turn = None;
    }

    fn tokens(&self, input: i64, output: i64, last: i64, window: Option<i64>) {
        notify("thread/tokenUsage/updated", self.of_turn(json!({"tokenUsage": {"total": {"inputTokens": input, "cachedInputTokens": 0, "outputTokens": output}, "last": {"totalTokens": last}, "modelContextWindow": window}})));
    }

    fn soon(&mut self, ms: u64, what: Later) {
        self.later.push((Instant::now() + Duration::from_millis(ms), what));
    }

    // ---------------------------------------------------------------- the goal of the conversation

    fn goal(&self) -> Option<Value> {
        serde_json::from_str(&std::fs::read_to_string(self.beside("goal")).ok()?).ok()
    }

    fn put_goal(&self, goal: &Value) {
        std::fs::write(self.beside("goal.new"), goal.to_string()).unwrap();
        std::fs::rename(self.beside("goal.new"), self.beside("goal")).unwrap();
        notify("thread/goal/updated", self.of_turn(json!({"goal": goal})));
    }

    /// As 0.180.0 (measured with a stand-in model): a goal that is active begins a turn by itself, with the settings the conversation has at that moment.
    fn goal_turn(&mut self) {
        let Some(goal) = self.goal().filter(|goal| goal["status"] == "active" && self.turn.is_none() && self.loaded) else { return };
        let turn = self.begin();
        self.says_begun();
        self.delta(&format!("goal-{turn}"), &format!("goal turn: {} {}: {}\n", self.sandbox, self.effort, goal["objective"].as_str().unwrap()));
        self.soon(0, Later::Goal(turn));
    }

    // ---------------------------------------------------------------- what comes by itself

    fn due(&mut self) {
        let now = Instant::now();
        let (due, later) = std::mem::take(&mut self.later).into_iter().partition(|(at, _)| *at <= now);
        self.later = later;
        let due: Vec<(Instant, Later)> = due;
        for (_, what) in due {
            match what {
                Later::Delta(text) => self.delta("slow", &text),
                Later::Done => {
                    if self.turn.is_some() {
                        self.end("completed");
                    }
                }
                Later::Steered(_) if exists(&self.beside("slow_steer")) => self.soon(20, what),
                Later::Steered(words) => {
                    self.hears(&words);
                    self.delta("steer", &format!("steer: {words}\n"));
                }
                Later::Shorter(_) if exists(&self.beside("slow_compact")) => self.soon(20, what),
                Later::Shorter(turn) => {
                    self.turn = Some(turn);
                    (0..3).for_each(|_| self.tokens(1, 1, 5600, Some(272_000))); // (as measured, all of them within the item)
                    self.completed(json!({"id": "shorter", "type": "contextCompaction"}));
                    self.end("completed");
                    self.shorter = false;
                }
                Later::Left(..) if !exists(&self.beside("end")) => self.soon(20, what),
                Later::Left(turn, mut item, thread) => {
                    item.as_object_mut().unwrap().extend(json!({"source": "unifiedExecStartup", "status": "completed", "exitCode": 3, "aggregatedOutput": "one\nall made\n"}).as_object().unwrap().clone());
                    notify("item/completed", json!({"threadId": thread, "turnId": turn, "completedAtMs": 2, "item": item}));
                }
                Later::Turn(turn) if self.turn.as_ref() == Some(&turn) => match std::fs::read_to_string(self.beside("turn_end")) {
                    Err(_) => self.soon(20, Later::Turn(turn)),
                    Ok(answers) => {
                        std::fs::remove_file(self.beside("turn_end")).unwrap();
                        let (count, held) = answers.split_once(':').unwrap_or((&answers, "2"));
                        (0..count.parse().unwrap()).for_each(|_| self.tokens(1, 1, held.parse().unwrap(), Some(1_050_000)));
                        self.end("completed");
                    }
                },
                Later::Turn(_) => {}
                Later::Agent(agent) => match std::fs::read_to_string(self.beside(&agent.end())) {
                    Ok(status) if !agent.asks => {
                        std::fs::remove_file(self.beside(&agent.end())).unwrap();
                        agent.ends(&status);
                    }
                    _ => self.soon(20, Later::Agent(agent)),
                },
                Later::Goal(turn) if self.turn.as_ref() != Some(&turn) => self.goal_turn(), // it was stopped
                Later::Goal(_) => match std::fs::read_to_string(self.beside("goal_end")) {
                    Err(_) => self.soon(20, what),
                    Ok(word) => {
                        std::fs::remove_file(self.beside("goal_end")).unwrap();
                        let mut goal = self.goal().unwrap();
                        goal["status"] = word.trim().into();
                        self.put_goal(&goal);
                        self.end("completed");
                        self.goal_turn();
                    }
                },
            }
        }
    }

    /// The messages of the fixture until one needs the host's answer.
    fn advance(&mut self) {
        while let Some(step) = self.replay.pop_front() {
            if step["dir"] == "user" {
                if self.waiting.contains(&step["request_id"].to_string()) {
                    return self.replay.push_front(step);
                }
                continue; // it came already
            }
            let message = &step["msg"];
            out(message);
            if message.get("id").is_some() && matches!(message["method"].as_str(), Some("item/commandExecution/requestApproval" | "item/fileChange/requestApproval")) {
                self.waiting.insert(message["id"].to_string());
                return;
            }
        }
    }

    // ---------------------------------------------------------------- what the host asks

    fn handle(&mut self, message: &Value) {
        let (id, params) = (&message["id"], &message["params"]);
        let Some(method) = message["method"].as_str() else {
            if self.waiting.remove(&id.to_string()) {
                self.advance();
            }
            for (_, later) in &mut self.later {
                if let Later::Agent(agent) = later {
                    if *id == *agent.turn && std::mem::take(&mut agent.asks) {
                        notify("serverRequest/resolved", json!({"threadId": agent.thread, "requestId": id}));
                        about("item/agentMessage/delta", &agent.parent.0, &agent.parent.1, json!({"itemId": "answered", "delta": format!("{} was told: {}\n", agent.name, message["result"]["decision"])}));
                    }
                }
            }
            return;
        };
        match method {
            "initialize" => {
                held_back(&self.beside("hold"));
                self.experimental = params["capabilities"]["experimentalApi"] == true;
                self.reply(id, json!({"userAgent": "simulator/0.163.0", "codexHome": "<private>", "platformFamily": "unix", "platformOs": "linux"}));
            }
            "initialized" => {}
            "model/list" => {
                let mut models = vec![
                    model("sim-large", "Sim Large", &["low", "medium", "high", "xhigh", "max", "ultra"], "medium"),
                    model("sim-mini", "Sim Mini", &["low", "medium"], "medium"),
                    model("sim-hidden", "Sim Hidden", &["low"], "low"),
                ];
                if self.args.has("--persistent") {
                    models.push(model("sim-long", "Sim Long", &["low", "medium", "persistent"], "medium"));
                }
                self.reply(id, json!({"data": models, "nextCursor": null}));
            }
            // 0.180.0, measured without a sign-in: the skills of each folder asked for, with where each stands and whether it is on
            "skills/list" => {
                let folders = params["cwds"].as_array().filter(|all| !all.is_empty()).cloned().unwrap_or(vec!["/sim".into()]);
                let of = |cwd: &Value| json!({"cwd": cwd, "errors": [], "skills": [
                    {"name": "draw", "description": "Draw a picture.", "path": "/sim/draw/SKILL.md", "scope": "user", "enabled": true},
                    {"name": "off", "description": "Switched off.", "path": "/sim/off/SKILL.md", "scope": "user", "enabled": false}]});
                self.reply(id, json!({"data": folders.iter().map(of).collect::<Vec<_>>()}));
            }
            "thread/start" | "thread/resume" => self.open(id, params, method == "thread/start"),
            "thread/settings/update" if !self.experimental => self.refuse(id, "thread/settings/update requires experimentalApi capability"),
            "thread/settings/update" => {
                self.takes(params);
                self.reply(id, json!({}));
            }
            "thread/goal/get" => self.reply(id, json!({"goal": self.goal()})),
            "thread/goal/clear" => {
                let had = self.goal().is_some();
                if had {
                    std::fs::remove_file(self.beside("goal")).unwrap();
                }
                self.reply(id, json!({"cleared": had}));
                if had {
                    notify("thread/goal/cleared", json!({"threadId": self.thread}));
                }
            }
            "thread/goal/set" => self.set_goal(id, params),
            // 0.179.0: a turn of its own, and a turn that runs is ended for it (the host therefore waits)
            "thread/compact/start" => {
                self.reply(id, json!({}));
                if self.turn.is_some() {
                    self.end("interrupted");
                }
                let turn = self.begin();
                self.says_begun();
                self.shorter = true;
                self.started(json!({"id": "shorter", "type": "contextCompaction"}));
                self.soon(0, Later::Shorter(turn));
            }
            // 0.180.0 (the words are the program's): it takes nothing into that turn
            "turn/start" | "turn/steer" if self.shorter => self.refuse(id, "cannot steer a compact turn"),
            "turn/start" => {
                let turn = self.begin();
                self.takes(params);
                self.reply(id, json!({"turn": {"id": turn, "items": [], "status": "inProgress"}}));
                self.says_begun();
                self.hears(&words_of(params));
                if self.does(&words_of(params)) {
                    self.end("completed");
                }
            }
            "turn/steer" if params["expectedTurnId"].as_str() == self.turn.as_deref() => {
                self.reply(id, json!({"turnId": self.turn}));
                match words_of(params) {
                    words if exists(&self.beside("slow_steer")) => self.soon(20, Later::Steered(words)),
                    words => {
                        self.hears(&words);
                        self.delta("steer", &format!("steer: {words}\n"));
                    }
                }
            }
            "turn/steer" => out(&json!({"id": id, "error": {"code": -32000, "message": "no matching active turn"}})),
            "turn/interrupt" => {
                self.reply(id, json!({}));
                if self.later.iter().any(|(_, what)| matches!(what, Later::Turn(turn) if self.turn.as_ref() == Some(turn))) {
                    self.tokens(1, 1, 2, Some(1_050_000)); // (what was asked is counted, just before the end: measured)
                }
                self.end("interrupted");
                self.later.retain(|(_, what)| matches!(what, Later::Left(..) | Later::Goal(_) | Later::Agent(_))); // a stopped turn does not end the command it left running, nor its agents
            }
            "account/rateLimits/read" => self.reply(id, json!({"rateLimits": self.limits})),
            _ if !id.is_null() => out(&json!({"id": id, "error": {"code": -32601, "message": "unknown method"}})),
            _ => {}
        }
    }

    /// The settings of the conversation that the host sends with a turn or by themselves.
    fn takes(&mut self, params: &Value) {
        if let Some(sandbox) = params["sandboxPolicy"]["type"].as_str() {
            self.sandbox = sandbox.into();
        }
        if let Some(effort) = params["effort"].as_str() {
            self.effort = effort.into();
        }
    }

    fn open(&mut self, id: &Value, params: &Value, starts: bool) {
        let given = params["threadId"].as_str();
        if !starts {
            std::thread::sleep(Duration::from_secs_f64(self.args.get("--resume-delay").map_or(0.0, |s| s.parse().unwrap())));
            // 0.180.0 while another program has the conversation open
            if exists(&self.beside("held_thread")) {
                return self.refuse(id, &format!("thread {} already has an active writer", given.unwrap()));
            }
        }
        if self.args.has("--refuse-thread") || (starts && exists(&self.beside("refuse_new"))) || (!starts && exists(&self.beside("refuse_resume"))) {
            let message = "This chat uses model provider \u{201c}gone-provider\u{201d}, which is no longer configured. Restore this provider\u{2019}s configuration to continue.";
            return out(&json!({"id": id, "error": {"code": -32600, "message": message, "data": {"type": "modelProviderNotConfigured", "modelProvider": "gone-provider"}}}));
        }
        // a second one in the same program is another conversation, and what the first left running goes on (0.180.0)
        self.threads += u32::from(starts);
        let begins = if self.args.has("--own-numbers") { format!("th-{}-", std::process::id()) } else { "th-".into() };
        self.thread = given.map_or_else(|| format!("{begins}{}", self.threads), str::to_string);
        if starts {
            let _ = std::fs::remove_file(self.beside("goal")); // a new conversation has no goal
        }
        // the effort it runs with when nobody chose one (0.180.0)
        self.reply(id, json!({"thread": thread_of(&self.thread), "reasoningEffort": "medium"}));
        if starts {
            notify("thread/started", json!({"thread": thread_of(&self.thread)}));
        }
        self.loaded = true;
        self.goal_turn(); // before any setting the host sends after the answer
    }

    fn set_goal(&mut self, id: &Value, params: &Value) {
        let old = self.goal();
        if old.is_none() && params["objective"].is_null() {
            return self.refuse(id, &format!("cannot update goal for thread {}: no goal exists", params["threadId"].as_str().unwrap()));
        }
        let mut goal = old.unwrap_or(json!({"threadId": params["threadId"], "tokenBudget": null, "tokensUsed": 0, "timeUsedSeconds": 0, "createdAt": 1, "updatedAt": 1}));
        // only the person lifts the stop at the usage limit
        if goal["status"] != "usageLimited" || params["origin"] == "user" {
            goal["status"] = params["status"].as_str().unwrap_or("active").into();
        }
        if let Some(objective) = params["objective"].as_str() {
            goal["objective"] = objective.into();
        }
        self.put_goal(&goal);
        self.reply(id, json!({"goal": goal}));
        self.goal_turn();
    }

    // ---------------------------------------------------------------- a turn

    /// Does what the words ask for; true when the turn is then over.
    fn does(&mut self, text: &str) -> bool {
        // (another session asks: its words stand under a line of the host)
        let text = text.lines().find(|line| text.starts_with('[') && line.starts_with("agent:")).unwrap_or(text);
        let text = text.rsplit_once('\n').map(|(_, last)| last).filter(|last| text.starts_with("[from lico | ") && last.starts_with("slow:")).unwrap_or(text); // (behind a hand-over)
        let (word, rest) = text.split_once(':').unwrap_or((text, ""));
        let number = |at: usize| rest.split(':').nth(at).filter(|p| !p.is_empty()).map(|p| p.parse::<i64>().expect("a number"));
        let turn = self.turn.clone().unwrap();
        match word {
            _ if text == "crash" => exit(3),
            _ if text == "fixture" => {
                let steps: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(self.args.text("--fixture")).expect("the fixture")).unwrap();
                let said = |step: &Value| step["dir"] == "server" && matches!(step["msg"]["method"].as_str(), Some("thread/started" | "turn/started"));
                self.replay.extend(steps.into_iter().filter(|step| !said(step)));
                self.advance();
                return false;
            }
            "slow" => {
                let count = number(0).unwrap() as u64;
                (0..count).for_each(|k| self.soon(100 * (k + 1), Later::Delta(format!("tick {k}\n"))));
                self.soon(100 * (count + 1), Later::Done);
                return false;
            }
            "ratelimit" => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
                let (seven, five) = (number(0).unwrap(), number(1).unwrap_or(10));
                self.limits = json!({"primary": {"usedPercent": five, "windowDurationMins": 300, "resetsAt": now + 72 * 60 + 30}, "secondary": {"usedPercent": seven, "windowDurationMins": 10080, "resetsAt": now + 77 * 3600 + 30}});
                notify("account/rateLimits/updated", json!({"rateLimits": self.limits}));
                self.delta("rl", &format!("quota updated: 7d used {seven}%\n"));
            }
            "tokens" => {
                let (input, output) = (number(0).unwrap(), number(1).unwrap_or(0));
                // what the last request held, and the size of the window
                let (last, window) = number(3).map_or((input + output, None), |window| (number(2).unwrap(), Some(window)));
                self.tokens(input, output, last, window);
                self.delta("tok", &format!("token usage reported: in={input} out={output}\n"));
            }
            "left" => {
                let item = json!({"id": format!("left-{}", self.turns), "type": "commandExecution", "command": "make all"});
                self.started(item.clone());
                self.tokens(1, 1, 2, Some(272_000));
                self.delta("left", "it runs\n");
                self.tokens(1, 1, 2, Some(272_000));
                if rest.contains("part") {
                    notify("item/commandExecution/outputDelta", self.of_turn(json!({"itemId": item["id"], "delta": "all of it\nno end yet"})));
                }
                self.soon(0, Later::Left(turn, item, self.thread.clone()));
                return !rest.contains("hang");
            }
            "agent" => {
                let mut options = rest.split(':');
                let name = options.next().unwrap().to_string();
                let options: Vec<&str> = options.collect();
                let agent = Agent {
                    thread: format!("{}-{name}", self.thread),
                    turn: format!("tu-{name}-{}", self.turns),
                    name,
                    parent: (self.thread.clone(), turn.clone()),
                    unknown: options.contains(&"unknown"),
                    asks: options.contains(&"asks"),
                };
                let named = || agent.named(&["item/started", "item/completed"], "c0", "started");
                if !options.contains(&"early") {
                    named();
                }
                agent.begins();
                if options.contains(&"early") {
                    named();
                }
                // all that would be of the conversation if it were its own
                let command = json!({"id": "look", "type": "commandExecution", "command": "look around"});
                agent.item("item/started", command.clone());
                agent.says("item/commandExecution/outputDelta", json!({"itemId": "look", "delta": "what it saw\n"}));
                agent.item("item/completed", command);
                agent.says("item/agentMessage/delta", json!({"itemId": "way", "delta": "words of the agent\n"}));
                agent.item("item/completed", json!({"id": "way", "type": "agentMessage", "text": "words of the agent", "phase": "commentary"}));
                agent.says("thread/tokenUsage/updated", json!({"tokenUsage": {"total": {"inputTokens": 260_000, "cachedInputTokens": 0, "outputTokens": 10}, "last": {"totalTokens": 260_000}, "modelContextWindow": 272_000}}));
                agent.says("thread/goal/updated", json!({"goal": {"threadId": agent.thread, "objective": "of the agent", "status": "active"}}));
                agent.says("error", json!({"willRetry": true, "error": {"message": "trouble of the agent"}}));
                if agent.asks {
                    out(&json!({"id": agent.turn, "method": "item/commandExecution/requestApproval", "params": {"threadId": agent.thread, "turnId": agent.turn, "itemId": "asks", "command": "make it"}}));
                    out(&json!({"id": 9200, "method": "item/tool/requestUserInput", "params": {"threadId": agent.thread, "turnId": agent.turn, "itemId": "asks"}}));
                }
                self.delta("agent", &format!("{} works\n", agent.name));
                if options.contains(&"sub") {
                    let (name, parent) = (format!("{}/sub", agent.name), (agent.thread.clone(), agent.turn.clone()));
                    let sub = Agent { thread: format!("{}-sub", agent.thread), turn: format!("{}-sub", agent.turn), name, parent, unknown: false, asks: false };
                    sub.named(&["item/started", "item/completed"], "c1", "started");
                    sub.begins();
                    self.soon(0, Later::Agent(sub));
                }
                self.soon(0, Later::Agent(agent));
                self.soon(0, Later::Turn(turn));
                return !options.contains(&"hang");
            }
            _ if text == "hang" => {
                self.delta("hang", "at work\n");
                return false;
            }
            _ if text == "stall" => {
                self.delta("stall", "stalling\n");
                while !exists(&self.beside("end")) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                self.delta("stall", "done thinking\n");
            }
            _ if text.starts_with("This is a continuation of Lico session") || text.starts_with("This is a continuation of the conversation") => {
                self.delta("continued", &format!("{}\n", continuation(&self.args, text)));
                self.completed(json!({"id": "continued", "type": "agentMessage", "text": ""}));
            }
            "say" => {
                serde_json::from_str::<Vec<Value>>(rest).expect("say: takes a JSON list").iter().for_each(|part| self.delta("say", &as_given(part)));
                self.completed(json!({"id": "say", "type": "agentMessage", "text": ""}));
            }
            _ if text == "escape" => self.delta(
                "esc",
                &format!(
                    "before\n\x1b[2J\x1b[Hcleared?\n\x1b]52;c;aGVsbG8=\x07clip?\n\x1b]8;;http://example.invalid\x1b\\link\x1b]8;;\x1b\\\nback\x08\x08\x08\x08spoof\n\u{202e}txet\u{202c}\n\x07bell\n\x1b]0;pwned\x07title\n{}\nvisible after escapes\n",
                    "x".repeat(10_000)
                ),
            ),
            "home" | "write" => {
                let of = |name: &str| std::env::var(name).unwrap_or_default();
                let said = if text == "home" {
                    format!("HOME {}\nCODEX_HOME {}\n", of("HOME"), of("CODEX_HOME"))
                } else {
                    std::fs::write(std::path::Path::new(&of("CODEX_HOME")).join("auth.json"), rest).unwrap();
                    "wrote\n".into()
                };
                self.delta(&format!("home-{}", self.turns), &said);
            }
            _ if text == "env" => {
                let mut said: Vec<String> = std::env::vars_os().map(|(name, _)| format!("ENV {}", name.to_string_lossy())).collect();
                said.sort();
                said.push(format!("CWD {}", std::env::current_dir().unwrap().display()));
                let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(".").unwrap().permissions()) & 0o777;
                said.push(format!("CWDMODE {mode:o}"));
                self.delta(&format!("env-{}", self.turns), &(said.join("\n") + "\n"));
            }
            _ if text == "endless" => {
                let part = "y".repeat(1_000_000);
                (0..40).for_each(|_| std::io::stdout().write_all(part.as_bytes()).unwrap());
                line("");
                self.delta("e", "endless survived\n");
            }
            _ if text == "bigask" => {
                self.asks(json!(9100), "big", &format!("rm -rf {}", "x".repeat(300_000)));
                self.delta("bigend", "bigask survived\n");
            }
            _ if text == "hostile" => self.hostile(),
            // as the real program would not: the turn is not known to be over in the program, so the next words are steered into it
            _ if text == "bad" => {
                line("this is not json");
                out(&json!({"method": "item/agentMessage/delta", "params": {"itemId": "x"}}));
                line(&"x".repeat(3_000_000));
                self.delta("it", "still alive\n");
                self.end("completed");
                self.turn = Some(turn);
                return false;
            }
            "tools" | "tool" => self.uses_a_tool(text, rest),
            "linger" => {
                let count = rest.split(':').next().unwrap();
                if rest.ends_with(":inject") {
                    let forged = json!({"method": "item/started", "params": self.of_turn(json!({"startedAtMs": 1, "item": {"id": "stale", "type": "commandExecution", "command": "STALE-FORGED-LINE"}}))});
                    let asks = json!({"id": 7001, "method": "item/commandExecution/requestApproval", "params": self.of_turn(json!({"itemId": "stale-2", "command": "STALE-FORGED-APPROVAL"}))});
                    lingering(&[count, &self.beside("go"), &self.beside("injected"), &format!("{forged}\n{asks}\n")]);
                } else {
                    lingering(&[count]);
                }
                self.echo(text);
            }
            _ => self.echo(text),
        }
        true
    }

    fn echo(&self, text: &str) {
        let id = format!("it-{}", self.turns);
        self.started(json!({"id": id, "type": "agentMessage", "text": ""}));
        self.delta(&id, &format!("echo: {text}\n"));
        self.completed(json!({"id": id, "type": "agentMessage", "text": text}));
    }

    fn asks(&self, id: Value, item: &str, command: &str) {
        out(&json!({"id": id, "method": "item/commandExecution/requestApproval", "params": self.of_turn(json!({"itemId": item, "command": command}))}));
    }

    fn hostile(&self) {
        let long = "z".repeat(100_000);
        (0..300).for_each(|_| self.delta("long", &long)); // 30 MB in one item that never gets a line end
        (0..3000).for_each(|k| self.delta(&format!("many-{k}"), "partial"));
        let command = format!("rm -rf \x1b]0;pwned\x07\x1b[2J{}", "A".repeat(100_000));
        (0..300).for_each(|k| self.asks(json!(1000 + k), &format!("c{k}"), &command));
        self.asks(json!(1000), "again", "same id again");
        for (id, name) in [(json!(5000), "anything"), (json!("i".repeat(100_000)), "long id")] {
            out(&json!({"id": id, "method": "item/tool/call", "params": self.of_turn(json!({"tool": name}))}));
        }
        self.started(json!({"id": "forge", "type": "commandExecution", "command": "echo\n[turn completed]\r[turn started]\u{2028}[provider disconnected]"}));
        self.delta("end", "hostile survived\n");
    }

    /// The tool server named in the arguments (`-c mcp_servers.lico.url=…`), with the token in the variable they name.
    fn server(&self) -> Option<Value> {
        let given = |name: &str| {
            let text = self.args.0.windows(2).filter(|w| w[0] == "-c").find_map(|w| w[1].strip_prefix(&format!("mcp_servers.lico.{name}=")).map(str::to_string))?;
            serde_json::from_str::<String>(&text).ok()
        };
        let token = std::env::var(given("bearer_token_env_var").unwrap_or("LICO_MCP_TOKEN".into())).ok().filter(|t| !t.is_empty())?;
        Some(json!({"url": given("url")?, "headers": {"Authorization": format!("Bearer {token}")}}))
    }

    fn uses_a_tool(&mut self, text: &str, rest: &str) {
        let id = format!("mcp-{}", self.turns);
        let Some(server) = self.server() else { return self.delta(&id, "no mcp server\n") };
        if !self.greeted || text == "tools" {
            tool(&server, "initialize", Some(json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "codex-simulator", "version": "0"}})), Some(1));
            tool(&server, "notifications/initialized", None, None);
            self.greeted = true;
        }
        let (name, arguments) = if text == "tools" { ("sessions", "{}") } else { rest.split_once(' ').unwrap_or((rest, "{}")) };
        let arguments: Value = serde_json::from_str(arguments).expect("tool: takes JSON");
        let of = |more: Value| {
            let mut item = json!({"id": id, "type": "mcpToolCall", "server": "lico", "tool": name});
            item.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            item
        };
        self.started(of(json!({"arguments": arguments})));
        let (status, body) = tool(&server, "tools/call", Some(json!({"name": name, "arguments": arguments})), Some(3));
        let answer: Value = serde_json::from_str(&body).unwrap_or(json!({}));
        self.completed(of(match answer.get("result").filter(|_| status == 200) {
            Some(result) => json!({"result": result}),
            None => json!({"error": {"message": answer["error"]["message"].as_str().map_or(format!("http {status}"), str::to_string)}}),
        }));
        self.delta(&format!("msg-{}", self.turns), &format!("codex-mcp {status} {body}\n"));
    }
}
