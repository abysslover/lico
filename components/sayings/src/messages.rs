//! What one parsed line of a record says, if it says anything of the person's or the agent's: the one rule of what a message is, for the Chats list, the opening of a tab, the follower and the
//! adapters of `records`. Claude Code keeps more than words in its record (a slash command as markup, its output, a background task's notice, a teammate's relay, Orca's wake-up sentence typed into
//! the terminal) and Codex keeps the prompts it wrote for itself; none of that is a message of the conversation. It reads no file: the line is parsed by the caller.

use serde_json::Value;

/// Text that Codex put in a `user` message for itself (its environment, its permission and user instructions, the `AGENTS.md` text) and Orca's wake-up sentence: not said by the person.
pub fn is_codex_system_text(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("<environment_context>")
        || t.starts_with("<permissions instructions>")
        || t.starts_with("<user_instructions>")
        || t.starts_with("<INSTRUCTIONS>")
        || t.starts_with("# AGENTS.md instructions")
        || crate::injected::orchestration_wakeup(t)
}

/// What the program says to the person before it goes on with its tools, in a block of the kind `thinking` (`M31-P07w`). Claude Code 2.1.358 asks the model for `updates` of its thinking: the
/// thinking itself then has no text, and what has one is a word to the person, which its own window shows like any other. The message says so (`thinking_display` on the pipe, `thinkingDisplay` in
/// the record); the text of a thinking block of any other message is the program's own and is never shown.
pub fn claude_update<'a>(message: &Value, block: &'a Value) -> Option<&'a str> {
    let updates = ["thinking_display", "thinkingDisplay"].iter().any(|key| message.get(key).and_then(Value::as_str) == Some("updates"));
    let text = block.get("thinking").and_then(Value::as_str).filter(|_| updates && block.get("type").and_then(Value::as_str) == Some("thinking"))?.trim();
    (!text.is_empty()).then_some(text)
}

/// The words of a Claude Code `user` or `assistant` line, `None` when it says none: a sidechain or meta line, markup of a program, a block that is only a tool result. Only what stands for the
/// person (`is_user`) is judged by `injected::person_text`; an agent's answer is kept as it is.
pub fn claude_msg_text(v: &Value, is_user: bool) -> Option<String> {
    if v.get("isSidechain") == Some(&Value::Bool(true)) || v.get("isMeta") == Some(&Value::Bool(true)) {
        return None;
    }
    match v.pointer("/message/content") {
        Some(Value::String(s)) if !s.trim().is_empty() => {
            if is_user {
                crate::injected::person_text(s)
            } else {
                Some(s.clone())
            }
        }
        Some(Value::Array(blocks)) => {
            let mut parts = Vec::new();
            let mut has_non_tool = false;
            for b in blocks {
                let kind = b.get("type").and_then(Value::as_str).unwrap_or("");
                if kind == "text" {
                    has_non_tool = true;
                    if let Some(t) = b.get("text").and_then(Value::as_str).filter(|t| !t.trim().is_empty()) {
                        parts.extend(if is_user { crate::injected::person_text(t) } else { Some(t.to_string()) });
                    }
                } else if kind != "tool_result" {
                    has_non_tool = true;
                    parts.extend(claude_update(v, b).filter(|_| !is_user).map(str::to_string));
                }
            }
            if is_user && !has_non_tool {
                return None;
            }
            (!parts.is_empty()).then(|| parts.join("\n"))
        }
        _ => None,
    }
}

pub fn codex_msg_text(v: &Value) -> Option<(bool, String)> {
    match v.get("type").and_then(Value::as_str)? {
        "response_item" => {
            let p = v.get("payload")?;
            if p.get("type").and_then(Value::as_str) != Some("message") {
                return None;
            }
            let role = p.get("role").and_then(Value::as_str)?;
            let is_user = match role {
                "user" => true,
                "assistant" => false,
                _ => return None,
            };
            let mut parts = Vec::new();
            if let Some(blocks) = p.get("content").and_then(Value::as_array) {
                for b in blocks {
                    let btype = b.get("type").and_then(Value::as_str).unwrap_or("");
                    if matches!(btype, "input_text" | "output_text" | "text") {
                        if let Some(t) = b.get("text").and_then(Value::as_str) {
                            if !(is_user && is_codex_system_text(t)) && !t.trim().is_empty() {
                                parts.push(t);
                            }
                        }
                    }
                }
            } else if let Some(s) = p.get("content").and_then(Value::as_str) {
                if !(is_user && is_codex_system_text(s)) && !s.trim().is_empty() {
                    parts.push(s);
                }
            }
            (!parts.is_empty()).then(|| (is_user, parts.join("\n")))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../../tests/components/sayings/unit/messages__tests.rs"]
mod tests;
