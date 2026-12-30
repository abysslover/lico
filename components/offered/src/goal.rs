//! The goal of a Codex conversation (`M31-P13`): what the program says of it (`thread/goal/*`), and the words a person writes for it. The terminal of Codex has `/goal` and `/persistent`; the server that
//! the host speaks with knows them as calls, not as words, so a line sent as it stands only reaches the agent, which cannot lift a goal that the usage limit stopped.

use serde_json::{json, Value};

use super::{clean_to, text, Command, Model};

const MAX_OBJECTIVE: usize = 200;
/// The longest goal the program takes (0.180.0).
const MAX_WHOLE: usize = 4000;
/// The effort that keeps a model of Codex at work until the task is done ("persistent mode" in its terminal).
pub const PERSISTENT: &str = "persistent";

/// A goal that is not reached: `state` is `active`, or why it stands still (`paused`, `blocked`, `usage`, `budget`).
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub objective: String,
    /// As it was written: `objective` is what is shown of it, on one line and cut.
    pub whole: String,
    pub state: &'static str,
}

impl Goal {
    /// The `goal` of the program's words; none when there is none or it is reached.
    pub fn of(goal: &Value) -> Option<Goal> {
        let state = match text(goal, "status") {
            "" | "complete" => return None,
            "active" => "active",
            "blocked" => "blocked",
            "usageLimited" => "usage",
            "budgetLimited" => "budget",
            _ => "paused",
        };
        Some(Goal::with(text(goal, "objective"), state))
    }

    fn with(whole: &str, state: &'static str) -> Goal {
        Goal { objective: clean_to(&whole.replace('\n', " "), MAX_OBJECTIVE), whole: whole.chars().take(MAX_WHOLE).collect(), state }
    }

    /// The same goal as the program is told it for another conversation, where it stands as it stood here (M33-P40).
    pub fn carried(&self) -> Value {
        let status = match self.state {
            "usage" => "usageLimited",
            "budget" => "budgetLimited",
            as_it_is => as_it_is,
        };
        json!({"objective": self.whole, "status": status})
    }

    pub fn active(&self) -> bool {
        self.state == "active"
    }

    /// For the status of the session.
    pub fn entry(&self) -> Value {
        json!({"state": self.state, "objective": self.objective})
    }

    /// For another build of the host, which `of_entry` reads.
    pub fn handed(&self) -> Value {
        json!({"state": self.state, "objective": self.objective, "whole": self.whole})
    }

    /// The goal that `handed` said; a build before M33-P40 said no more than `entry`.
    pub fn of_entry(entry: &Value) -> Option<Goal> {
        let state = ["active", "paused", "blocked", "usage", "budget"].into_iter().find(|state| *state == text(entry, "state"))?;
        Some(Goal::with(entry["whole"].as_str().unwrap_or(text(entry, "objective")), state))
    }

    /// Where it stands, for the record of the conversation.
    pub fn told(&self) -> String {
        let stands = match self.state {
            "active" => return format!("[goal] at work on: {} (/goal edit and new words change it)", self.objective),
            "usage" => "stopped, the usage limit of the account was reached",
            "budget" => "stopped, its budget of tokens is used up",
            "blocked" => "stopped, the agent needs something from you",
            _ => "paused",
        };
        format!("[goal] {stands}: {} (/goal resume goes on)", self.objective)
    }
}

/// What a person asked for with `/goal` or `/persistent`.
#[derive(Clone, Debug, PartialEq)]
pub enum GoalWord {
    Show,
    Resume,
    Pause,
    Clear,
    Edit(String),
    Set(String),
    Persist(bool),
}

/// The words of a line that is one of the two commands; any other line is for the agent.
pub fn goal_word(line: &str) -> Option<GoalWord> {
    let line = line.trim();
    let (name, rest) = line.split_once(char::is_whitespace).map_or((line, ""), |(name, rest)| (name, rest.trim()));
    match (name, rest.to_ascii_lowercase().as_str()) {
        ("/persistent" | "/persistence", "" | "on") => Some(GoalWord::Persist(true)),
        ("/persistent" | "/persistence", "off") => Some(GoalWord::Persist(false)),
        ("/goal", "") => Some(GoalWord::Show),
        ("/goal", "resume" | "continue") => Some(GoalWord::Resume),
        ("/goal", "pause") => Some(GoalWord::Pause),
        ("/goal", "clear") => Some(GoalWord::Clear),
        ("/goal", _) => Some(match rest.split_once(char::is_whitespace) {
            Some((word, to)) if word.eq_ignore_ascii_case("edit") => GoalWord::Edit(to.trim().to_string()),
            _ => GoalWord::Set(rest.to_string()),
        }),
        _ => None,
    }
}

/// The models that have the persistent mode.
pub fn persistent_models(models: &[Model]) -> Vec<&str> {
    models.iter().filter(|m| m.efforts.iter().any(|e| e == PERSISTENT)).map(|m| m.id.as_str()).collect()
}

/// What may be written after `/` in a conversation of Codex: the commands that the host carries out, then the skills.
pub fn commands_of_codex(models: &[Model], skills: Vec<Command>) -> Vec<Command> {
    let own = |insert: &str, hint: &str, about: &str| Command { insert: insert.into(), about: about.into(), hint: hint.into() };
    let mut out = vec![own("/goal", "<goal>, pause, resume, clear", "Work on by itself until the goal is reached")];
    if !persistent_models(models).is_empty() {
        out.push(own("/persistent", "on, off", "Keep working on a long task"));
    }
    out.push(own("/compact", "", "Shorten the conversation to its gist"));
    out.extend(skills.into_iter().filter(|c| c.insert.starts_with('$')));
    out.truncate(super::MAX_COMMANDS);
    out
}

#[cfg(test)]
#[path = "../../../tests/components/offered/unit/goal__tests.rs"]
mod tests;
