//! The model and the effort a person chose, as the session keeps them: at once, or when the turn that runs has ended (`M33-P05`).

use super::Session;
use lico_offered::{Model, DEFAULT};

impl Session {
    /// Codex: the choice is a setting that every following turn carries (`models`: the list the choice was checked against). An effort chosen before that the new model does not take is taken back;
    /// the program's own for the model is used then.
    pub fn choose_for_turns(&mut self, models: &[Model], model: Option<&str>, effort: Option<&str>) {
        if let Some(m) = model {
            (self.settings.model, self.model) = (Some(m.to_string()), Some(m.to_string())); // the header says it now; the next turn carries it
            let takes = |e: &String| models.iter().any(|x| x.id == m && x.efforts.contains(e));
            if self.settings.effort.as_ref().is_some_and(|e| !takes(e)) {
                self.settings.effort = None;
            }
            self.offered.effort = self.offered.said.default_of(Some(m));
        }
        if let Some(e) = effort {
            self.settings.effort = Some(e.to_string());
        }
    }

    /// What waited for the end of the turn becomes the setting of the session, where that is all there is to do: for Codex always, for a program that is gone because its next start takes the
    /// settings. agy keeps its choice in the program that runs, so there it is over with the program, which the record says.
    pub fn settle_choice(&mut self) {
        let waits = std::mem::take(&mut self.choice);
        if waits.is_empty() {
            return;
        }
        let mut lines: Vec<String> = Vec::new();
        for (what, value) in [("model", &waits.model), ("effort", &waits.effort), ("planner", &waits.planner), ("executor", &waits.executor)] {
            if let Some(value) = value {
                lines.push(if self.provider == "agy" { format!("[{what} not changed] the program ended first: choose {value} again") } else { format!("[{what}: {value}]") });
            }
        }
        match self.provider {
            "codex" => {
                let models = self.offered.models.clone();
                self.choose_for_turns(&models, waits.model.as_deref(), waits.effort.as_deref());
            }
            "claude" => {
                if let Some(m) = waits.model {
                    self.settings.model = (m != DEFAULT).then_some(m);
                }
                self.settings.effort = waits.effort.or(self.settings.effort.take());
                if let Some(on) = waits.ultracode {
                    self.settings.ultracode = on;
                    lines.push(format!("[ultracode: {}]", if on { "on" } else { "off" }));
                }
            }
            "local" => {
                if let (Some(e), Some(target)) = (&waits.effort, self.settings.target.as_mut()) {
                    target.effort = Some(e.clone());
                }
                self.settings.effort = waits.effort.or(self.settings.effort.take());
            }
            _ => {}
        }
        for line in lines {
            self.append(line.into_bytes());
        }
        crate::flags::mark_dirty();
    }
}
