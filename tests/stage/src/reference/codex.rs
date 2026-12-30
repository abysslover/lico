//! The messages of `codex app-server`.

use super::*;
use serde_json::json;

const COMMAND: &str = "item/commandExecution/requestApproval";
const CHANGE: &str = "item/fileChange/requestApproval";

#[derive(Default)]
pub struct Mapper {
    pub out: Mapped,
    /// The begun line of each item, with the bytes a line of it may have.
    begun: Vec<(String, String, usize)>,
    /// Command item ids that already received a non-empty `outputDelta`.
    streamed: std::collections::HashSet<String>,
}

/// A recorded sequence: the messages of the server, and the answers of the person (`"dir": "user"`).
pub fn map(steps: &[Value]) -> Mapped {
    let mut mapper = Mapper::default();
    mapper.feed(steps);
    mapper.finish()
}

impl Mapper {
    #[track_caller]
    pub fn feed(&mut self, steps: &[Value]) {
        for step in steps {
            let message = &step["msg"];
            match (step["dir"].as_str(), message["method"].as_str(), message.get("id")) {
                (Some("server"), Some(method), Some(id)) => self.request(id, method, &message["params"]),
                (Some("server"), Some(method), None) => self.notification(method, &message["params"]),
                (Some("user"), ..) => self.answer(&step["request_id"], step["answer"] == "allow").expect("an answer to what is asked"),
                _ => {}
            }
        }
    }

    pub fn finish(mut self) -> Mapped {
        for (_, rest, most) in std::mem::take(&mut self.begun) {
            self.out.emit_agent(rest.trim_end_matches('\r'), most);
        }
        self.out
    }

    /// The answer of the person to exactly that request. One that is not asked, or no more, sends nothing.
    pub fn answer(&mut self, request: &Value, allowed: bool) -> Result<(), String> {
        let at = self.out.approvals.iter().position(|asked| asked["request_id"] == *request).ok_or_else(|| format!("{request} is not asked"))?;
        self.out.approvals.remove(at);
        self.out.responses.push(json!({"id": request, "result": {"decision": if allowed { "accept" } else { "decline" }}}));
        Ok(())
    }

    fn request(&mut self, id: &Value, method: &str, params: &Value) {
        let asked = match method {
            COMMAND => format!("run: {}", params["command"].as_str().unwrap_or("a command")),
            CHANGE => format!("change files{}", params["reason"].as_str().filter(|why| !why.is_empty()).map(|why| format!(": {why}")).unwrap_or_default()),
            _ => {
                self.out.responses.push(json!({"id": id, "error": {"code": -32601, "message": "unsupported by this client"}}));
                return self.out.ignore(format!("refused:{method}"));
            }
        };
        self.out.approvals.push(json!({"request_id": id, "method": method, "prompt": first_chars(&cleaned(&asked), MAX_PROMPT)}));
    }

    fn notification(&mut self, method: &str, params: &Value) {
        let item = &params["item"];
        match method {
            "item/agentMessage/delta" => self.piece(params, MAX_SAID),
            "item/commandExecution/outputDelta" => {
                if let (Some(id), Some(d)) = (params["itemId"].as_str(), params["delta"].as_str()) {
                    if !d.is_empty() {
                        self.streamed.insert(id.chars().take(128).collect());
                    }
                }
                self.piece(params, MAX_RECORD);
            }
            "item/started" => self.started(item),
            "item/completed" => {
                if let Some(at) = self.begun.iter().position(|(id, ..)| item["id"] == **id) {
                    let (_, rest, most) = self.begun.remove(at);
                    self.out.emit_agent(rest.trim_end_matches('\r'), most);
                }
                self.completed(item);
            }
            "turn/started" => self.out.emit("[turn started]"),
            "turn/completed" => self.out.emit(&format!("[turn {}]", plain(&params["turn"]["status"]))),
            "error" => self.out.emit(&format!("[error] {}", plain(&params["error"]["message"]))),
            "serverRequest/resolved" => self.out.approvals.retain(|asked| asked["request_id"] != params["requestId"]),
            _ => self.out.ignore(method),
        }
    }

    fn piece(&mut self, params: &Value, most: usize) {
        let id = params["itemId"].as_str().expect("a piece names its item");
        let at = self.begun.iter().position(|(known, ..)| known == id);
        let mut text = at.map(|at| self.begun.remove(at).1).unwrap_or_default() + params["delta"].as_str().expect("a piece has a text");
        while let Some(end) = text.find('\n') {
            self.out.emit_agent(text[..end].trim_end_matches('\r'), most);
            text.drain(..=end);
        }
        if !text.is_empty() {
            self.begun.push((id.into(), text, most));
        }
    }

    fn started(&mut self, item: &Value) {
        match item["type"].as_str() {
            Some("commandExecution") => self.out.emit(&format!("$ {}", plain(&item["command"]))),
            Some("fileChange") => self.out.emit(&format!("[patch] {} change(s)", item["changes"].as_array().map_or(0, Vec::len))),
            Some("mcpToolCall") => {
                let (server, tool) = (cleaned(&plain(&item["server"])), cleaned(&plain(&item["tool"])));
                let (server, tool) = (cut(&server, 24), cut(&tool, 40));
                self.out.emit(&format!("[tool] mcp__{server}__{tool}"));
                if (server, tool) == ("lico", "send") {
                    self.out.emit_sent(&item["arguments"]);
                }
            }
            _ => {}
        }
    }

    fn completed(&mut self, item: &Value) {
        match item["type"].as_str() {
            Some("commandExecution") => {
                let id_key: String = item["id"].as_str().unwrap_or("").chars().take(128).collect();
                let was_streamed = self.streamed.remove(&id_key);
                if !was_streamed {
                    if let Some(agg) = item["aggregatedOutput"].as_str().filter(|agg| !agg.is_empty()) {
                        let mut parts = agg.split('\n').peekable();
                        while let Some(part) = parts.next() {
                            if parts.peek().is_none() && part.is_empty() {
                                break;
                            }
                            self.out.emit_agent(part.trim_end_matches('\r'), MAX_RECORD);
                        }
                    }
                }
                if item["exitCode"].is_null() {
                    self.out.emit("[exit unknown]");
                } else {
                    self.out.emit(&format!("[exit {}]", item["exitCode"]));
                }
            }
            Some("mcpToolCall") => {
                let (error, result) = (&item["error"], &item["result"]);
                if !error.is_null() || result["isError"] == true {
                    self.out.emit("[tool error]");
                }
                if let Some(said) = error["message"].as_str().or(result["content"][0]["text"].as_str()).filter(|said| !said.is_empty()) {
                    self.out.emit(&format!("> {said}"));
                }
            }
            _ => {}
        }
    }
}
