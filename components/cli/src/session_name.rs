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
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_session_is_named_by_its_id_then_by_its_name_then_by_the_first_part_of_its_id_and_a_name_of_two_names_neither() {
        let all = [
            json!({"session": "s1111111aaaa", "name": "Left", "provider": "claude"}),
            json!({"session": "s2222222bbbb", "name": "Right", "provider": "codex"}),
            json!({"session": "s3333333cccc", "name": "Right", "provider": "agy"}),
            json!({"session": "s4444444dddd", "name": "s1111111aaaa", "provider": "claude"}),
            json!({"session": "s4444444eeee", "provider": "claude"}),
        ];
        assert_eq!(resolve(&all, "Left"), Named::One("s1111111aaaa".into()));
        assert_eq!(resolve(&all, "s1111111aaaa"), Named::One("s1111111aaaa".into()), "an id is the id, whatever another session is called");
        assert_eq!(resolve(&all, "s222222"), Named::One("s2222222bbbb".into()), "the part of an id a header shows");
        assert_eq!(resolve(&all, "s22222"), Named::Unknown, "a shorter part names nothing");
        assert_eq!(resolve(&all, "left"), Named::Unknown, "a name is taken as it is written");
        assert_eq!(resolve(&all, ""), Named::Unknown);
        assert_eq!(resolve(&all, "Right"), Named::Several("2 sessions are called 'Right': s2222222bbbb (codex), s3333333cccc (agy). Name one by its id.".into()));
        assert!(matches!(resolve(&all, "s4444444"), Named::Several(_)), "a part that two ids begin with");
    }
}
