//! What Codex says it offers (`M25-P14`, `M31-P07y`): the models and their efforts, the skills, and what the person chose among them. The choice is a setting of the session, so it is there after a
//! restart; without one the effort shown is the one the program takes for the model by itself.

use serde_json::{json, Value};

use super::{rpc, Link, Pending};
use crate::session::Session;

/// The questions to a program whose conversation is open.
pub(super) fn ask(link: &mut Link, cwd: &str) {
    let _ = rpc(link, "model/list", json!({"limit": lico_offered::MAX_MODELS}), Pending::Models, None);
    let _ = rpc(link, "skills/list", json!({"cwds": [cwd]}), Pending::Skills, None);
}

pub(super) fn models(s: &mut Session, result: &Value) {
    s.offered.models = lico_offered::from_codex(result);
    s.offered.said.defaults = lico_offered::defaults_of_codex(result);
    s.offered.ready = true;
    in_use(s);
    s.offered.said.commands = lico_offered::commands_of_codex(&s.offered.models, std::mem::take(&mut s.offered.said.commands));
    crate::offered_probe::CACHE.remember("codex", &s.offered.models); // for the sessions that are not connected
}

pub(super) fn skills(s: &mut Session, result: &Value) {
    s.offered.said.commands = lico_offered::commands_of_codex(&s.offered.models, lico_offered::skills_of_codex(result));
}

/// The program answered the opening of the conversation: the model and the effort it is on, when it says so.
pub(super) fn opened(s: &mut Session, result: &Value) {
    let word = |key: &str| result.get(key).and_then(Value::as_str);
    if let Some(model) = word("model").filter(|m| !m.is_empty() && m.len() <= 60 && s.settings.model.is_none()) {
        s.model = Some(super::sanitize(model)); // only when the provider says so; a chosen model is what the next turn carries
    } else if s.settings.model.is_some() {
        s.model = s.settings.model.clone();
    }
    s.offered.effort = word("reasoningEffort").filter(|e| crate::settings_record::valid_effort(e)).map(str::to_string);
}

/// The effort of a session whose person chose none: the conversation's own, or the one of the model when the conversation says none or one that this model does not take.
fn in_use(s: &mut Session) {
    let model = s.offered.models.iter().find(|m| Some(&m.id) == s.model.as_ref());
    if s.offered.effort.as_ref().map_or(true, |e| model.is_some_and(|m| !m.efforts.contains(e))) {
        s.offered.effort = s.offered.said.default_of(s.model.as_deref());
    }
}

/// What the person chose for the model and the effort (`ipc/choices.rs`): every turn the host starts carries it, the first of a message and the one that replaces a steer the program refused.
/// With a chosen model the effort is always said: the program keeps the one of an earlier turn, which may be one that the person took back or that the model does not take.
pub(super) fn chosen(s: &Session) -> (Option<String>, Option<String>) {
    let model = s.settings.model.clone();
    let shown = s.offered.effort.clone().filter(|_| model.is_some());
    (model, s.settings.effort.clone().or(shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_turn_says_the_effort_that_is_shown_when_the_person_chose_a_model() {
        let mut s = Session::new("s7a7a7a7a".into(), false, &std::env::temp_dir(), 500, 20);
        opened(&mut s, &json!({"model": "own", "reasoningEffort": "ultra"}));
        assert_eq!(chosen(&s), (None, None), "nothing was chosen: the program goes by its own settings");
        s.settings.model = Some("small".into());
        opened(&mut s, &json!({"model": "own", "reasoningEffort": "ultra"}));
        let entry = |id: &str, efforts: &[&str]| json!({"id": id, "model": id, "displayName": id, "hidden": false, "defaultReasoningEffort": "low", "supportedReasoningEfforts": efforts.iter().map(|e| json!({"reasoningEffort": e})).collect::<Vec<_>>()});
        models(&mut s, &json!({"data": [entry("own", &["low", "ultra"]), entry("small", &["low", "medium"])]}));
        assert_eq!(chosen(&s), (Some("small".into()), Some("low".into())), "the conversation was on one that this model does not take");
        s.settings.effort = Some("medium".into());
        assert_eq!(chosen(&s).1.as_deref(), Some("medium"));
    }
}
