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
