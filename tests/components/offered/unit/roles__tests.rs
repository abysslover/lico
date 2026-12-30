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
