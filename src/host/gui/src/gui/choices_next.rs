//! What a person chooses in the window `Model and effort` while a turn runs (`M33-P05`): the host keeps it and uses it as soon as the turn ends. The window marks it `(next)`, says so in a sentence,
//! and says when it is in use. The line under the conversation says it too (`Row::chosen_next`), so it is seen with the window closed.

use serde_json::{json, Value};

use super::super::super::App;
use super::{Choices, Group, Step, ULTRACODE};

/// The host's `chosen_next`: what waits for the end of the turn.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Next {
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
    pub(crate) ultra: Option<bool>,
    /// The planner's and the executor's of an Orchestrator of agy.
    pub(crate) roles: [Option<String>; 2],
}

impl Next {
    pub(crate) fn of(said: &Value) -> Next {
        let word = |name: &str| said[name].as_str().map(crate::gui::clean).filter(|w| !w.is_empty());
        Next { model: word("model"), effort: word("effort"), ultra: said["ultracode"].as_bool(), roles: [word("planner"), word("executor")] }
    }

    pub(crate) fn is_empty(&self) -> bool {
        *self == Next::default()
    }

    /// `opus, effort high`: all that waits, in a few words; empty when nothing does.
    pub(crate) fn words(&self) -> String {
        let named = |name: &str, value: &Option<String>| value.as_ref().map(|v| format!("{name} {v}"));
        let ultra = self.ultra.map(|on| format!("{ULTRACODE} {}", on_off(on)));
        [self.model.clone(), named("effort", &self.effort), ultra, named("planner", &self.roles[0]), named("executor", &self.roles[1])].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}

pub(super) fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

const WHEN: &str = "used as soon as this turn ends";

impl Choices {
    /// The model and the effort that wait, of the one whose rows are shown (the session, or a role).
    pub(super) fn next_shown(&self) -> (Option<String>, Option<String>) {
        match (self.who, self.roles.as_ref()) {
            (0, _) | (_, None) => (self.next.model.clone(), self.next.effort.clone()),
            (who, Some(roles)) => match self.next.roles.get(who - 1).cloned().flatten() {
                Some(value) => {
                    let (model, level) = roles.split_of(&value);
                    (Some(model), Some(level).filter(|l| !l.is_empty()))
                }
                None => (None, None),
            },
        }
    }

    /// Whether something waits in the row of `group`: then the one that runs now can be chosen again, which takes the wait away.
    pub(super) fn waits_in(&self, group: Group) -> bool {
        let (model, effort) = self.next_shown();
        if group == Group::Model { model.is_some() } else { effort.is_some() }
    }

    /// The orchestration as it will be: on or off once the turn has ended.
    pub(super) fn ultra_to_come(&self) -> Option<bool> {
        self.ultra.map(|now| self.next.ultra.unwrap_or(now))
    }

    /// Puts the two cursors on what waits, else on what runs now.
    pub(super) fn cursors(&mut self) {
        let (model, effort) = self.next_shown();
        let (model, effort) = (model.unwrap_or_else(|| self.model.clone()), effort.unwrap_or_else(|| self.effort.clone()));
        self.model_at = self.models.iter().position(|m| m.id == model).unwrap_or(0);
        self.effort_at = self.efforts.iter().position(|e| *e == effort).unwrap_or(0);
    }

    /// What the window says when it opens on a session at work: that a choice can be made, or what was chosen already.
    pub(super) fn turn_sentence(&self) -> String {
        match (self.next.is_empty(), self.busy) {
            (false, _) => format!("Chosen: {}. It is {WHEN}.", self.next.words()),
            (true, true) => format!("A turn is running: what you choose is {WHEN}."),
            (true, false) => String::new(),
        }
    }

    /// The sentence after a pick of `name` in the row of `group`, from the host's answer.
    pub(super) fn picked_sentence(&self, group: Group, name: &str) -> String {
        if self.who != 0 {
            return match self.roles.as_ref().zip(self.next.roles.get(self.who - 1).cloned().flatten()) {
                Some((roles, value)) => format!("{}: {} is {WHEN}.", super::WHO[self.who.min(super::WHO.len() - 1)], roles.text_of(&value)),
                None => self.role_sentence(),
            };
        }
        let ultra = group == Group::Effort && name == ULTRACODE;
        match group {
            Group::Who => String::new(),
            Group::Model if self.next.model.as_deref() == Some(name) => format!("{} is {WHEN}.", self.name_of(name)),
            Group::Model if self.busy => format!("It stays on {}.", self.name_of(name)),
            Group::Model => format!("Now on {}.", self.name_of(name)),
            Group::Effort if ultra => match (self.next.ultra, self.ultra == Some(true)) {
                (Some(on), _) => format!("{ULTRACODE} {} is {WHEN}.", on_off(on)),
                (None, now) if self.busy => format!("{ULTRACODE} stays {}.", on_off(now)),
                (None, now) => format!("{ULTRACODE} is now {}.", on_off(now)),
            },
            Group::Effort if self.next.effort.as_deref() == Some(name) => format!("Effort {name} is {WHEN}."),
            Group::Effort if self.busy => format!("Effort stays {name}."),
            Group::Effort => format!("Effort is now {name}."),
        }
    }

    /// The turn has ended and `was` waited: whether the session has it now.
    fn ended_sentence(&self, was: &Next) -> String {
        let (model, effort) = self.roles.as_ref().map_or((&self.model, &self.effort), |r| (&r.own.0, &r.own.1));
        let same = was.model.as_ref().is_none_or(|m| m == model) && was.effort.as_ref().is_none_or(|e| e == effort) && was.ultra.is_none_or(|on| self.ultra == Some(on));
        let role = |k: usize| was.roles[k].as_ref().is_none_or(|v| self.roles.as_ref().is_some_and(|r| r.now[k] == *v || (r.now[k].is_empty() && v == "default")));
        if same && role(0) && role(1) {
            format!("The turn has ended. In use now: {}.", was.words())
        } else {
            format!("The turn has ended, but {} was not taken: the conversation says why.", was.words())
        }
    }

    /// The host's answer to a question the window asked by itself because the turn ended: the cursor stays where the person has it.
    pub(super) fn followed(&mut self, reply: &Value) {
        let (was, at, who_at, said) = (self.next.clone(), (self.group, self.model_at, self.effort_at), self.who_at, std::mem::take(&mut self.sentence));
        self.absorb(reply);
        (self.group, self.model_at, self.effort_at) = (at.0, at.1.min(self.models.len().saturating_sub(1)), at.2.min(self.count(Group::Effort).saturating_sub(1)));
        self.who_at = who_at;
        self.sentence = if self.next == was && self.busy {
            said
        } else if self.next.is_empty() && !was.is_empty() {
            self.ended_sentence(&was)
        } else {
            self.turn_sentence()
        };
    }
}

impl App {
    /// A new status: a window that is open on a session whose turn has ended since asks the host what the session runs on now.
    pub(crate) fn choices_follow(&mut self) {
        let Some(c) = self.ui.panel.as_ref().filter(|p| p.step == Step::Choices).and_then(|p| p.choices.as_ref()).filter(|c| c.busy && !c.loading) else { return };
        let ended = self.ui.rows.iter().any(|r| r.session == c.session && r.activity != "working" && r.approvals.is_empty() && r.chosen_next.is_empty());
        if ended {
            let request = json!({"op": "session.choices", "session": c.session});
            if let Some(c) = self.ui.panel.as_mut().and_then(|p| p.choices.as_mut()) {
                c.follows = true;
            }
            self.choices_call(request, 8, None);
        }
    }
}
