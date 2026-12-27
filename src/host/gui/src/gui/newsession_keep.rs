//! The row under the name of a new session (M33-P20): whether the name is for this session only, or the project's from now on. The host keeps the second in `.lico/project.json` of the folder, and
//! a session that is opened there without a name is then called that. The row is there only for a folder of this computer that a session works in directly.

use serde_json::{json, Value};

use super::Form;

pub(super) const CHOICES: [&str; 2] = ["This session only", "Keep as this project's name"];
/// The most characters of a project's name (the host's `seat::NAME_CHARS`).
const MOST: usize = 36;

#[derive(Default)]
pub struct Keep {
    /// The host looked at the folder and it is one.
    pub(super) here: bool,
    pub(super) chosen: bool,
}

/// What the host said of a folder (`folder.git`) that is there: no reason why not.
pub(super) fn is_folder(reply: &Value) -> bool {
    reply["ok"] == json!(1) && reply["reason"].is_null()
}

/// The words for a session that was started, but whose name the folder did not take.
pub(super) fn not_kept(reply: &Value) -> Option<String> {
    (reply["name_kept"] == json!(false)).then(|| "The session is open, but the project folder did not take its name.".to_string())
}

impl Form {
    pub(super) fn can_keep(&self) -> bool {
        self.keep.here && !self.local && !self.worktree && self.bot_dir.is_none() && self.going_on.is_none() && !self.wiz.is_some_and(|w| w.home)
    }

    /// The name that is typed is to be the project's.
    pub(super) fn keeps(&self) -> bool {
        self.can_keep() && self.keep.chosen && !self.name.trim().is_empty()
    }

    pub(super) fn keep_problem(&self, name: &str) -> Option<String> {
        (self.can_keep() && self.keep.chosen && name.trim().chars().count() > MOST).then(|| format!("a project's name has at most {MOST} characters"))
    }
}
