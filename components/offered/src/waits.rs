//! A choice made while a turn runs (`M33-P05`). It waits for the end of the turn: a model changed under a running turn is not defined for the three programs. It is the same five names a request
//! of a choice has, so that the reply, the status and the hand-over to the next build of the host say it alike.

use serde_json::{json, Map, Value};

use super::Model;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waits {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub ultracode: Option<bool>,
    pub planner: Option<String>, // the two roles of agy's Orchestrator
    pub executor: Option<String>,
}

/// What stands after `asked`, when the session runs on `now`: the value that waits, or none when it is the one the session has.
pub fn unless_now<T: PartialEq>(asked: T, now: Option<&T>) -> Option<T> {
    (now != Some(&asked)).then_some(asked)
}

impl Waits {
    pub fn is_empty(&self) -> bool {
        *self == Waits::default()
    }

    /// The model and the effort asked for while the session runs on `now`: the later choice takes the place of the earlier one, the one the session has takes it away, and an effort that the model
    /// to come does not take goes with it.
    pub fn choose(&mut self, now: (Option<&String>, Option<&String>), models: &[Model], model: Option<&str>, effort: Option<&str>) {
        if let Some(m) = model {
            self.model = unless_now(m.to_string(), now.0);
        }
        if let Some(e) = effort {
            self.effort = if self.model.is_some() { Some(e.to_string()) } else { unless_now(e.to_string(), now.1) };
        } else if model.is_some() {
            let to_come = self.model.as_ref().or(now.0);
            let listed = models.iter().find(|m| Some(&m.id) == to_come);
            self.effort = self.effort.take().filter(|e| listed.is_none_or(|m| m.efforts.contains(e)));
        }
    }

    /// Lets go of what was carried out; a choice made meanwhile stays.
    pub fn done(&mut self, carried: &Waits) {
        fn leave<T: PartialEq>(mine: &mut Option<T>, carried: &Option<T>) {
            if mine == carried {
                *mine = None;
            }
        }
        leave(&mut self.model, &carried.model);
        leave(&mut self.effort, &carried.effort);
        leave(&mut self.ultracode, &carried.ultracode);
        leave(&mut self.planner, &carried.planner);
        leave(&mut self.executor, &carried.executor);
    }

    /// What waits, by its names; none when nothing does.
    pub fn entry(&self) -> Option<Value> {
        let mut out = Map::new();
        for (name, value) in [("model", &self.model), ("effort", &self.effort), ("planner", &self.planner), ("executor", &self.executor)] {
            if let Some(value) = value {
                out.insert(name.into(), json!(value));
            }
        }
        if let Some(on) = self.ultracode {
            out.insert("ultracode".into(), json!(on));
        }
        (!out.is_empty()).then_some(Value::Object(out))
    }

    pub fn of_entry(from: &Value) -> Waits {
        let word = |name: &str| from[name].as_str().map(str::to_string);
        Waits { model: word("model"), effort: word("effort"), ultracode: from["ultracode"].as_bool(), planner: word("planner"), executor: word("executor") }
    }
}
