//! A session as it is named on the command line (`M31-P05`): by its id, by the name it was given, or by the first part of its id as the header of a transfer shows it.
//!
//! The id wins over a name, a name over a part of an id. A name that two sessions have names neither: the answer lists them, and the id is then what names one.

use serde_json::Value;

/// The shortest part of an id that is taken for it: what a header shows (`id7`).
pub const SHORTEST: usize = 7;

#[derive(Debug, PartialEq, Eq)]
pub enum Named {
    One(String),
    /// No session is called that.
    Unknown,
    /// More than one is: the line says which, for the person to choose by id.
    Several(String),
}

/// The session `word` names among `sessions` (the entries of `session.list`).
pub fn resolve(sessions: &[Value], word: &str) -> Named {
    let id_of = |s: &Value| s["session"].as_str().unwrap_or_default().to_string();
    if sessions.iter().any(|s| s["session"].as_str() == Some(word)) {
        return Named::One(word.to_string());
    }
    let by_name: Vec<&Value> = sessions.iter().filter(|s| s["name"].as_str() == Some(word)).collect();
    let found = if by_name.is_empty() && word.len() >= SHORTEST { sessions.iter().filter(|s| s["session"].as_str().is_some_and(|id| id.starts_with(word))).collect() } else { by_name };
    match found.as_slice() {
        [] => Named::Unknown,
        [one] => Named::One(id_of(one)),
        many => {
            let listed: Vec<String> = many.iter().map(|s| format!("{} ({})", id_of(s), s["provider"].as_str().unwrap_or("?"))).collect();
            Named::Several(format!("{} sessions are called '{word}': {}. Name one by its id.", many.len(), listed.join(", ")))
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/components/cli/unit/session_name__tests.rs"]
mod tests;
