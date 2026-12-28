//! The messages of `agy acp` (the Agent Client Protocol). A step is `{"dir": "host" | "agent", "msg": …}`. The shapes of a turn are from the documentation of the protocol and are on the list
//! `unverified` of the record of agy.

use super::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// Characters of a name.
pub const MAX_NAME: usize = 60;
const MAX_ID: usize = 128;
pub const MAX_OPTIONS: usize = 8;
/// What may wait for the person at once; one more is refused at once.
pub const MAX_PENDING: usize = 8;
/// Tool calls that are followed; one more is not.
pub const MAX_TOOLS: usize = 256;
const MAX_PATCHES: usize = 8;
/// Characters of a line that does not end; it is cut here.
pub const MAX_BEGUN: usize = 4 * MAX_RECORD;
const OPTIONS: [&str; 4] = ["allow_once", "allow_always", "reject_once", "reject_always"];
pub const AUTH_REQUIRED: i64 = -32000;
pub const SIGN_IN: &str = "[error] agy is not signed in: open a Terminal tab, run agy, sign in, then send the message again";
const SILENT: [&str; 7] = ["agent_thought_chunk", "user_message_chunk", "plan", "available_commands_update", "usage_update", "current_mode_update", "config_option_update"];

fn clip(value: &Value, most: usize) -> String {
    first_chars(&cleaned(value.as_str().unwrap_or_default()), most)
}

fn short_text(value: &Value) -> bool {
    value.as_str().is_some_and(|text| (1..=MAX_ID).contains(&text.chars().count()))
}

/// Whether an id can be given back as it came.
fn id_ok(id: &Value) -> bool {
    id.is_i64() || id.is_u64() || short_text(id)
}

/// The options that are understood, in their order.
pub fn options_of(params: &Value) -> Vec<Value> {
    let known = |option: &&Value| short_text(&option["optionId"]) && option["kind"].as_str().is_some_and(|kind| OPTIONS.contains(&kind));
    let kept = |option: &Value| json!({"optionId": option["optionId"], "kind": option["kind"], "name": clip(&option["name"], MAX_NAME)});
    params["options"].as_array().into_iter().flatten().filter(known).take(MAX_OPTIONS).map(kept).collect()
}

/// What the person is asked: a command, else the title, else the kind.
pub fn prompt(call: &Value) -> String {
    let given = &call["rawInput"];
    let command = given.get("command").or(given.get("CommandLine")).and_then(Value::as_str).filter(|_| call["kind"] == "execute");
    let title = call["title"].as_str().filter(|title| !title.trim().is_empty());
    prompt_of(&match command {
        Some(command) => format!("run: {}", cleaned(command)),
        None => cleaned(title.or(call["kind"].as_str()).unwrap_or("tool")),
    })
}

/// The answer to a permission request: the option for this one time, or `cancelled` when it was not offered. It is never made wider than what the person said.
pub fn answer(approval: &Value, allowed: bool) -> Value {
    let want = if allowed { "allow_once" } else { "reject_once" };
    let chosen = approval["options"].as_array().into_iter().flatten().find(|option| option["kind"] == want);
    let outcome = chosen.map_or(json!({"outcome": "cancelled"}), |option| json!({"outcome": "selected", "optionId": option["optionId"]}));
    json!({"jsonrpc": "2.0", "id": approval["request_id"], "result": {"outcome": outcome}})
}

/// Whether an error says that nobody is signed in.
fn wants_sign_in(error: &Value) -> bool {
    let said = clip(&error["message"], 200).to_lowercase();
    let said = said.replace("sign-in", "sign in").replace("signin", "sign in").replace("log-in", "log in").replace("login", "log in").replace("api-key", "api key").replace("apikey", "api key");
    error["code"] == AUTH_REQUIRED || ["auth", "sign in", "log in", "credential", "api key"].iter().any(|word| said.contains(word))
}

#[derive(Default)]
struct Mapper {
    out: Mapped,
    begun: String,
    /// The methods the host called and that have no answer yet, by their id.
    called: BTreeMap<String, String>,
    /// The tool calls that are followed, and whether their result was shown.
    tools: BTreeMap<String, bool>,
    /// The requests that wait for the person.
    waiting: BTreeSet<String>,
}

pub fn map(steps: &[Value]) -> Mapped {
    let mut mapper = Mapper::default();
    for step in steps {
        if step["dir"] == "host" { mapper.of_the_host(&step["msg"]) } else { mapper.of_the_agent(&step["msg"]) }
    }
    mapper.flush();
    mapper.out
}

impl Mapper {
    fn flush(&mut self) {
        let begun = std::mem::take(&mut self.begun);
        if !begun.is_empty() {
            self.out.emit_agent(&begun, MAX_SAID);
        }
    }

    fn of_the_host(&mut self, message: &Value) {
        let id = &message["id"];
        match message["method"].as_str() {
            Some(method) if id_ok(id) => drop(self.called.insert(id.to_string(), method.into())),
            None if message.get("result").is_some() => drop(self.waiting.remove(&id.to_string())),
            _ => {}
        }
    }

    fn of_the_agent(&mut self, message: &Value) {
        let (id, params) = (&message["id"], &message["params"]);
        match message["method"].as_str() {
            Some("session/update") => self.update(&params["update"]),
            Some("session/request_permission") if !id.is_null() => self.permission(id, params),
            Some(_) if id_ok(id) => {
                self.out.ignore(format!("refused:{}", clip(&message["method"], MAX_NAME))); // files and terminals: the host offered none
                self.out.responses.push(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Method not found"}}));
            }
            Some(_) => self.out.ignore(format!("notification:{}", clip(&message["method"], MAX_NAME))),
            None if id.is_null() || (message.get("result").is_none() && message.get("error").is_none()) => self.out.ignore("unknown"),
            None => self.reply(id, &message["result"], &message["error"]),
        }
    }

    fn update(&mut self, update: &Value) {
        let kind = update["sessionUpdate"].as_str().unwrap_or_default();
        if self.called.values().any(|method| method == "session/load") {
            return self.out.ignore("replayed"); // it is in the record already
        }
        match kind {
            "agent_message_chunk" => match update["content"]["text"].as_str().filter(|_| update["content"]["type"] == "text") {
                Some(text) => self.text(text),
                None => self.out.ignore("agent_message_chunk:not_text"),
            },
            "tool_call" => self.tool(update),
            "tool_call_update" => self.tool_ended(update),
            _ if SILENT.contains(&kind) => self.out.ignore(kind),
            _ => self.out.ignore(format!("update:{}", clip(&update["sessionUpdate"], MAX_NAME))),
        }
    }

    fn text(&mut self, text: &str) {
        self.begun += text;
        while let Some(end) = self.begun.find('\n') {
            let line: String = self.begun.drain(..=end).collect();
            self.out.emit_agent(line.trim_end_matches('\n').trim_end_matches('\r'), MAX_SAID);
        }
        if self.begun.chars().count() > MAX_BEGUN {
            self.flush();
        }
    }

    fn tool(&mut self, update: &Value) {
        if !short_text(&update["toolCallId"]) {
            return self.out.ignore("tool_call:bad_id");
        }
        let id = update["toolCallId"].as_str().unwrap();
        if !self.tools.contains_key(id) {
            if self.tools.len() >= MAX_TOOLS {
                return self.out.ignore("tool_call:too_many");
            }
            self.flush();
            self.tools.insert(id.into(), false);
            match update["rawInput"]["command"].as_str().filter(|_| update["kind"] == "execute") {
                Some(command) => self.out.emit(&format!("$ {command}")),
                None => {
                    let titled = update["title"].as_str().is_some_and(|title| !title.trim().is_empty());
                    self.out.emit(&format!("[tool] {}", clip(&update[if titled { "title" } else { "kind" }], MAX_NAME)));
                }
            }
        }
        self.tool_ended(update);
    }

    fn tool_ended(&mut self, update: &Value) {
        let failed = update["status"] == "failed";
        let id = update["toolCallId"].as_str().unwrap_or_default();
        if self.tools.get(id) != Some(&false) || !(failed || update["status"] == "completed") {
            return;
        }
        self.flush();
        self.tools.insert(id.into(), true);
        if failed {
            self.out.emit("[tool error]");
        }
        let (mut lines, mut patches) = (0, 0);
        for block in update["content"].as_array().into_iter().flatten() {
            let inner = &block["content"];
            if block["type"] == "content" && inner["type"] == "text" {
                for line in inner["text"].as_str().into_iter().flat_map(|text| text.split('\n')).take(MAX_RESULT_LINES - lines) {
                    self.out.emit(&format!("> {}", line.trim_end_matches('\r')));
                    lines += 1;
                }
            } else if block["type"] == "diff" && patches < MAX_PATCHES {
                self.out.emit(&format!("[patch] {}", clip(&block["path"], 120)));
                patches += 1;
            }
        }
    }

    fn permission(&mut self, id: &Value, params: &Value) {
        if !id_ok(id) || self.waiting.contains(&id.to_string()) {
            return self.out.ignore("permission:bad_or_repeated_id"); // the same id again is one question
        }
        self.flush();
        let approval = json!({"request_id": id, "prompt": prompt(&params["toolCall"]), "options": options_of(params)});
        let can_be_allowed = approval["options"].as_array().unwrap().iter().any(|option| option["kind"] == "allow_once");
        if self.waiting.len() >= MAX_PENDING || !can_be_allowed {
            self.out.ignore("permission:refused");
            self.out.emit("[tool error]");
            return self.out.responses.push(answer(&approval, false));
        }
        self.waiting.insert(id.to_string());
        self.out.approvals.push(approval);
    }

    fn reply(&mut self, id: &Value, result: &Value, error: &Value) {
        let Some(method) = self.called.remove(&id.to_string()) else { return self.out.ignore("response:unknown_request") };
        if error.is_object() {
            self.flush();
            if method == "session/prompt" {
                self.out.emit("[turn failed]");
            }
            let said = clip(&error["message"], 200);
            self.out.emit(&format!("[error] {}", if said.is_empty() { "no message" } else { &said }));
            if wants_sign_in(error) {
                self.out.emit(SIGN_IN);
            }
            return;
        }
        match method.as_str() {
            "session/prompt" => {
                self.flush();
                let reason = clip(&result["stopReason"], MAX_NAME);
                self.out.emit(&match reason.as_str() {
                    "end_turn" => "[turn completed]".into(),
                    "cancelled" => "[turn stopped]".into(),
                    "" => "[turn failed] no stop reason".into(),
                    _ => format!("[turn failed] {reason}"),
                });
            }
            "session/new" if result["sessionId"].is_string() => {
                let model = clip(&result["models"]["currentModelId"], MAX_NAME);
                self.out.emit(&if model.is_empty() { "[session started]".into() } else { format!("[session started] model={model}") });
            }
            "session/load" | "session/resume" => self.out.emit("[provider reconnected]"),
            "initialize" => {}
            _ => self.out.ignore(format!("response:{method}")),
        }
    }
}
