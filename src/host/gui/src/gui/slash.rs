//! `/` at the start of what is written shows what the program of the conversation can be asked by name (`M31-P07y`, the owner's request of 2026-12-26): its commands and skills, as the program itself
//! named them to the host, and the few of Lico. The list is the popup of `@Name` (`mention_popup.rs`); this file is which lines it has. Tab, Enter or a click writes the name; nothing is sent by it.

use serde_json::{json, Value};

use super::mention_popup::MentionCandidate;
use super::panel::AsyncJob;
use super::App;

/// What the program of `session` named, asked for each time a person begins with `/`.
#[derive(Default)]
pub(crate) struct Slash {
    session: String,
    commands: Vec<Command>,
    /// The list is on the screen: it is not asked for again before it has gone.
    open: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Command {
    insert: String,
    about: String,
    hint: String,
}

/// What Lico does itself in a conversation, whatever the program: the name, the words after it, what it does.
const OWN: [(&str, &str, &str); 4] = [
    ("/model", "", "Change the model (Lico)"),
    ("/effort", "", "Change how hard it thinks (Lico)"),
    ("/rename", "<name>", "Give this conversation another name (Lico)"),
    ("/exit", "", "End this conversation (Lico)"),
];

/// The first word when it begins with `/` (or with `$`, the sign of Codex's skills) at the very start of the draft and the cursor is in it: the end of it, and the word itself.
pub(super) fn first_word(text: &str, cursor: usize) -> Option<(usize, String)> {
    let word = text.get(..cursor)?;
    let named = word.starts_with(['/', '$']) && !word.chars().any(char::is_whitespace);
    let ends = text[cursor..].chars().next().map_or(true, char::is_whitespace);
    (named && ends).then(|| (cursor, word.to_string()))
}

/// The lines for `word`: the name that is the word itself, those that begin with it, then those that have it inside, then those whose explanation has it. The sign itself is not compared: a skill of Codex is `$name`.
fn matching(commands: &[Command], word: &str) -> Vec<Command> {
    let bare = |name: &str| name.trim_start_matches(['/', '$']).to_lowercase();
    let (sign, wanted) = (word.starts_with('$'), bare(word));
    let place = |c: &Command| match bare(&c.insert) {
        _ if sign && !c.insert.starts_with('$') => None,
        name if name == wanted => Some(0),
        name if name.starts_with(&wanted) => Some(1),
        name if name.contains(&wanted) => Some(2),
        _ => (wanted.chars().count() > 2 && c.about.to_lowercase().contains(&wanted)).then_some(3),
    };
    let mut found: Vec<(u8, &Command)> = commands.iter().filter_map(|c| Some((place(c)?, c))).collect();
    found.sort_by_key(|(rank, _)| *rank); // (stable: the program's own order stays)
    found.into_iter().map(|(_, c)| c.clone()).collect()
}

impl App {
    fn slash_word(&self) -> Option<(usize, String)> {
        let here = !self.session.is_empty() && self.ui.calls.active_call.is_none() && !self.browser_active();
        here.then(|| first_word(self.ed.text(), self.ed.cursor())).flatten()
    }

    /// The lines of the popup for a draft that begins with `/`: the same tuple as those of `@Name`. None when nothing has that name (a path, for example).
    pub(super) fn slash_candidates(&self) -> Option<(usize, usize, String, Vec<MentionCandidate>)> {
        let (end, word) = self.slash_word()?;
        let own = if self.choices_reason().is_none() { &OWN[..] } else { &OWN[2..] };
        let mut all: Vec<Command> = own.iter().map(|(insert, hint, about)| Command { insert: (*insert).into(), about: (*about).into(), hint: (*hint).into() }).collect();
        let slash = &self.ui.mention.slash;
        let programs = if slash.session == self.session { &slash.commands[..] } else { &[] };
        all.extend(programs.iter().filter(|c| !OWN.iter().any(|own| own.0 == c.insert)).cloned());
        let list: Vec<MentionCandidate> = matching(&all, &word)
            .into_iter()
            .map(|c| MentionCandidate { display: format!("{} {}", c.insert, c.hint).trim_end().to_string(), insert_token: c.insert, subtitle: c.about, session: None })
            .collect();
        (!list.is_empty()).then_some((0, end, word, list))
    }

    /// Enter with the list on the screen writes the marked name instead of sending what is there. Not when the whole name is written already, and not when the line was not marked by the person and
    /// only has the words inside it: what they wrote is sent as it is.
    pub(super) fn slash_enter_writes(&self, word: &str, marked: &MentionCandidate) -> bool {
        self.slash_word().is_some() && marked.insert_token != word && (self.ui.mention.sel > 0 || marked.insert_token.starts_with(word))
    }

    /// Asks the host for the names when a person begins with `/`: a program adds and loses skills while it runs.
    pub(super) fn slash_look(&mut self) {
        let shown = self.slash_word().is_some() && self.has_prompt_target();
        let other = self.ui.mention.slash.session != self.session; // (from one draft that begins with `/` to another: the list never went)
        if shown && (other || !self.ui.mention.slash.open) {
            let session = self.session.clone();
            if other {
                self.ui.mention.slash = Slash { session: session.clone(), ..Slash::default() };
            }
            self.ui.mention.slash.open = true;
            self.spawn_host_call(json!({"op": "session.choices", "session": session}), 8, |_| AsyncJob::Slash { session });
        }
        self.ui.mention.slash.open = shown;
    }

    pub(crate) fn on_slash_async(&mut self, session: &str, reply: &Value) {
        let slash = &mut self.ui.mention.slash;
        if slash.session != session || reply["ok"] != json!(1) {
            return; // another conversation is open now, or the host did not say: what was known stays
        }
        let word = |v: &Value| v.as_str().unwrap_or("").to_string();
        slash.commands = reply["commands"].as_array().into_iter().flatten().map(|c| Command { insert: word(&c["insert"]), about: word(&c["about"]), hint: word(&c["hint"]) }).filter(|c| c.insert.len() > 1).collect();
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/slash_tests.rs"]
mod tests;
