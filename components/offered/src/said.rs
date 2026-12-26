//! What a program says of itself beside its models (`M31-P07y`): the commands and skills a person may write after `/`, the effort it works with when nobody chose one, and whether the
//! orchestration of Claude Code (`ultracode`, a switch beside the effort) can be turned on. The three shapes are cleaned and capped here as the models are.

use serde_json::Value;

use super::{clean_to, level_ok, text};

pub const MAX_COMMANDS: usize = 200;
const MAX_NAME: usize = 64;
const MAX_ABOUT: usize = 120;
const MAX_HINT: usize = 40;

/// One thing to write: `insert` is what goes in the box (`/name` for Claude and agy, `$name` for a skill of Codex).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Command {
    pub insert: String,
    pub about: String,
    pub hint: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub commands: Vec<Command>,
    pub ultracode: Option<bool>, // on or off; none: the program does not offer the switch
    pub goal: Option<super::Goal>, // of a Codex conversation (M31-P13)
    pub defaults: Vec<(String, String)>, // the effort each model of Codex takes when none is chosen
}

fn name_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME && name.chars().all(|c| c.is_alphanumeric() || "-_:.".contains(c))
}

fn listed<'a>(items: impl Iterator<Item = &'a Value>, lead: char, about: impl Fn(&Value) -> String, hint: impl Fn(&Value) -> String) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::new();
    for item in items.filter(|i| name_ok(text(i, "name"))) {
        let insert = format!("{lead}{}", text(item, "name"));
        if out.len() < MAX_COMMANDS && !out.iter().any(|c| c.insert == insert) {
            out.push(Command { insert, about: clean_to(&about(item), MAX_ABOUT), hint: clean_to(&hint(item), MAX_HINT) });
        }
    }
    out
}

fn array<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// Claude: the `commands` of the answer to `initialize` (its own commands, the person's and the skills).
pub fn commands_of_claude(result: &Value) -> Vec<Command> {
    listed(array(result, "commands"), '/', |c| text(c, "description").into(), |c| text(c, "argumentHint").into())
}

/// agy: the `available_commands_update` of a conversation.
pub fn commands_of_agy(update: &Value) -> Vec<Command> {
    listed(array(update, "availableCommands"), '/', |c| text(c, "description").into(), |c| c.pointer("/input/hint").and_then(Value::as_str).unwrap_or("").into())
}

/// Codex: the answer to `skills/list`; a skill is named with `$` in the words to it, and one the person switched off is left out.
pub fn skills_of_codex(result: &Value) -> Vec<Command> {
    let skills = array(result, "data").flat_map(|folder| array(folder, "skills")).filter(|s| s.get("enabled").and_then(Value::as_bool) != Some(false));
    let about = |s: &Value| s.pointer("/interface/shortDescription").and_then(Value::as_str).unwrap_or(text(s, "description")).to_string();
    listed(skills, '$', about, |_| String::new())
}

/// Codex: the effort each model of `model/list` takes when none is chosen.
pub fn defaults_of_codex(result: &Value) -> Vec<(String, String)> {
    array(result, "data").map(|m| (text(m, "model").to_string(), text(m, "defaultReasoningEffort").to_string())).filter(|(m, e)| super::id_ok(m) && level_ok(e)).take(super::MAX_MODELS).collect()
}

impl Said {
    pub fn default_of(&self, model: Option<&str>) -> Option<String> {
        self.defaults.iter().find(|(m, _)| Some(m.as_str()) == model).map(|(_, effort)| effort.clone())
    }
}

/// Claude: the answer to `get_settings`: the effort it works with now, and the switch when it can be turned on (or is on).
pub fn settings_of_claude(result: &Value) -> (Option<String>, Option<bool>) {
    let applied = &result["applied"];
    let on = applied["ultracodeRequested"].as_bool().or(applied["ultracode"].as_bool()) == Some(true);
    (Some(text(applied, "effort").to_string()).filter(|e| level_ok(e)), (on || applied["ultracodeAvailable"] == true).then_some(on))
}
