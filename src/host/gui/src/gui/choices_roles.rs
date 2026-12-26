//! The two roles of an Orchestrator of agy in the window `Model and effort` (`M31-P07b`, decision D10 of the plan of `M25-P14`). An Orchestrator plans with one model and works with another, and
//! the program has no option for them: the host reads and writes them in the settings of the home the session runs in (`session.choices` answers with `roles`, `session.choose` takes `planner` or
//! `executor`). The window gets one more row, of three cards: whose model and effort the two rows under it show, the session's own, the planner's (Main) or the executor's (Subagent). A role is one
//! value, a model with a level (`<model>-<level>`), so a card and a picture of bars are the same pick as for the session, asked of the host under the name of the role. What is written is said as
//! written: whether the program takes it, and when, is not known to the window and it does not say so.

use serde_json::Value;

use super::{Choices, Group, Offer};

/// The three whose model the rows can show, in the order of the cards.
pub(crate) const WHO: [&str; 3] = ["Session", "Main (Planner)", "Subagent (Executor)"];

/// The names the host takes for the two roles, and its word for the program's own choice (the key is taken out of the settings).
const KEYS: [&str; 2] = ["planner", "executor"];
const OWN: &str = "default";
const OWN_NAME: &str = "The program's own choice";
/// What one turn of the real program showed about the roles (M31-P07c).
const SEEN: &str = "A turn's record names only the Orchestrator.";

/// What the host said of the two roles, and the session's own model, effort and models, kept while a role is shown in their place.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Roles {
    /// What the settings hold for the planner and the executor (empty: nothing written, the program's own choice).
    pub(crate) now: [String; 2],
    pub(crate) values: Vec<String>,
    pub(crate) own: (String, String, Vec<Offer>),
}

/// One card of the first row: the name, what it is on, whether the rows under it show it, and whether the keys are on it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WhoView {
    pub(crate) index: usize,
    pub(crate) name: &'static str,
    pub(crate) on: String,
    pub(crate) shown: bool,
    pub(crate) focused: bool,
}

impl Roles {
    /// The models a role can be: the program's own choice first, then every model of the session that the host lists a value for, with the levels it lists.
    fn offers(&self) -> Vec<Offer> {
        let mut out = vec![Offer { id: OWN.into(), name: OWN_NAME.into(), efforts: Vec::new() }];
        out.extend(self.own.2.iter().filter_map(|m| {
            let efforts: Vec<String> = m.efforts.iter().filter(|e| self.values.contains(&format!("{}-{e}", m.id))).cloned().collect();
            (!efforts.is_empty() || self.values.contains(&m.id)).then(|| Offer { id: m.id.clone(), name: m.name.clone(), efforts })
        }));
        out
    }

    /// The model and the level role `k` is on: the program's own choice when nothing is written, and no model when it is written in words the host does not list (a label of the program's own
    /// `/model`), which no card stands for.
    fn split(&self, k: usize) -> (String, String) {
        self.split_of(&self.now[k])
    }

    pub(super) fn split_of(&self, now: &str) -> (String, String) {
        if now.is_empty() || now == OWN {
            return (OWN.into(), String::new());
        }
        for m in self.offers().into_iter().skip(1) {
            if m.id == now {
                return (m.id, String::new());
            }
            if let Some(e) = m.efforts.iter().find(|e| format!("{}-{e}", m.id) == now) {
                return (m.id.clone(), e.clone());
            }
        }
        (String::new(), String::new())
    }

    /// Role `k` in words: the name of the model and the level, the program's own choice, or what is written as it is written.
    fn text(&self, k: usize) -> String {
        self.text_of(&self.now[k])
    }

    pub(super) fn text_of(&self, now: &str) -> String {
        let (model, level) = self.split_of(now);
        let name = self.own.2.iter().find(|m| m.id == model).map(|m| m.name.clone());
        match (name, model.as_str(), level.as_str()) {
            (_, OWN, _) => "the program's own choice".into(),
            (Some(name), _, "") => name,
            (Some(name), _, level) => format!("{name}, {level}"),
            (None, ..) => now.to_string(),
        }
    }
}

impl Choices {
    /// Takes the roles of the host's body. They are a row of the window only for a session of agy whose own model is an Orchestrator and for which the host lists values; what the rows showed
    /// (the session or a role) stays shown.
    pub(super) fn roles_absorb(&mut self, reply: &Value) {
        let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let values: Vec<String> = reply["roles"]["values"].as_array().into_iter().flatten().map(word).filter(|v| !v.is_empty()).collect();
        let on = self.provider == "agy" && self.model.contains("orchestrator") && !values.is_empty();
        self.roles = on.then(|| Roles { now: KEYS.map(|k| word(&reply["roles"][k])), values, own: (self.model.clone(), self.effort.clone(), self.models.clone()) });
        if self.roles.is_none() {
            (self.who, self.who_at) = (0, 0);
            if self.group == Group::Who {
                self.group = Group::Model;
            }
        }
        self.show(self.who);
    }

    /// Puts in the two rows the model and the effort of `who` (0 the session, 1 the planner, 2 the executor), with the cursors on what it is on.
    pub(crate) fn show(&mut self, who: usize) {
        let Some(r) = self.roles.as_ref() else { return };
        let who = who.min(WHO.len() - 1);
        let (model, effort, models) = match who {
            0 => r.own.clone(),
            k => {
                let (model, level) = r.split(k - 1);
                (model, level, r.offers())
            }
        };
        (self.who, self.who_at, self.model, self.effort, self.models) = (who, who, model, effort, models);
        self.cursors();
    }

    /// The cards of the first row (none when the session has no roles).
    pub(crate) fn whos(&self) -> Vec<WhoView> {
        let Some(r) = self.roles.as_ref() else { return Vec::new() };
        let session = r.own.2.iter().find(|m| m.id == r.own.0).map_or_else(|| r.own.0.clone(), |m| m.name.clone());
        let on = [session, r.text(0), r.text(1)];
        WHO.iter().zip(on).enumerate().map(|(index, (name, on))| WhoView { index, name, on, shown: index == self.who, focused: self.group == Group::Who && index == self.who_at }).collect()
    }

    /// The role the rows show, in words (none while they show the session).
    pub(super) fn role_text(&self) -> Option<String> {
        self.roles.as_ref().filter(|_| self.who != 0).map(|r| r.text(self.who - 1))
    }

    /// The name and the value to ask the host for when the rows show a role and the pick is `picked` of row `group` (none while they show the session): a model with the level the role has when
    /// the model takes it and its first level otherwise, or the model the role is on with the level picked.
    pub(super) fn role_asked(&self, group: Group, picked: &str) -> Option<(&'static str, String)> {
        let key = *KEYS.get(self.who.checked_sub(1)?)?;
        let value = match group {
            Group::Effort => format!("{}-{picked}", self.model),
            _ => match self.models.iter().find(|m| m.id == picked)? {
                m if m.id == OWN => OWN.to_string(),
                m if m.efforts.contains(&self.effort) => format!("{}-{}", m.id, self.effort),
                m => m.efforts.first().map_or_else(|| m.id.clone(), |e| format!("{}-{e}", m.id)),
            },
        };
        Some((key, value))
    }

    /// The sentence after a role was changed: what the settings hold now, and what a turn of the real program showed (M31-P07c, one turn of agy 1.6.4 with two roles chosen: every answer of
    /// the main conversation and of the subagent's is recorded under the Orchestrator, and no record of the turn names the model of a role). Nothing about whether the program takes the role.
    pub(super) fn role_sentence(&self) -> String {
        format!("{} is written to the settings: {}. {SEEN}", WHO[self.who.min(WHO.len() - 1)], self.role_text().unwrap_or_default())
    }
}
