//! What Codex is told when its program starts (M31-P15): where the person decides. It goes in as the setting `developer_instructions` of this one start. A person who has that setting in their own
//! `config.toml` keeps it: the words of Lico would take its place, and the instructions of the tool server and the reminder after a turn say the same.

use serde_json::json;
use std::path::{Path, PathBuf};

/// The value of `-c` for this start, none when the session has no such tool (it runs in no folder) or the person has words of their own. `home` is the private home of the account, none for the person's own.
pub(super) fn setting(in_folder: bool, home: Option<&Path>) -> Option<String> {
    if !in_folder {
        return None;
    }
    let of = |key: &str| std::env::var_os(key).map(PathBuf::from);
    let home = home.map(Path::to_path_buf).or_else(|| of("CODEX_HOME")).or_else(|| of("HOME").map(|h| h.join(".codex")))?;
    if std::fs::read_to_string(home.join("config.toml")).is_ok_and(|text| has_own_words(&text)) {
        return None;
    }
    Some(format!("developer_instructions={}", json!(lico_board::asked_in_text::start_words("the tool `decision` of `lico`")))) // a JSON text is a TOML text here: one line, no control character
}

fn has_own_words(config: &str) -> bool {
    config.lines().any(|line| line.trim_start().trim_start_matches('"').starts_with("developer_instructions"))
}

#[cfg(test)]
mod tests {
    use super::has_own_words;

    #[test]
    fn the_persons_own_words_are_seen_and_nothing_else_is() {
        assert!(has_own_words("model = \"x\"\ndeveloper_instructions = \"\"\"\nbe brief\n\"\"\"\n") && has_own_words("[profiles.a]\n  developer_instructions = \"b\""));
        assert!(!has_own_words("") && !has_own_words("model = \"x\"\n# developer_instructions = \"no\"\n"));
    }
}

/// What the record says when the program does not open the conversation, with its own reason; `known`: one that was there before.
pub(super) fn refused(reason: &str, known: bool) -> String {
    if reason.contains("already has an active writer") {
        return "[this conversation is open in another window, a codex in a terminal for example: close it there, and about a minute later what you write here goes on]".to_string();
    }
    format!("[Codex would not {}: {reason}]", if known { "continue this conversation" } else { "start" })
}
