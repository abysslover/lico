//! The lines of `claude -p --output-format stream-json`. Their shapes are from the documentation, not from a recording; what is assumed is on the list `unverified` of the record of Claude.

use super::*;
use serde_json::json;

/// What concerns the account, as the documentation names it.
const ACCOUNT_ISSUES: [&str; 5] = ["authentication_failed", "oauth_org_not_allowed", "account_on_hold", "billing_error", "rate_limit"];

fn issue_of(message: &Value) -> Option<&str> {
    message["error"].as_str().filter(|error| ACCOUNT_ISSUES.contains(error))
}

/// What the status of a result says of the account (assumed).
fn issue_of_status(message: &Value) -> Option<&'static str> {
    match message["api_error_status"].as_i64()? {
        401 | 403 => Some("authentication_failed"),
        402 => Some("billing_error"),
        429 => Some("rate_limit"),
        _ => None,
    }
}

fn prompt(tool: &str, input: &Value) -> String {
    let text = match input["command"].as_str().filter(|_| tool == "Bash") {
        Some(command) => format!("run: {command}"),
        None => format!("{tool}: {input}"),
    };
    prompt_of(&cleaned(&text))
}

pub fn map(messages: &[Value]) -> Mapped {
    let mut out = Mapped::default();
    let mut named: Option<String> = None; // what the agent's message of this turn said of the account
    for message in messages {
        let blocks = message["message"]["content"].as_array().map(Vec::as_slice).unwrap_or_default();
        match (message["type"].as_str(), message["subtype"].as_str()) {
            (Some("system"), Some("init")) => out.emit(&format!("[session started] model={}", first_chars(&plain(&message["model"]), 60))),
            (Some("system"), Some("api_retry")) => {
                if let Some(issue) = issue_of(message) {
                    out.emit(&format!("[account issue] {issue}"));
                }
            }
            (Some("assistant"), _) => {
                blocks.iter().for_each(|block| said(&mut out, block, message["thinking_display"] == "updates"));
                if let Some(issue) = issue_of(message) {
                    out.emit(&format!("[account issue] {issue}"));
                    named = Some(issue.into());
                }
            }
            (Some("user"), _) => blocks.iter().filter(|block| block["type"] == "tool_result").for_each(|block| result_of_a_tool(&mut out, block)),
            (Some("result"), _) => ended(&mut out, message, named.take()),
            (Some("control_request"), _) => {
                let request = &message["request"];
                if request["subtype"] == "can_use_tool" {
                    let input = if request["input"].is_null() { json!({}) } else { request["input"].clone() };
                    out.approvals.push(json!({"request_id": message["request_id"], "prompt": prompt(&plain(&request["tool_name"]), &input)}));
                } else {
                    out.ignore(format!("control_request:{}", plain(&request["subtype"])));
                }
            }
            (kind, _) => out.ignore(kind.unwrap_or_default()),
        }
    }
    out
}

fn said(out: &mut Mapped, block: &Value, updates: bool) {
    let word = block["thinking"].as_str().map(str::trim).filter(|word| updates && block["type"] == "thinking" && !word.is_empty()); // a word to the person before a tool
    if let Some(text) = word.or(block["text"].as_str().filter(|_| block["type"] == "text")) {
        text.split('\n').for_each(|line| out.emit_agent(line.trim_end_matches('\r'), MAX_SAID));
    } else if block["type"] == "tool_use" {
        let (name, input) = (plain(&block["name"]), &block["input"]);
        if let Some(command) = input["command"].as_str().filter(|_| name == "Bash") {
            return out.emit(&format!("$ {command}"));
        }
        out.emit(&format!("[tool] {}", first_chars(&name, 60)));
        if name == "mcp__lico__send" {
            out.emit_sent(input);
        }
    }
}

fn result_of_a_tool(out: &mut Mapped, block: &Value) {
    if block["is_error"] == true {
        out.emit("[tool error]");
    }
    let texts = |all: &Vec<Value>| all.iter().filter(|part| part["type"] == "text").map(|part| plain(&part["text"])).collect::<Vec<_>>().join("\n");
    let text = block["content"].as_array().map_or_else(|| block["content"].as_str().unwrap_or_default().to_string(), texts);
    text.split('\n').take(MAX_RESULT_LINES).for_each(|line| out.emit(&format!("> {}", line.trim_end_matches('\r'))));
}

fn ended(out: &mut Mapped, message: &Value, named: Option<String>) {
    let failed = message["is_error"] == true;
    let issue = failed.then(|| issue_of_status(message).map(str::to_string).or(named.clone())).flatten();
    if let Some(issue) = issue.as_ref().filter(|_| issue != named) {
        out.emit(&format!("[account issue] {issue}"));
    }
    if !failed && message["subtype"] == "success" {
        return out.emit("[turn completed]");
    }
    // a program that is signed out ends its failed turn with `success`: that is no word for a failure
    let word = message["subtype"].as_str().filter(|word| !matches!(*word, "" | "success")).or(issue.as_deref()).unwrap_or("error");
    out.emit(&format!("[turn failed] {word}"));
    message["errors"].as_array().into_iter().flatten().for_each(|error| out.emit(&format!("[error] {}", plain(error))));
}
