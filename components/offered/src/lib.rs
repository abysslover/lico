//! What a live session offers for its model and its effort, and the check of a choice (`M25-P14`; the component `lico-offered`, M28-P06f).
//!
//! The component is a leaf: no process, no session, nothing of the host. The three programs say what they offer in three shapes (Claude's help names aliases and levels,
//! Codex's `model/list` lists models with the efforts each takes, agy's `session/new` lists families of models and the levels of `thought_level`); each is cleaned and capped
//! here into one shape, so the host call (`choices`) and the window see no difference between them. A text that comes from a program is never trusted: an id keeps the rule
//! of a model name of `session.create` (letters, digits, dot, underscore and dash), a name keeps letters, digits and a few marks, and the lists have caps.
//!
//! The waiters are the other half: a host call sends a request to a program and waits for its answer on one thread, and the reader thread of the program delivers the answer
//! with the token of the request (`lico-opt-N`), so neither needs the other's module.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;

mod goal;
pub mod roles;
mod said;
mod waits;
pub use goal::*;
pub use said::*;
pub use waits::*;

pub const MAX_MODELS: usize = 64;
const MAX_EFFORTS: usize = 8;
const MAX_TEXT: usize = 60;
/// How long a host call waits for the answer of a program to a switch.
const WAIT: Duration = Duration::from_secs(10);

/// The words of effort in their order, weakest first; a word a program names that is not here comes after these, in the order given.
const LEVELS: [&str; 8] = ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"];
/// The levels that Claude takes while a session runs (`max` measured with 2.1.358).
const CLAUDE_LIVE: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// The id of a request of a switch: the programs answer with it.
pub const TOKEN: &str = "lico-opt-";
/// The model of Claude that takes the choice away: the program's own.
pub const DEFAULT: &str = "default";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub efforts: Vec<String>, // the levels this model takes, weakest first; empty: it has none to choose
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offered {
    pub ready: bool,           // the program has said what it offers
    pub models: Vec<Model>,
    pub model: Option<String>, // what the program says it runs on now (agy); the others keep the choice in the session's settings
    pub effort: Option<String>,
    pub said: Said,            // its commands, its switch and its own efforts
}

/// An id of a model: the rule of a model name of `session.create` (the host's `valid_model` says the same; a test of the host keeps the two together).
pub fn id_ok(text: &str) -> bool {
    text.len() <= MAX_TEXT && text.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
}

/// A word of effort: lower-case letters only, as the host's `valid_effort` says.
fn level_ok(text: &str) -> bool {
    !text.is_empty() && text.len() <= 16 && text.bytes().all(|b| b.is_ascii_lowercase())
}

/// A name to show: letters, digits, spaces and a few marks, at most `MAX_TEXT` characters; what a program puts in it beyond that is dropped, not shown.
fn clean(text: &str) -> String {
    clean_to(text, MAX_TEXT)
}

fn clean_to(text: &str, most: usize) -> String {
    let kept: String = text.chars().filter(|c| c.is_alphanumeric() || " .,:;-_()+/'".contains(*c)).take(most).collect();
    kept.trim().to_string()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The levels in the order of `LEVELS`, then the others as given, without a repeat, at most `MAX_EFFORTS`.
fn sorted(words: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for word in words.into_iter().filter(|w| level_ok(w)) {
        if !seen.contains(&word) {
            seen.push(word);
        }
    }
    let rank = |w: &String| LEVELS.iter().position(|l| l == w).unwrap_or(LEVELS.len());
    seen.sort_by_key(rank); // a stable sort: the unknown words keep the order they came in
    seen.truncate(MAX_EFFORTS);
    seen
}

/// The levels any of the models takes, in order.
pub fn union(models: &[Model]) -> Vec<String> {
    sorted(models.iter().flat_map(|m| m.efforts.iter().cloned()))
}

/// Claude: `default` (the program's own choice: setting it takes the choice away) and the aliases of its help, each with the levels it takes while a session runs
/// (those of the help that the live setting carries).
pub fn from_claude(aliases: &[String], levels: &[String]) -> Vec<Model> {
    let live = sorted(levels.iter().filter(|l| CLAUDE_LIVE.contains(&l.as_str())).cloned());
    let mut out: Vec<Model> = vec![Model { id: DEFAULT.to_string(), name: DEFAULT.to_string(), efforts: live.clone() }];
    for alias in aliases.iter().filter(|a| id_ok(a)) {
        if out.len() < MAX_MODELS && !out.iter().any(|m| &m.id == alias) {
            out.push(Model { id: alias.clone(), name: clean(alias), efforts: live.clone() });
        }
    }
    out
}

/// Claude, from the program itself: the `models` of the answer to its `initialize` (`value` is the id that `set_model` takes, `supportedEffortLevels` the levels the model takes; the ones the
/// live setting carries are kept). The program's own choice is in the list even when the program does not name it (then first). An empty list says the program did not name any model.
pub fn from_claude_init(result: &Value) -> Vec<Model> {
    let mut out: Vec<Model> = Vec::new();
    for item in result.get("models").and_then(Value::as_array).into_iter().flatten() {
        let id = text(item, "value");
        if out.len() >= MAX_MODELS || !id_ok(id) || out.iter().any(|m| m.id == id) {
            continue;
        }
        let takes = item.get("supportsEffort").and_then(Value::as_bool) != Some(false);
        let levels = item.get("supportedEffortLevels").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(|l| CLAUDE_LIVE.contains(l)).map(str::to_string);
        let name = if id == DEFAULT { DEFAULT.to_string() } else { clean(text(item, "displayName")) };
        out.push(Model { id: id.to_string(), name: if name.is_empty() { id.to_string() } else { name }, efforts: if takes { sorted(levels) } else { Vec::new() } });
    }
    if !out.is_empty() && !out.iter().any(|m| m.id == DEFAULT) {
        out.truncate(MAX_MODELS - 1); // the program's own choice is always there, and the cap holds
        out.insert(0, Model { id: DEFAULT.to_string(), name: DEFAULT.to_string(), efforts: union(&out) });
    }
    out
}

/// Claude: the `response` of a control response, when it is the success that answers `ticket` (the `initialize` that asked for the list); an empty list for any other answer.
pub fn from_claude_reply(response: &Value, ticket: &str) -> Vec<Model> {
    if response["subtype"] == "success" && response["request_id"] == ticket {
        from_claude_init(&response["response"])
    } else {
        Vec::new()
    }
}

/// Codex: the `data` of the answer to `model/list`, the models that are not hidden, with the efforts each says it supports.
pub fn from_codex(result: &Value) -> Vec<Model> {
    let mut out: Vec<Model> = Vec::new();
    for item in result.get("data").and_then(Value::as_array).into_iter().flatten() {
        let id = text(item, "model");
        let id = if id.is_empty() { text(item, "id") } else { id };
        if out.len() >= MAX_MODELS || item.get("hidden").and_then(Value::as_bool) == Some(true) || !id_ok(id) || out.iter().any(|m| m.id == id) {
            continue;
        }
        let name = clean(text(item, "displayName"));
        let efforts = item.get("supportedReasoningEfforts").and_then(Value::as_array).into_iter().flatten().map(|e| text(e, "reasoningEffort").to_string());
        out.push(Model { id: id.to_string(), name: if name.is_empty() { id.to_string() } else { name }, efforts: sorted(efforts) });
    }
    out
}

/// agy: the result of `session/new` (or the options an answer to a switch carries): the families of `configOptions[model]`, the levels of each family from the ids of
/// `models.availableModels` (`<family>-<level>`; a family that is itself an id has none to choose), and what the program runs on now.
pub fn from_agy(result: &Value) -> Offered {
    let options = result.get("configOptions").and_then(Value::as_array).cloned().unwrap_or_default();
    let option = |id: &str| options.iter().find(|o| text(o, "id") == id).cloned();
    let Some(families) = option("model") else { return Offered::default() };
    let ids: Vec<&str> = result.pointer("/models/availableModels").and_then(Value::as_array).into_iter().flatten().map(|m| text(m, "modelId")).collect();
    let mut models: Vec<Model> = Vec::new();
    for family in families.get("options").and_then(Value::as_array).into_iter().flatten() {
        let id = text(family, "value");
        if models.len() >= MAX_MODELS || !id_ok(id) || models.iter().any(|m| m.id == id) {
            continue;
        }
        let levels = LEVELS.iter().filter(|l| ids.contains(&format!("{id}-{l}").as_str())).map(|l| l.to_string());
        let name = clean(text(family, "name"));
        models.push(Model { id: id.to_string(), name: if name.is_empty() { id.to_string() } else { name }, efforts: sorted(levels) });
    }
    let (model, effort) = agy_now(&options);
    Offered { ready: !models.is_empty(), models, model, effort, ..Offered::default() }
}

/// What agy runs on now, from its `configOptions` (the list of `session/new`, or the one that the answer to a switch carries): the family and the level. The level is None
/// when the option is not there (a model with a fixed level has none to choose).
fn agy_now(options: &[Value]) -> (Option<String>, Option<String>) {
    let now = |id: &str| options.iter().find(|o| text(o, "id") == id).map(|o| text(o, "currentValue").to_string());
    (now("model").filter(|v| id_ok(v)), now("thought_level").filter(|v| level_ok(v)))
}

/// What agy runs on after the answer to a switch (`what` is `model` or `effort`, `value` what was asked, `answer` the program's result): an answer with its options says the family and
/// the level now (a family with one fixed level has none to choose, so a model switch takes the level the program names and nothing else); one without options is taken at its word for
/// what was asked, and says nothing of the level.
pub fn agy_switched(offered: &mut Offered, what: &str, value: &str, answer: &Value) {
    let options = answer.get("configOptions").and_then(Value::as_array).cloned().unwrap_or_default();
    let silent = options.is_empty();
    let (model, effort) = agy_now(&options);
    if what == "model" {
        if let Some(family) = model.or_else(|| silent.then(|| value.to_string())) {
            offered.model = Some(family);
        }
        offered.effort = effort;
    } else if let Some(level) = effort.or_else(|| silent.then(|| value.to_string())) {
        offered.effort = Some(level);
    }
}

/// The id of the model agy runs on, as its own `currentModelId` says it, for the header of the session: the family and its level (`<family>-<level>`), or the family alone when it has
/// no level to choose or the level is not one of its own.
pub fn agy_model_id(offered: &Offered) -> Option<String> {
    let family = offered.model.as_deref()?;
    let takes = |level: &str| offered.models.iter().any(|m| m.id == family && m.efforts.iter().any(|e| e == level));
    Some(match offered.effort.as_deref() {
        Some(level) if takes(level) => format!("{family}-{level}"),
        _ => family.to_string(),
    })
}

/// A choice for a conversation of Codex that is begun. When the program did not say what it has (it did not answer in time), only the shape of the names is looked at: the last choice of the person
/// is not a reason to refuse the conversation, and the program itself refuses what it does not have.
pub fn check_new(models: &[Model], model: Option<&str>, effort: Option<&str>) -> Result<(), &'static str> {
    if models.is_empty() {
        return if model.map_or(true, id_ok) && effort.map_or(true, level_ok) { Ok(()) } else { Err("bad_request") };
    }
    check(false, models, None, model, effort)
}

/// What a choice may be, checked before anything is sent. `claude` takes any model name of the rule (the program says what it knows) and the live levels of its help;
/// the others take only what the lists offer, and an effort is checked against the model it is for (the new one when a model is chosen too, else the current one).
/// `bad_request`: a value of a wrong shape or no choice at all; `option_unavailable`: a shape that is right but not offered.
pub fn check(claude: bool, models: &[Model], current: Option<&str>, model: Option<&str>, effort: Option<&str>) -> Result<(), &'static str> {
    if model.is_none() && effort.is_none() {
        return Err("bad_request");
    }
    if model.is_some_and(|m| !id_ok(m)) || effort.is_some_and(|e| !level_ok(e)) {
        return Err("bad_request");
    }
    if let Some(m) = model {
        if !claude && !models.iter().any(|x| x.id == m) {
            return Err("option_unavailable");
        }
    }
    if let Some(e) = effort {
        let target = model.or(current);
        let taken: Vec<String> = match models.iter().find(|x| Some(x.id.as_str()) == target) {
            Some(found) => found.efforts.clone(),
            None if claude => models.first().map(|m| m.efforts.clone()).unwrap_or_default(),
            None => union(models),
        };
        if !taken.iter().any(|t| t == e) {
            return Err("option_unavailable");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- waiters

type Waiters = Mutex<Option<HashMap<String, Sender<Result<Value, String>>>>>;
static WAITERS: Waiters = Mutex::new(None);
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A token for a request of a switch, and the place its answer will be put.
pub fn waiter() -> (String, Receiver<Result<Value, String>>) {
    let token = format!("{TOKEN}{}", COUNTER.fetch_add(1, Ordering::SeqCst) + 1);
    let (tx, rx) = mpsc::channel();
    WAITERS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(token.clone(), tx);
    (token, rx)
}

/// The answer of a program to the request with this token: the result, or the program's own words for a refusal (clipped and cleaned here). False when nobody waits for it.
pub fn answer(token: &str, result: Result<Value, String>) -> bool {
    let sender = WAITERS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|w| w.remove(token));
    let result = result.map_err(|words| clean(&words));
    sender.is_some_and(|tx| tx.send(result).is_ok())
}

/// Waits for the answer (at most `WAIT`); a token that got none is forgotten, so a late answer finds nobody.
pub fn wait(token: &str, rx: &Receiver<Result<Value, String>>) -> Result<Value, String> {
    wait_for(token, rx, WAIT)
}

/// A token whose request could not be sent: nobody will answer it.
pub fn forget(token: &str) {
    WAITERS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(|w| w.remove(token));
}

/// Whether a request with this token still has a place for its answer (for the tests of whoever uses the component: a waiter that is not forgotten is a leak that no answer shows, as its receiver is gone).
#[cfg(any(test, feature = "testing"))]
pub fn waiting(token: &str) -> bool {
    WAITERS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|w| w.contains_key(token))
}

/// `wait` with a limit of the caller's own: the answer, or `the program did not answer`; the token is forgotten either way.
pub fn wait_for(token: &str, rx: &Receiver<Result<Value, String>>, limit: Duration) -> Result<Value, String> {
    let got = rx.recv_timeout(limit);
    WAITERS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(|w| w.remove(token));
    got.unwrap_or_else(|_| Err("the program did not answer".to_string()))
}

#[cfg(test)]
#[path = "../../../tests/components/offered/unit/tests.rs"]
mod tests;
