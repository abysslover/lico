//! The contexts of a session, told apart by their order (M33-P59). A session goes on in an empty context many times and keeps its name; its contexts are numbered from 0 up, so that one can see which agent
//! answered what. The number is kept and raised, never counted from the conversations it went on from (`Session::earlier` has gaps). Plain data and its form in the registry; the step that begins one is
//! `Session::begins_context`.

pub use crate::kept::Context;
use serde_json::{json, Value};

/// The most contexts a session remembers; the oldest is let go, and the numbers go on.
pub const MOST: usize = 200;
/// The most models one context names, and the longest name of one.
const MOST_MODELS: usize = 8;
const MODEL_CHARS: usize = 80;

/// The beginning of the line that stands where a new context begins. Every reader of the record goes by it.
pub const LINE: &str = "[new context] ";

impl Context {
    pub fn takes_model(&mut self, model: &str) -> bool {
        let new = !model.is_empty() && model.chars().count() <= MODEL_CHARS && !model.chars().any(char::is_control) && self.models.len() < MOST_MODELS && !self.models.iter().any(|m| m == model);
        if new { self.models.push(model.to_string()); }
        new
    }
}

/// How a new context begins.
#[derive(Debug)]
pub enum Begins {
    /// In an empty conversation that is told the last turns of the one before.
    HandedOver,
    /// In the same conversation, made shorter in the program that runs, and told its last turns (agy, M36-P08).
    Shortened,
    /// In an empty conversation that was told nothing: the person emptied it in the program.
    Emptied,
    /// The session was given another account; it had this one.
    OtherAccount(Option<String>),
}

impl Begins {
    fn words(&self) -> &'static str {
        match self {
            Begins::HandedOver => "The conversation goes on from here with an empty context; its last turns were handed over.",
            Begins::Shortened => "The conversation goes on from here in a short context, in the same program; its last turns were handed over.",
            Begins::Emptied => "The conversation was emptied: nothing of it was handed over.",
            Begins::OtherAccount(_) => "The account was changed: an empty conversation begins here, and nothing was handed over.",
        }
    }
}

/// The name of a program as the line and the search say it.
pub fn program_name(provider: &str) -> &str {
    match provider {
        "claude" => "Claude",
        "codex" => "Codex",
        "local" => "Local LLM",
        other => other,
    }
}

/// The line of a new context. One whose number is not known is said without it, as before M33-P59.
pub fn line(number: Option<u64>, provider: &str, how: &Begins) -> String {
    let who = number.map(|n| format!("#{n} / {} / ", program_name(provider))).unwrap_or_default();
    format!("{LINE}{who}{}", how.words())
}

/// Whether the record is such a line, and the number it names. (An agent cannot write one: its lines have their own mark.)
pub fn begun_by(line: &[u8]) -> Option<Option<u64>> {
    let rest = std::str::from_utf8(line.strip_prefix(LINE.as_bytes())?).ok()?;
    Some(rest.strip_prefix('#').and_then(|rest| rest.split_once(" / ")?.0.parse().ok()))
}

/// Whether it is the line of a context that began with a change of the account.
pub(crate) fn of_an_account(line: &[u8]) -> bool {
    begun_by(line).is_some() && line.ends_with(Begins::OtherAccount(None).words().as_bytes())
}

/// A new context comes after `all`, and those are over (`at`: when).
pub(crate) fn after(all: &mut Vec<Context>, number: u64, at: u64) {
    if let Some(before) = all.last_mut() { before.ended.get_or_insert(at); }
    all.push(Context { number, began: at, ..Context::default() });
    all.drain(..all.len().saturating_sub(MOST));
}

/// The contexts of a conversation: the first and the last of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Of {
    pub first: u64,
    pub last: Context,
}

impl Of {
    /// `#23`, or `#3-#4` for a conversation that more than one context was in.
    pub fn number(&self) -> String {
        if self.first == self.last.number { format!("#{}", self.first) } else { format!("#{}-#{}", self.first, self.last.number) }
    }

    /// The number, the program and the models, as the search says them.
    pub fn words(&self) -> String {
        let models = if self.last.models.is_empty() { String::new() } else { format!(", {}", self.last.models.join(", ")) };
        format!("{}, {}{models}", self.number(), program_name(&self.last.provider))
    }

    pub fn json(&self) -> Value {
        let mut said = json!({"number": self.last.number, "program": self.last.provider, "models": self.last.models});
        if self.first != self.last.number { said["first"] = json!(self.first); }
        said
    }
}

pub fn of(all: &[Context], provider: &str, conversation: &str) -> Option<Of> {
    let mut its = all.iter().filter(|c| c.provider == provider && c.conversation.as_deref() == Some(conversation));
    let first = its.next()?;
    Some(Of { first: first.number, last: its.last().unwrap_or(first).clone() })
}

/// As the registry keeps them.
pub fn written(all: &[Context]) -> Value {
    all.iter().map(|c| json!({"number": c.number, "provider": c.provider, "account": c.account, "conversation": c.conversation, "began": c.began, "ended": c.ended, "models": c.models})).collect()
}

/// What the registry says; an entry that cannot be right is left out. None at all: they were not counted yet.
pub fn read(value: &Value) -> Vec<Context> {
    let mut all: Vec<Context> = Vec::new();
    for v in value.as_array().into_iter().flatten() {
        let (Some(number), Some(provider)) = (v["number"].as_u64(), v["provider"].as_str().filter(|p| p.len() <= 32)) else { continue };
        if all.last().is_some_and(|before| before.number >= number) { continue; }
        let text = |key: &str| v[key].as_str().filter(|t| !t.is_empty() && t.len() <= 128).map(str::to_string);
        let began = v["began"].as_u64().unwrap_or(0);
        let mut one = Context { number, provider: provider.into(), account: text("account"), conversation: text("conversation"), began, ended: v["ended"].as_u64(), models: Vec::new() };
        for model in v["models"].as_array().into_iter().flatten().filter_map(Value::as_str) { one.takes_model(model); }
        if let Some(before) = all.last_mut() { before.ended.get_or_insert(began); }
        all.push(one);
    }
    all.drain(..all.len().saturating_sub(MOST));
    all
}

/// How many of the contexts before are named beside the one that goes on.
const SHOWN: usize = 4;

/// What the status says of them: the one that goes on, and the newest of the ones before it.
pub fn status(all: &[Context]) -> Option<Value> {
    let (now, before) = all.split_last()?;
    let one = |c: &Context| {
        let mut said = json!({"number": c.number, "provider": c.provider, "account": c.account, "since": c.began, "models": c.models});
        if let Some(at) = c.ended { said["until"] = json!(at); }
        said
    };
    let mut said = one(now);
    if !before.is_empty() { said["before"] = before.iter().rev().take(SHOWN).map(one).collect(); }
    Some(said)
}

#[cfg(test)]
#[path = "../../../tests/components/core/unit/contexts_tests.rs"]
mod tests;
