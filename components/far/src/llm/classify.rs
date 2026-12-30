//! What an HTTP answer says about the server behind it: an OpenAI-compatible one (`GET /v1/models`, a JSON list under `data`), an Ollama one (`GET /api/tags`, a list under
//! `models`), a server that wants a key (a 401 or 403 with an OpenAI-style error body: it is reported, no key is ever tried), or some other HTTP server. Pure functions of the
//! answer; a list that was cut at the read bound is read by a tolerant scan for its ids.

use serde_json::Value;

/// At most this many model ids are given; `total` counts the ones seen.
pub const MAX_MODELS: usize = 50;
const MAX_ID_CHARS: usize = 120;

/// An answer as the probe read it: the status, and the body up to the read bound (`truncated` when the bound ended the read).
#[derive(Clone, Debug, Default)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Models {
    pub ids: Vec<String>,
    pub total: usize,
    pub truncated: bool,
}

fn clean_id(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).take(MAX_ID_CHARS).collect()
}

fn models_of(ids: Vec<String>, truncated: bool) -> Models {
    let total = ids.len();
    Models { ids: ids.into_iter().take(MAX_MODELS).map(|i| clean_id(&i)).collect(), total, truncated: truncated || total > MAX_MODELS }
}

/// The values of the string field `key` in `body`, found by scanning for `"key": "value"` (for a list that the read bound cut off, which no JSON parser takes).
pub fn scan_strings(body: &[u8], key: &str) -> Vec<String> {
    let text = String::from_utf8_lossy(body);
    let needle = format!("\"{key}\"");
    let mut found = Vec::new();
    let mut rest: &str = &text;
    while let Some(at) = rest.find(&needle) {
        rest = &rest[at + needle.len()..];
        let after = rest.trim_start();
        let Some(after) = after.strip_prefix(':') else { continue };
        let Some(value) = after.trim_start().strip_prefix('"') else { continue };
        let mut out = String::new();
        let mut chars = value.chars();
        let mut closed = false;
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        out.push(n);
                    }
                }
                '"' => {
                    closed = true;
                    break;
                }
                c => out.push(c),
            }
        }
        if closed {
            found.push(out);
        }
    }
    found
}

fn json(response: &Response) -> Option<Value> {
    if response.truncated {
        return None;
    }
    serde_json::from_slice(&response.body).ok()
}

/// `GET /v1/models` answered like OpenAI: a 200 with a `data` list (ids of its entries).
pub fn openai_models(response: &Response) -> Option<Models> {
    if response.status != 200 {
        return None;
    }
    match json(response) {
        Some(v) => {
            let list = v.get("data")?.as_array()?;
            let ids = list.iter().filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_string)).collect();
            Some(models_of(ids, false))
        }
        None if response.truncated => {
            let text = String::from_utf8_lossy(&response.body);
            let at = text.find("\"data\"")?;
            text[at + 6..].trim_start().strip_prefix(':')?.trim_start().starts_with('[').then(|| models_of(scan_strings(&response.body, "id"), true))
        }
        None => None,
    }
}

/// `GET /api/tags` answered like Ollama: a 200 with a `models` list (the `name` of its entries).
pub fn ollama_tags(response: &Response) -> Option<Models> {
    if response.status != 200 {
        return None;
    }
    match json(response) {
        Some(v) => {
            let list = v.get("models")?.as_array()?;
            let ids = list.iter().filter_map(|m| m.get("name").or_else(|| m.get("model")).and_then(Value::as_str).map(str::to_string)).collect();
            Some(models_of(ids, false))
        }
        None if response.truncated => {
            let text = String::from_utf8_lossy(&response.body);
            let at = text.find("\"models\"")?;
            text[at + 8..].trim_start().strip_prefix(':')?.trim_start().starts_with('[').then(|| models_of(scan_strings(&response.body, "name"), true))
        }
        None => None,
    }
}

/// A 401 or 403 with an error body in the OpenAI style (an `error` object or text): the server is OpenAI-style and wants a key.
pub fn key_needed(response: &Response) -> bool {
    matches!(response.status, 401 | 403) && json(response).is_some_and(|v| v.get("error").is_some_and(|e| e.is_object() || e.is_string()))
}

#[cfg(test)]
#[path = "../../../../tests/components/far/unit/llm/classify__tests.rs"]
mod tests;
