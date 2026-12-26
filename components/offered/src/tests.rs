use super::*;
use serde_json::json;
use std::time::Duration;

fn model(id: &str, efforts: &[&str]) -> Model {
    Model { id: id.into(), name: id.into(), efforts: efforts.iter().map(|e| e.to_string()).collect() }
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| w.to_string()).collect()
}

/// What `agy 1.5.18` answered to `session/new` (a private empty home, no sign-in): the families, the available ids and the two options in use.
fn agy_result() -> Value {
    json!({
        "sessionId": "s1",
        "models": {"currentModelId": "gemini-4-neon-high", "availableModels": [
            {"modelId": "gemini-4-neon-high"}, {"modelId": "gemini-4-neon-xhigh"}, {"modelId": "gemini-4-neon-medium"}, {"modelId": "gemini-4-neon-low"},
            {"modelId": "gemini-4-carbon-medium"}, {"modelId": "gemini-4-carbon-high"}, {"modelId": "gemini-4-carbon-low"},
            {"modelId": "gemini-pro-orchestrator"}, {"modelId": "gpt-oss-120b-medium"}]},
        "configOptions": [
            {"id": "model", "type": "select", "currentValue": "gemini-4-neon", "options": [
                {"value": "gemini-4-neon", "name": "Gemini 4 Neon"}, {"value": "gemini-4-carbon", "name": "Gemini 4 Carbon"},
                {"value": "gemini-pro-orchestrator", "name": "Orchestrator (Carbon)"}, {"value": "gpt-oss-120b-medium", "name": "GPT-OSS 120B (Medium)"}]},
            {"id": "thought_level", "type": "select", "currentValue": "high", "options": [{"value": "low"}, {"value": "medium"}, {"value": "high"}, {"value": "xhigh"}]},
            {"id": "mode", "type": "select", "currentValue": "default", "options": [{"value": "default"}]}]
    })
}

#[test]
fn a_level_is_lower_case_letters_only_and_short() {
    assert!(level_ok("xhigh") && level_ok("max"));
    for bad in ["", "High", "x-high", "x1", "abcdefghijklmnopq", "low "] {
        assert!(!level_ok(bad), "{bad:?}");
    }
}

#[test]
fn a_name_keeps_letters_digits_and_a_few_marks_and_has_a_cap() {
    assert_eq!(clean("GPT-OSS 120B (Medium)"), "GPT-OSS 120B (Medium)");
    assert_eq!(clean("  Opus\u{202e} 5.5\u{200b}\n\x1b[31m  "), "Opus 5.531m", "controls, a bidi mark, a zero-width space and the escape are dropped (the letters that follow it stay)");
    assert_eq!(clean(&"a".repeat(200)).chars().count(), MAX_TEXT);
    assert_eq!(clean("<b>&\"x\"</b>"), "bx/b", "markup characters are not shown (a slash is a mark that stays)");
}

#[test]
fn levels_are_sorted_by_strength_the_unknown_follow_and_a_repeat_goes() {
    assert_eq!(sorted(words(&["high", "low", "max", "medium", "high"])), words(&["low", "medium", "high", "max"]));
    assert_eq!(sorted(words(&["zeta", "low", "alpha", "xhigh"])), words(&["low", "xhigh", "zeta", "alpha"]), "unknown words keep their order, after the known");
    assert_eq!(sorted(words(&["High", "x-y", "", "low"])), words(&["low"]), "a word of a wrong shape is dropped");
    let many: Vec<String> = (b'a'..=b'z').map(|c| (c as char).to_string()).collect();
    assert_eq!(sorted(many).len(), MAX_EFFORTS);
}

#[test]
fn claude_offers_default_and_the_aliases_each_with_the_live_levels_only() {
    let models = from_claude(&words(&["fable", "opus", "sonnet", "sonnet", "-x", "a b"]), &words(&["low", "medium", "high", "xhigh", "max"]));
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["default", "fable", "opus", "sonnet"], "default first; a repeat and names of a wrong shape are left out");
    assert!(models.iter().all(|m| m.efforts == words(&["low", "medium", "high", "xhigh", "max"])));
}

#[test]
fn claude_with_no_aliases_in_its_help_still_offers_default() {
    let models = from_claude(&[], &words(&["low", "high"]));
    assert_eq!(models, vec![model("default", &["low", "high"])]);
    assert_eq!(from_claude(&words(&["opus"]), &[])[1].efforts, Vec::<String>::new(), "no level in the help: none to choose");
}

#[test]
fn codex_models_that_are_not_hidden_with_the_efforts_each_one_says_it_takes() {
    let answer = json!({"data": [
        {"id": "gpt-6-sol", "model": "gpt-6-sol", "displayName": "GPT-6-Sol", "hidden": false,
         "supportedReasoningEfforts": [{"reasoningEffort": "high"}, {"reasoningEffort": "low"}, {"reasoningEffort": "medium"}]},
        {"id": "secret", "model": "secret", "displayName": "Secret", "hidden": true, "supportedReasoningEfforts": []},
        {"id": "gpt-6-luna", "displayName": "GPT-6-Luna"},
        {"id": "gpt-6-sol", "model": "gpt-6-sol", "displayName": "again", "supportedReasoningEfforts": []}]});
    let models = from_codex(&answer);
    assert_eq!(models.len(), 2, "the hidden one and the repeat are left out");
    assert_eq!(models[0], Model { id: "gpt-6-sol".into(), name: "GPT-6-Sol".into(), efforts: words(&["low", "medium", "high"]) });
    assert_eq!(models[1], Model { id: "gpt-6-luna".into(), name: "GPT-6-Luna".into(), efforts: vec![] }, "the id is the model; no efforts said: none to choose");
}

#[test]
fn codex_a_bad_id_is_dropped_a_missing_name_is_the_id_and_the_list_has_a_cap() {
    let mut data = vec![json!({"model": "-flag", "displayName": "x"}), json!({"model": "has space", "displayName": "x"}), json!({"model": "plain"})];
    data.extend((0..100).map(|n| json!({"model": format!("m{n}"), "displayName": format!("Model {n}")})));
    let models = from_codex(&json!({"data": data}));
    assert_eq!(models.len(), MAX_MODELS);
    assert_eq!((models[0].id.as_str(), models[0].name.as_str()), ("plain", "plain"));
    assert_eq!(from_codex(&json!({"data": "nope"})), vec![]);
    assert_eq!(from_codex(&json!(null)), vec![]);
}

#[test]
fn agy_families_take_their_levels_from_the_ids_the_program_lists() {
    let offered = from_agy(&agy_result());
    assert!(offered.ready);
    let by_id = |id: &str| offered.models.iter().find(|m| m.id == id).unwrap();
    assert_eq!(by_id("gemini-4-neon").efforts, words(&["low", "medium", "high", "xhigh"]));
    assert_eq!(by_id("gemini-4-carbon").efforts, words(&["low", "medium", "high"]), "no xhigh for Carbon: the program refuses it");
    assert_eq!(by_id("gemini-pro-orchestrator").efforts, Vec::<String>::new(), "a family that is itself an id has none to choose");
    assert_eq!(by_id("gpt-oss-120b-medium").efforts, Vec::<String>::new());
    assert_eq!(by_id("gemini-4-neon").name, "Gemini 4 Neon");
}

#[test]
fn agy_says_what_it_runs_on_and_a_missing_thought_level_is_no_effort() {
    let offered = from_agy(&agy_result());
    assert_eq!((offered.model.as_deref(), offered.effort.as_deref()), (Some("gemini-4-neon"), Some("high")));
    let mut fixed = agy_result();
    fixed["configOptions"] = json!([
        {"id": "model", "currentValue": "gpt-oss-120b-medium", "options": [{"value": "gpt-oss-120b-medium", "name": "GPT-OSS"}]},
        {"id": "mode", "currentValue": "default", "options": []}]);
    let after = from_agy(&fixed);
    assert_eq!((after.model.as_deref(), after.effort), (Some("gpt-oss-120b-medium"), None), "the program drops the option for a model with a fixed level");
}

#[test]
fn agy_with_no_model_option_or_a_bad_answer_offers_nothing() {
    for result in [json!({}), json!({"configOptions": []}), json!({"configOptions": "x"}), json!(null), json!({"configOptions": [{"id": "model", "options": []}]})] {
        assert_eq!(from_agy(&result), Offered::default(), "{result}");
    }
    let mut odd = agy_result();
    odd["configOptions"][0]["currentValue"] = json!("not a valid id!");
    assert_eq!(from_agy(&odd).model, None, "a current value of a wrong shape is not kept");
}

#[test]
fn a_choice_needs_at_least_one_part_and_a_right_shape() {
    let models = [model("a", &["low"])];
    assert_eq!(check(false, &models, None, None, None), Err("bad_request"));
    assert_eq!(check(false, &models, None, Some("-x"), None), Err("bad_request"));
    assert_eq!(check(false, &models, None, None, Some("Low")), Err("bad_request"));
    assert_eq!(check(false, &models, None, Some("a"), Some("low")), Ok(()));
}

#[test]
fn a_model_that_is_not_in_the_list_is_not_offered_except_for_claude() {
    let models = [model("a", &["low"])];
    assert_eq!(check(false, &models, None, Some("zzz"), None), Err("option_unavailable"));
    assert_eq!(check(true, &models, None, Some("claude-opus-5-5"), None), Ok(()), "claude says for itself what it knows");
}

#[test]
fn an_effort_is_checked_against_the_model_it_is_for() {
    let models = [model("neon", &["low", "medium", "high", "xhigh"]), model("carbon", &["low", "medium", "high"]), model("fixed", &[])];
    assert_eq!(check(false, &models, Some("neon"), None, Some("xhigh")), Ok(()), "the current model takes it");
    assert_eq!(check(false, &models, Some("carbon"), None, Some("xhigh")), Err("option_unavailable"), "the current model does not");
    assert_eq!(check(false, &models, Some("neon"), Some("carbon"), Some("xhigh")), Err("option_unavailable"), "the new model is the one that counts");
    assert_eq!(check(false, &models, Some("carbon"), Some("neon"), Some("xhigh")), Ok(()));
    assert_eq!(check(false, &models, Some("neon"), Some("fixed"), Some("low")), Err("option_unavailable"), "a fixed model has no level");
}

#[test]
fn with_no_current_model_an_effort_may_be_any_level_a_model_offers() {
    let models = [model("carbon", &["low", "medium"]), model("neon", &["high"])];
    assert_eq!(check(false, &models, None, None, Some("high")), Ok(()));
    assert_eq!(check(false, &models, None, None, Some("max")), Err("option_unavailable"));
}

#[test]
fn claude_takes_the_live_levels_of_its_help_max_with_them() {
    let models = from_claude(&words(&["opus"]), &words(&["low", "medium", "high", "xhigh", "max"]));
    assert_eq!(check(true, &models, None, None, Some("xhigh")), Ok(()));
    assert_eq!(check(true, &models, Some("opus"), None, Some("max")), Ok(()), "a running program takes it (measured with 2.1.358)");
    assert_eq!(check(true, &models, Some("opus"), None, Some("ultra")), Err("option_unavailable"), "a level of another program");
    assert_eq!(check(true, &models, Some("not-listed"), None, Some("low")), Ok(()), "an alias the list lacks still takes the live levels");
    assert_eq!(check(true, &[], None, None, Some("low")), Err("option_unavailable"), "a help that names no level offers none");
}

#[test]
fn an_answer_reaches_the_one_that_waits_for_its_token() {
    let (token, rx) = waiter();
    assert!(token.starts_with(TOKEN));
    assert!(answer(&token, Ok(json!({"model": "x"}))));
    assert_eq!(wait_for(&token, &rx, Duration::from_secs(2)), Ok(json!({"model": "x"})));
    assert!(!answer(&token, Ok(json!({}))), "one answer, one waiter");
}

#[test]
fn the_words_of_a_refusal_are_cleaned_before_they_arrive() {
    let (token, rx) = waiter();
    answer(&token, Err("Unknown model ID:\u{202e} x\n\x1b[2J".to_string()));
    assert_eq!(wait_for(&token, &rx, Duration::from_secs(2)), Err("Unknown model ID: x2J".to_string()));
}

#[test]
fn a_waiter_that_gets_no_answer_is_forgotten_and_a_late_answer_finds_nobody() {
    let (token, rx) = waiter();
    assert_eq!(wait_for(&token, &rx, Duration::from_millis(30)), Err("the program did not answer".to_string()));
    assert!(!answer(&token, Ok(json!({}))), "late: nobody waits");
}

#[test]
fn tokens_are_not_repeated() {
    let (a, _ra) = waiter();
    let (b, _rb) = waiter();
    assert_ne!(a, b);
    answer(&a, Ok(json!(null)));
    answer(&b, Ok(json!(null)));
}

#[test]
fn the_aliases_of_claude_stop_at_the_most_models_a_list_may_have() {
    let many: Vec<String> = (0..100).map(|n| format!("m{n}")).collect();
    let models = from_claude(&many, &[]);
    assert_eq!(models.len(), MAX_MODELS);
    assert_eq!((models[0].id.as_str(), models.last().unwrap().id.as_str()), (DEFAULT, format!("m{}", MAX_MODELS - 2).as_str()), "`default` first, then the aliases in the order of the help");
}

#[test]
fn what_agy_runs_on_is_read_from_its_options_and_a_value_of_a_wrong_shape_is_not_taken() {
    let options = |level: &str| vec![json!({"id": "model", "currentValue": "neon"}), json!({"id": "thought_level", "currentValue": level})];
    assert_eq!(agy_now(&options("high")), (Some("neon".to_string()), Some("high".to_string())));
    for bad in ["High", "high!", "", "a-b", "0", "averyveryverylonglevelname"] {
        assert_eq!(agy_now(&options(bad)).1, None, "{bad:?}");
    }
    assert_eq!(agy_now(&[json!({"id": "model", "currentValue": "bad name!"})]), (None, None));
}

#[test]
fn a_token_whose_request_could_not_be_sent_is_forgotten_and_one_that_was_sent_is_still_answered() {
    let (token, _rx) = waiter();
    forget(&token);
    assert!(!answer(&token, Ok(json!({}))), "nobody waits for a request that was never sent");
    let (kept, rx) = waiter();
    assert!(answer(&kept, Ok(json!(1))));
    assert_eq!(wait(&kept, &rx), Ok(json!(1)));
}

fn agy_answer(model: &str, level: Option<&str>) -> Value {
    let mut options = vec![json!({"id": "model", "currentValue": model})];
    if let Some(level) = level {
        options.push(json!({"id": "thought_level", "currentValue": level}));
    }
    json!({"configOptions": options})
}

fn agy_on(family: &str, level: &str) -> Offered {
    let models = vec![model("neon", &["low", "high"]), model("carbon", &["low", "medium", "high"]), model("fixed", &[])];
    Offered { ready: true, models, model: Some(family.into()), effort: Some(level.into()), ..Offered::default() }
}

#[test]
fn a_model_switch_of_agy_takes_the_family_and_the_level_the_program_names_and_a_fixed_level_leaves_none() {
    let mut now = agy_on("neon", "high");
    agy_switched(&mut now, "model", "carbon", &agy_answer("carbon", Some("medium")));
    assert_eq!((now.model.as_deref(), now.effort.as_deref()), (Some("carbon"), Some("medium")));
    agy_switched(&mut now, "model", "fixed", &agy_answer("fixed", None));
    assert_eq!((now.model.as_deref(), now.effort.as_deref()), (Some("fixed"), None), "a family with one fixed level has none to choose");
    agy_switched(&mut now, "model", "x", &agy_answer("bad name!", Some("low")));
    assert_eq!(now.model.as_deref(), Some("fixed"), "a family of a wrong shape is not taken");
}

#[test]
fn an_effort_switch_of_agy_takes_the_level_and_leaves_the_family() {
    let mut now = agy_on("neon", "high");
    agy_switched(&mut now, "effort", "low", &agy_answer("neon", Some("low")));
    assert_eq!((now.model.as_deref(), now.effort.as_deref()), (Some("neon"), Some("low")));
    agy_switched(&mut now, "effort", "low", &agy_answer("other", Some("low")));
    assert_eq!(now.model.as_deref(), Some("neon"), "the family is the model switch's");
}

#[test]
fn an_answer_with_no_options_is_taken_at_its_word_and_says_nothing_of_the_level() {
    let mut now = agy_on("neon", "high");
    agy_switched(&mut now, "model", "carbon", &json!({}));
    assert_eq!((now.model.as_deref(), now.effort.as_deref()), (Some("carbon"), None), "the level of the new family is not known");
    agy_switched(&mut now, "effort", "low", &json!({"configOptions": []}));
    assert_eq!((now.model.as_deref(), now.effort.as_deref()), (Some("carbon"), Some("low")));
}

#[test]
fn the_header_of_agy_names_the_family_and_its_level_as_the_program_does() {
    assert_eq!(agy_model_id(&agy_on("neon", "high")), Some("neon-high".to_string()));
    assert_eq!(agy_model_id(&agy_on("neon", "medium")), Some("neon".to_string()), "a level the family does not take is not joined to it");
    let mut now = agy_on("fixed", "high");
    assert_eq!(agy_model_id(&now), Some("fixed".to_string()), "a family with one fixed level is its own id");
    now.effort = None;
    assert_eq!(agy_model_id(&now), Some("fixed".to_string()));
    now.model = None;
    assert_eq!(agy_model_id(&now), None);
}

/// What `claude 2.1.332` answered to `initialize` (a private empty home, no sign-in): the models in the program's order, each with the levels it takes (the last two are made up for the checks).
fn claude_init() -> Value {
    let all = json!(["low", "medium", "high", "xhigh", "max"]);
    json!({"models": [
        {"value": "default", "displayName": "Default (recommended)", "supportsEffort": true, "supportedEffortLevels": all},
        {"value": "opus", "displayName": "Opus", "supportsEffort": true, "supportedEffortLevels": all},
        {"value": "fable", "displayName": "Fable", "supportsEffort": true, "supportedEffortLevels": all},
        {"value": "sonnet", "displayName": "Sonnet", "supportsEffort": true, "supportedEffortLevels": all},
        {"value": "haiku", "displayName": "Haiku", "supportsEffort": true, "supportedEffortLevels": all},
        {"value": "plain", "displayName": "Plain", "supportsEffort": false, "supportedEffortLevels": all},
        {"value": "opus[1m]", "displayName": "Opus (1M)", "supportsEffort": true, "supportedEffortLevels": all}]})
}

#[test]
fn claude_names_its_models_itself_and_haiku_is_among_them() {
    let models = from_claude_init(&claude_init());
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["default", "opus", "fable", "sonnet", "haiku", "plain"], "the program's order; an id that is not a model name of the rule (`[`) is left out");
    assert_eq!((models[4].id.as_str(), models[4].name.as_str()), ("haiku", "Haiku"));
    assert_eq!(models[0].name, "default", "the program's own choice keeps the word the window knows it by");
    assert_eq!(models[4].efforts, ["low", "medium", "high", "xhigh", "max"]);
    assert!(models[5].efforts.is_empty(), "a model that takes no effort has none to choose, whatever levels are listed for it");
}

#[test]
fn the_models_of_claude_are_cleaned_capped_and_never_empty_of_the_programs_own_choice() {
    assert!(from_claude_init(&json!({})).is_empty() && from_claude_init(&json!({"models": []})).is_empty() && from_claude_init(&json!({"models": "x"})).is_empty(), "no model named: no list, so that a caller can ask again");
    let no_default = from_claude_init(&json!({"models": [{"value": "haiku", "displayName": "Ha\u{7}iku <b>", "supportedEffortLevels": ["high", "max", "turbo", 7]}]}));
    assert_eq!(no_default.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["default", "haiku"], "the program's own choice is first even when the program does not list it");
    assert_eq!(no_default[1].name, "Haiku b", "a control character and the markup marks are not shown");
    assert_eq!(no_default[1].efforts, ["high", "max"], "only the levels the live setting carries");
    assert_eq!(no_default[0].efforts, ["high", "max"], "and the program's own choice takes what any model takes");
    let many: Vec<Value> = (0..100).map(|n| json!({"value": format!("m{n}"), "displayName": "m"})).chain(std::iter::once(json!({"value": "m1"}))).collect();
    assert_eq!(from_claude_init(&json!({"models": many})).len(), MAX_MODELS, "at most the cap with the program's own choice in it, a repeated id once");
    let with_default: Vec<Value> = std::iter::once(json!({"value": "default"})).chain((0..100).map(|n| json!({"value": format!("m{n}")}))).collect();
    let capped = from_claude_init(&json!({"models": with_default}));
    assert_eq!((capped.len(), capped[0].id.as_str(), capped[MAX_MODELS - 1].id.as_str()), (MAX_MODELS, "default", "m62"), "the cap is exact when the program names its own choice");
    let twice = from_claude_init(&json!({"models": [{"value": "opus", "displayName": "Opus"}, {"value": "opus", "displayName": "Other"}, {"value": "haiku"}]}));
    assert_eq!(twice.iter().map(|m| (m.id.as_str(), m.name.as_str())).collect::<Vec<_>>(), [("default", "default"), ("opus", "Opus"), ("haiku", "haiku")], "an id the program names twice is one model, the first");
}

#[test]
fn the_answer_of_claude_is_taken_only_when_it_is_a_success_to_the_question_that_was_asked() {
    let list = json!({"models": [{"value": "haiku", "displayName": "Haiku"}]});
    let good = json!({"subtype": "success", "request_id": "ticket", "response": list});
    assert_eq!(from_claude_reply(&good, "ticket").iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["default", "haiku"]);
    assert!(from_claude_reply(&good, "another").is_empty(), "the answer to another question is not this list");
    assert!(from_claude_reply(&json!({"subtype": "error", "request_id": "ticket", "response": list}), "ticket").is_empty(), "a refusal names no model");
    assert!(from_claude_reply(&json!({"subtype": "success", "request_id": "ticket"}), "ticket").is_empty(), "a success with nothing in it");
}

#[test]
fn the_commands_of_the_three_programs_become_one_list_that_is_cleaned_and_has_no_repeat() {
    let claude = commands_of_claude(&json!({"commands": [{"name": "compact", "description": "Free up\u{1b}[31m context", "argumentHint": "<optional words>"}, {"name": "compact"}, {"name": "bad name"}, {"name": "plug:in"}, 7]}));
    assert_eq!(claude.iter().map(|c| c.insert.as_str()).collect::<Vec<_>>(), ["/compact", "/plug:in"]);
    assert_eq!((claude[0].about.as_str(), claude[0].hint.as_str()), ("Free up31m context", "optional words"));
    let agy = commands_of_agy(&json!({"availableCommands": [{"name": "plan", "description": "Plan first.", "input": {"hint": "the task"}}]}));
    assert_eq!(agy, [Command { insert: "/plan".into(), about: "Plan first.".into(), hint: "the task".into() }]);
    let skill = |name: &str, on: bool| json!({"name": name, "description": "long", "enabled": on, "interface": {"shortDescription": "short"}});
    let codex = skills_of_codex(&json!({"data": [{"cwd": "/x", "skills": [skill("draw", true), skill("off", false)]}, {"cwd": "/y", "skills": [skill("draw", true), {"name": "plain", "description": "long"}]}]}));
    assert_eq!(codex.iter().map(|c| (c.insert.as_str(), c.about.as_str())).collect::<Vec<_>>(), [("$draw", "short"), ("$plain", "long")]);
    let many: Vec<Value> = (0..MAX_COMMANDS + 9).map(|n| json!({"name": format!("c{n}")})).collect();
    assert_eq!(commands_of_claude(&json!({"commands": many})).len(), MAX_COMMANDS);
    assert!(commands_of_claude(&Value::Null).is_empty() && commands_of_agy(&json!({})).is_empty() && skills_of_codex(&json!([])).is_empty());
}

#[test]
fn the_effort_in_use_and_the_switch_are_what_the_program_says() {
    let said = |applied: Value| settings_of_claude(&json!({"applied": applied}));
    assert_eq!(said(json!({"effort": "max", "ultracode": true, "ultracodeAvailable": true})), (Some("max".into()), Some(true)));
    assert_eq!(said(json!({"effort": "low", "ultracode": false, "ultracodeAvailable": true})), (Some("low".into()), Some(false)));
    assert_eq!(said(json!({"effort": null, "ultracode": false, "ultracodeAvailable": false})), (None, None), "a program that cannot turn it on does not offer it");
    assert_eq!(said(json!({"ultracode": false, "ultracodeRequested": true, "ultracodeAvailable": false})), (None, Some(true)), "asked for and not in effect: it can be taken back");
    assert_eq!(settings_of_claude(&Value::Null), (None, None));
    let said = Said { defaults: defaults_of_codex(&json!({"data": [{"model": "big", "defaultReasoningEffort": "low"}, {"model": "odd one", "defaultReasoningEffort": "low"}, {"model": "bare"}]})), ..Said::default() };
    assert_eq!((said.default_of(Some("big")), said.default_of(Some("bare")), said.default_of(None)), (Some("low".into()), None, None));
}

#[test]
fn the_last_choice_is_taken_for_a_new_conversation_when_the_program_did_not_say_what_it_has() {
    assert_eq!(check_new(&[], Some("big"), Some("ultra")), Ok(()));
    assert_eq!(check_new(&[], None, None), Ok(()));
    assert_eq!((check_new(&[], Some("-x"), None), check_new(&[], None, Some("High"))), (Err("bad_request"), Err("bad_request")));
    let models = [model("big", &["low", "high"])];
    assert_eq!((check_new(&models, Some("big"), Some("high")), check_new(&models, Some("gone"), None)), (Ok(()), Err("option_unavailable")));
}

#[test]
fn a_choice_that_waits_is_replaced_by_a_later_one_and_taken_away_by_the_one_the_session_has() {
    let models = [model("big", &["low", "high"]), model("small", &["low"])];
    let (big, low) = ("big".to_string(), "low".to_string());
    let now = (Some(&big), Some(&low));
    let mut w = Waits::default();
    assert!(w.is_empty() && w.entry().is_none());
    w.choose(now, &models, None, Some("high"));
    assert_eq!(w.entry(), Some(json!({"effort": "high"})));
    w.choose(now, &models, Some("small"), None);
    assert_eq!(w.entry(), Some(json!({"model": "small"})));
    w.choose(now, &models, None, Some("low"));
    assert_eq!(w.entry(), Some(json!({"model": "small", "effort": "low"})), "with another model the effort is said, also the one of now");
    assert_eq!(Waits::of_entry(&w.entry().unwrap()), w);
    let carried = w.clone();
    w.choose(now, &models, Some("big"), Some("low"));
    assert!(w.is_empty());
    w.choose(now, &models, None, Some("high"));
    w.done(&carried);
    assert_eq!(w.entry(), Some(json!({"effort": "high"})), "a choice made meanwhile stays");
}
