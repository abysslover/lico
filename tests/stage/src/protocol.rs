//! Protocol v1 as `spec/protocol/*.json` says it, and whether a message keeps to it. Each of the functions returns what is wrong, a line for each fault, and nothing when the message is right.

use serde_json::{Map, Value};
use std::sync::OnceLock;

/// Bytes of the text of one `input`.
pub const MAX_INPUT_TEXT: usize = 64 * 1024;
/// Bytes of one request.
pub const MAX_REQUEST: usize = 4 * MAX_INPUT_TEXT;

struct Protocol {
    general: Value,
    replies: Value,
    requests: Value,
}

fn protocol() -> &'static Protocol {
    static ONCE: OnceLock<Protocol> = OnceLock::new();
    ONCE.get_or_init(|| {
        let read = |text: &str| -> Value { serde_json::from_str(text).expect("the protocol is JSON") };
        let all = Protocol {
            general: read(include_str!("../../../spec/protocol/protocol.json")),
            replies: read(include_str!("../../../spec/protocol/replies.json")),
            requests: read(include_str!("../../../spec/protocol/requests.json")),
        };
        assert!(all.general["limits"]["input_text"] == MAX_INPUT_TEXT && all.general["limits"]["request"] == MAX_REQUEST);
        all
    })
}

/// The refusals of the protocol.
pub fn errors() -> Vec<&'static str> {
    protocol().general["errors"].as_array().unwrap().iter().map(|e| e.as_str().unwrap()).collect()
}

/// Every operation; with `oracle` only the ones every conformance candidate has.
pub fn operations(oracle: bool) -> Vec<&'static str> {
    protocol().general["operations"].as_object().unwrap().iter().filter(|(name, what)| *name != "//" && (!oracle || what["in"] == "oracle")).map(|(name, _)| name.as_str()).collect()
}

/// Whether an operation changes something.
pub fn changes(op: &str) -> bool {
    protocol().general["operations"][op]["changes"].as_bool().expect("an operation of the protocol")
}

/// The fields a request of `op` may carry besides `op`, `v` and `id`.
pub fn request_fields(op: &str) -> Vec<&'static str> {
    protocol().requests[op].as_object().expect("an operation of the protocol").keys().filter(|k| *k != "//").map(|k| k.trim_end_matches('?')).collect()
}

pub fn reply(op: &str, message: &Value) -> Vec<String> {
    let mut faults = Vec::new();
    head(message, 1, &mut faults);
    fields(message, table(&protocol().replies, op), &["v", "ok", "id"], "$", &mut faults);
    faults
}

pub fn refusal(message: &Value) -> Vec<String> {
    let mut faults = Vec::new();
    head(message, 0, &mut faults);
    let known = message["error"].as_str().is_some_and(|e| errors().contains(&e));
    if !known {
        faults.push(format!("$.error: {}", message["error"]));
    }
    fields(message, &Map::new(), &["v", "ok", "id", "error"], "$", &mut faults);
    faults
}

pub fn event(message: &Value) -> Vec<String> {
    let mut faults = Vec::new();
    let Some(shape) = message["ev"].as_str().and_then(|kind| protocol().general["events"].get(kind)) else {
        return vec![format!("$.ev: unknown event {}", message["ev"])];
    };
    version(message, &mut faults);
    fields(message, shape.as_object().unwrap(), &["v", "ev"], "$", &mut faults);
    faults
}

pub fn request(message: &Value) -> Vec<String> {
    let mut faults = Vec::new();
    let op = message["op"].as_str().expect("a request names its operation");
    if message.get("v").is_some() {
        version(message, &mut faults);
    }
    own_name(message, &mut faults);
    fields(message, table(&protocol().requests, op), &["op", "v", "id"], "$", &mut faults);
    faults.extend(of_several_fields(op, message).into_iter().map(str::to_string));
    faults
}

/// The rules that hold between the fields of a request.
fn of_several_fields(op: &str, message: &Value) -> Vec<&'static str> {
    let has = |name: &str| message.get(name).is_some();
    let mut faults = Vec::new();
    let mut fault = |wrong: bool, text: &'static str| wrong.then(|| faults.push(text));
    match op {
        // a conversation is the whole conversation of the session `from`: no text; text and lines are text
        "transfer.send" if message["kind"] == "conversation" => {
            fault(!has("from"), "$.from: missing");
            fault(has("text"), "$.text: not allowed for a conversation");
        }
        "transfer.send" => {
            fault(!has("text"), "$.text: missing");
        }
        // a pin is of a new session (`dir` and `kind`, perhaps an `account`) or of one that is there (`session`, perhaps a `generation` and a `dir`): never a mix
        "bot.pin" if has("session") => {
            fault(has("kind"), "$.kind: not allowed with a session");
            fault(has("account"), "$.account: not allowed with a session");
        }
        "bot.pin" => {
            fault(!has("dir"), "$.dir: missing");
            fault(!has("kind"), "$.kind: missing");
            fault(has("generation"), "$.generation: only with a session");
        }
        "settings.set" => {
            fault(!request_fields(op).iter().any(|name| has(name)), "$.settings.set: at least one setting field required");
        }
        "session.chats" => {
            fault(has("cwd") && message["global"] == true, "$.session.chats: cwd and global=true are mutually exclusive");
        }
        "project.migrate" => {
            fault(!has("from") && !has("project"), "$.project.migrate: from or project required");
        }
        _ => {}
    }
    faults
}

#[track_caller]
fn table<'a>(all: &'a Value, op: &str) -> &'a Map<String, Value> {
    all[op].as_object().unwrap_or_else(|| panic!("the protocol has no operation {op:?}"))
}

fn version(message: &Value, faults: &mut Vec<String>) {
    if message["v"] != 1 {
        faults.push(format!("$.v: {}", message["v"]));
    }
}

fn own_name(message: &Value, faults: &mut Vec<String>) {
    if message.get("id").is_some_and(|id| id.as_str().is_none_or(|id| id.chars().count() > 64)) {
        faults.push("$.id: no text of at most 64 characters".into());
    }
}

fn head(message: &Value, ok: i64, faults: &mut Vec<String>) {
    version(message, faults);
    own_name(message, faults);
    if message["ok"] != ok {
        faults.push(format!("$.ok: {}", message["ok"]));
    }
}

/// `known` are the names already looked at.
fn fields(value: &Value, shape: &Map<String, Value>, known: &[&str], path: &str, faults: &mut Vec<String>) {
    let Some(value) = value.as_object() else { return faults.push(format!("{path}: no object")) };
    for (name, spec) in shape.iter().filter(|(name, _)| *name != "//") {
        match (value.get(name.trim_end_matches('?')), name.strip_suffix('?')) {
            (Some(inner), _) => check(inner, spec, &format!("{path}.{}", name.trim_end_matches('?')), faults),
            (None, Some(_)) => {}
            (None, None) => faults.push(format!("{path}.{name}: missing")),
        }
    }
    for name in value.keys().filter(|name| !known.contains(&name.as_str()) && !shape.contains_key(*name) && !shape.contains_key(&format!("{name}?"))) {
        faults.push(format!("{path}.{name}: unknown field"));
    }
}

fn is(value: &Value, kind: &str) -> bool {
    match kind {
        "null" => value.is_null(),
        "integer" => value.is_i64() || value.is_u64(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => panic!("the protocol knows no type {kind:?}"),
    }
}

/// A character that draws nothing or reorders the text. U+200C and U+200D are none (Persian and Indic scripts, emoji sequences).
fn hidden(c: char) -> bool {
    matches!(c, '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

fn check(value: &Value, spec: &Value, path: &str, faults: &mut Vec<String>) {
    if let Some(name) = spec["is"].as_str() {
        let shape = protocol().general["shapes"].get(name).unwrap_or_else(|| panic!("the protocol has no shape {name:?}"));
        return check(value, shape, path, faults);
    }
    let kinds: Vec<&str> = match &spec["type"] {
        Value::Null => vec!["object"],
        Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
        one => one.as_str().into_iter().collect(),
    };
    if !kinds.iter().any(|kind| is(value, kind)) {
        return faults.push(format!("{path}: expected {kinds:?}, not {value}"));
    }
    let mut fault = |wrong: bool, text: String| wrong.then(|| faults.push(format!("{path}: {text}")));
    let limit = |name: &str| spec[name].as_i64();
    if let Some(one_of) = spec["enum"].as_array() {
        fault(!one_of.contains(value), format!("{value} is none of {}", spec["enum"]));
    }
    if let Some(n) = value.as_i64() {
        fault(limit("minimum").is_some_and(|least| n < least), format!("{n} is below {}", spec["minimum"]));
        fault(limit("maximum").is_some_and(|most| n > most), format!("{n} is above {}", spec["maximum"]));
    }
    if let Some(text) = value.as_str() {
        text_faults(text, spec).into_iter().for_each(|what| {
            fault(true, what);
        });
    }
    if let Some(all) = value.as_array() {
        let count = all.len() as i64;
        fault(limit("length").is_some_and(|n| n != count), format!("{count} items"));
        fault(limit("min_items").is_some_and(|n| count < n), format!("fewer than {} items", spec["min_items"]));
        fault(limit("max_items").is_some_and(|n| count > n), format!("more than {} items", spec["max_items"]));
        if let Some(each) = spec.get("items") {
            all.iter().enumerate().for_each(|(at, item)| check(item, each, &format!("{path}[{at}]"), faults));
        }
    }
    if let (true, Some(shape)) = (value.is_object(), spec["fields"].as_object()) {
        fields(value, shape, &[], path, faults);
    }
}

fn text_faults(text: &str, spec: &Value) -> Vec<String> {
    let limit = |name: &str| spec[name].as_u64().map(|n| n as usize);
    let (length, allowed) = (text.chars().count(), spec["allow"].as_str().unwrap_or_default());
    let mut faults = Vec::new();
    let mut fault = |wrong: bool, what: String| wrong.then(|| faults.push(what));
    fault(limit("max_length").is_some_and(|n| length > n), format!("longer than {}", spec["max_length"]));
    fault(limit("min_length").is_some_and(|n| length < n), format!("shorter than {}", spec["min_length"]));
    fault(limit("max_bytes").is_some_and(|n| text.len() > n), format!("longer than {} bytes", spec["max_bytes"]));
    let of = |more: &str| text.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c));
    match spec["charset"].as_str() {
        Some("id") => fault(!of("-_"), "only letters, digits, dash and underscore".into()),
        Some("model") => fault(!of("._-") || !text.starts_with(|c: char| c.is_ascii_alphanumeric()), "only letters, digits, dot, dash and underscore, a letter or digit first".into()),
        Some("lower") => fault(!text.chars().all(|c| c.is_ascii_lowercase()), "only small letters".into()),
        Some(other) => panic!("the protocol knows no charset {other:?}"),
        None => None,
    };
    fault(spec["no_control"] == true && text.chars().any(|c| c.is_control() && !allowed.contains(c)), "control characters".into());
    fault(spec["no_hidden"] == true && text.chars().any(hidden), "characters that are not seen".into());
    let judged = if spec["no_blank"] == "trimmed" { text.trim() } else { text };
    let blank = spec.get("no_blank").is_some_and(|rule| *rule != false) && !judged.is_empty();
    fault(blank && judged.chars().filter(|c| !lico_text::leads::ignorable(*c)).all(char::is_whitespace), "shows nothing".into());
    faults
}
