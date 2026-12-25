//! The two roles of agy's Orchestrator (`M31-P07`): the planner and the executor. The program has no option of its protocol for them; it reads them from the settings
//! file of the home it runs in (`orchestrator.planner`, `orchestrator.executor`: a label or an id of a model, nothing or an empty text for the role's own default).
//! This file is the pure part: what the settings text says, what a role may be set to, and the settings text with a role changed and every other key kept.

use serde_json::{Map, Value};

use crate::{clean, id_ok, Model, DEFAULT};

/// The settings file of the program, under the home it runs in.
pub const FILE: &str = ".gemini/antigravity-cli/settings.json";
/// A settings file larger than this is not read and not written over.
pub const MAX_FILE: u64 = 1 << 20;
const KEY: &str = "orchestrator";

/// An Orchestrator is not a role of an Orchestrator.
fn orchestrator(id: &str) -> bool {
    id.contains(KEY)
}

/// What a role may be set to, as the program's own ids: every model that is not an Orchestrator, with each of its levels (`<model>-<level>`), or alone when it has none.
pub fn values(models: &[Model]) -> Vec<String> {
    let mut out = Vec::new();
    for model in models.iter().filter(|m| !orchestrator(&m.id)) {
        if model.efforts.is_empty() {
            out.push(model.id.clone());
        }
        out.extend(model.efforts.iter().map(|level| format!("{}-{level}", model.id)));
    }
    out.retain(|value| id_ok(value)); // what cannot be asked for is not listed
    out
}

/// A request for a role: `default` (the role's own default) or one of `values`. `bad_request` for a wrong shape, `option_unavailable` for what is not offered.
pub fn check(models: &[Model], role: Option<&str>) -> Result<(), &'static str> {
    match role {
        None => Ok(()),
        Some(r) if !id_ok(r) => Err("bad_request"),
        Some(r) if r == DEFAULT || values(models).iter().any(|v| v == r) => Ok(()),
        Some(_) => Err("option_unavailable"),
    }
}

/// The planner and the executor a settings text names, cleaned to show (the program itself writes a label such as `Gemini Neon (High)`); None for a role that is not
/// named, and for a text that is not the settings of the program.
pub fn read(text: &str) -> (Option<String>, Option<String>) {
    let settings: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let role = |name: &str| settings.get(KEY).and_then(|o| o.get(name)).and_then(Value::as_str).map(clean).filter(|v| !v.is_empty());
    (role("planner"), role("executor"))
}

/// The settings text with the roles changed: a role that is asked for is set, `default` takes its key away, a role that is not asked for and every other key stay as
/// they are. An empty text is a file that is not there yet. `option_unavailable` for a text that is not an object of settings: it is not written over.
pub fn merged(text: &str, planner: Option<&str>, executor: Option<&str>) -> Result<String, &'static str> {
    let mut settings: Map<String, Value> = match text.trim() {
        "" => Map::new(),
        some => serde_json::from_str(some).map_err(|_| "option_unavailable")?,
    };
    let mut roles = match settings.remove(KEY) {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(found)) => found,
        Some(_) => return Err("option_unavailable"),
    };
    for (name, role) in [("planner", planner), ("executor", executor)] {
        match role {
            None => {}
            Some(DEFAULT) => drop(roles.remove(name)),
            Some(value) => drop(roles.insert(name.to_string(), Value::String(value.to_string()))),
        }
    }
    if !roles.is_empty() {
        settings.insert(KEY.to_string(), Value::Object(roles));
    }
    let mut out = serde_json::to_string_pretty(&Value::Object(settings)).map_err(|_| "option_unavailable")?;
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, efforts: &[&str]) -> Model {
        Model { id: id.to_string(), name: id.to_string(), efforts: efforts.iter().map(|e| e.to_string()).collect() }
    }

    #[test]
    fn a_role_is_one_of_the_models_that_is_no_orchestrator_and_a_change_keeps_every_other_key_of_the_settings() {
        let models = [model("gemini-4-neon", &["low", "high"]), model("gemini-pro-orchestrator-neon", &[]), model("gpt-sim-fixed", &[])];
        assert_eq!(values(&models), ["gemini-4-neon-low", "gemini-4-neon-high", "gpt-sim-fixed"]);
        assert_eq!((check(&models, None), check(&models, Some("default")), check(&models, Some("gemini-4-neon-high"))), (Ok(()), Ok(()), Ok(())));
        assert_eq!((check(&models, Some("gemini-pro-orchestrator-neon")), check(&models, Some("gemini-4-neon")), check(&models, Some("a b"))), (Err("option_unavailable"), Err("option_unavailable"), Err("bad_request")));

        let before = r#"{"model": "Orchestrator (Neon)", "orchestrator": {"planner": "Gemini Neon (High)", "executor": "Gemini\u0007 Helium (High)", "kept": 1}, "theme": {"name": "dark"}}"#;
        assert_eq!(read(before), (Some("Gemini Neon (High)".to_string()), Some("Gemini Helium (High)".to_string())), "what the program wrote, cleaned to show");
        let after: Value = serde_json::from_str(&merged(before, Some("gemini-4-neon-low"), None).unwrap()).unwrap();
        assert_eq!(after, serde_json::json!({"model": "Orchestrator (Neon)", "orchestrator": {"planner": "gemini-4-neon-low", "executor": "Gemini\u{7} Helium (High)", "kept": 1}, "theme": {"name": "dark"}}));
        let cleared = merged(r#"{"orchestrator": {"planner": "a", "executor": "b"}, "x": 1}"#, Some("default"), Some("default")).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&cleared).unwrap(), serde_json::json!({"x": 1}), "the default takes the key away, and an empty entry with it");
        assert_eq!(read(&merged("", None, Some("gpt-sim-fixed")).unwrap()), (None, Some("gpt-sim-fixed".to_string())), "a file that is not there yet");
        for not_settings in ["[1]", "{broken", r#"{"orchestrator": "text"}"#] {
            assert_eq!(merged(not_settings, Some("default"), None), Err("option_unavailable"), "{not_settings}: not written over");
        }
        assert_eq!(read("{broken"), (None, None));
    }
}
