//! The contract of `lico-offered`, through the public names only: the rule of an id, one list of each program in the shape the program answers in, the check of a choice, the
//! switches of agy and the waiters with a second thread as the reader of the program. The rules of a level, of a name and of the sorting, and every odd shape, are in `src/tests.rs`.

use lico_offered::*;
use serde_json::{json, Value};
use std::time::Duration;

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| w.to_string()).collect()
}

fn model(id: &str, efforts: &[&str]) -> Model {
    Model { id: id.into(), name: id.into(), efforts: words(efforts) }
}

/// What `agy` answers to `session/new`: two families with levels, one that is itself an id, and what it runs on now.
fn agy_new() -> Value {
    json!({
        "models": {"currentModelId": "neon-high", "availableModels": [
            {"modelId": "neon-low"}, {"modelId": "neon-high"}, {"modelId": "neon-xhigh"}, {"modelId": "carbon-medium"}, {"modelId": "fixed"}]},
        "configOptions": [
            {"id": "model", "currentValue": "neon", "options": [{"value": "neon", "name": "Neon"}, {"value": "carbon", "name": "Carbon"}, {"value": "fixed", "name": "Fixed"}]},
            {"id": "thought_level", "currentValue": "high", "options": [{"value": "low"}, {"value": "high"}, {"value": "xhigh"}]}]
    })
}

#[test]
fn an_id_is_a_model_name_of_the_rule_and_nothing_else() {
    for good in ["opus", "gpt-6.1_sol", "0", &"a".repeat(60)] {
        assert!(id_ok(good), "{good}");
    }
    for bad in ["", "-x", ".x", "a b", "a/b", "opus[1m]", "naïve", &"a".repeat(61)] {
        assert!(!id_ok(bad), "{bad:?}");
    }
}

#[test]
fn claude_is_offered_from_its_help_and_from_its_own_answer_with_default_first() {
    let from_help = from_claude(&words(&["opus", "sonnet"]), &words(&["low", "high", "max", "turbo"]));
    let live = ["low", "high", "max"];
    assert_eq!(from_help, vec![model("default", &live), model("opus", &live), model("sonnet", &live)], "only the live levels: `turbo` is not one");

    let list = json!({"models": [{"value": "haiku", "displayName": "Haiku", "supportedEffortLevels": ["high", "low"]}]});
    let said = from_claude_init(&list);
    assert_eq!(said, vec![model("default", &["low", "high"]), Model { id: "haiku".into(), name: "Haiku".into(), efforts: words(&["low", "high"]) }], "default is first even when the program does not name it");
    let reply = json!({"subtype": "success", "request_id": "t1", "response": list});
    assert_eq!(from_claude_reply(&reply, "t1"), said);
    assert!(from_claude_reply(&reply, "t2").is_empty(), "the answer to another question");
}

#[test]
fn codex_is_offered_without_its_hidden_models_and_with_the_efforts_sorted() {
    let answer = json!({"data": [
        {"model": "sol", "displayName": "Sol", "supportedReasoningEfforts": [{"reasoningEffort": "high"}, {"reasoningEffort": "low"}]},
        {"model": "quiet", "hidden": true},
        {"id": "luna"}]});
    assert_eq!(from_codex(&answer), vec![Model { id: "sol".into(), name: "Sol".into(), efforts: words(&["low", "high"]) }, model("luna", &[])]);
    assert!(from_codex(&json!({"data": "nope"})).is_empty());
}

#[test]
fn agy_is_offered_by_families_and_a_switch_moves_what_it_runs_on() {
    let mut offered = from_agy(&agy_new());
    assert!(offered.ready);
    assert_eq!(offered.models.iter().map(|m| (m.id.as_str(), m.efforts.len())).collect::<Vec<_>>(), [("neon", 3), ("carbon", 1), ("fixed", 0)]);
    assert_eq!((offered.model.as_deref(), offered.effort.as_deref()), (Some("neon"), Some("high")));
    assert_eq!(agy_model_id(&offered).as_deref(), Some("neon-high"));
    assert_eq!(union(&offered.models), ["low", "medium", "high", "xhigh"]);
    assert_eq!(union(&[]), Vec::<String>::new());

    // the program answers a switch of the effort with its options: the level is what it names
    let answered = json!({"configOptions": [{"id": "model", "currentValue": "neon"}, {"id": "thought_level", "currentValue": "xhigh"}]});
    agy_switched(&mut offered, "effort", "xhigh", &answered);
    assert_eq!(agy_model_id(&offered).as_deref(), Some("neon-xhigh"));
    // a switch to a family with one fixed level leaves no level to choose
    let fixed = json!({"configOptions": [{"id": "model", "currentValue": "fixed"}]});
    agy_switched(&mut offered, "model", "fixed", &fixed);
    assert_eq!((offered.model.as_deref(), offered.effort.as_deref()), (Some("fixed"), None));
    assert_eq!(agy_model_id(&offered).as_deref(), Some("fixed"));
    // an answer with no options is taken at its word for what was asked
    agy_switched(&mut offered, "model", "carbon", &json!({}));
    assert_eq!(offered.model.as_deref(), Some("carbon"));

    assert_eq!(from_agy(&json!({"configOptions": []})), Offered::default(), "no model option: nothing offered");
}

#[test]
fn a_list_has_no_repeat_a_cap_and_no_id_that_breaks_the_rule() {
    let aliases: Vec<String> = (0..100).map(|n| format!("m{n}")).chain(["m1".to_string(), "bad id".to_string()]).collect();
    let models = from_claude(&aliases, &[]);
    assert_eq!(models.len(), MAX_MODELS);
    assert_eq!(models[0].id, DEFAULT);
    let ids: std::collections::HashSet<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids.len(), models.len(), "no repeat");
    assert!(models.iter().all(|m| id_ok(&m.id)));
}

#[test]
fn a_model_has_at_most_eight_efforts_whatever_the_program_lists() {
    let levels: Vec<String> = ["none", "minimal", "low", "medium", "high", "xhigh", "max", "extra", "more", "beyond"].iter().map(|l| l.to_string()).collect();
    let efforts: Vec<Value> = levels.iter().map(|l| json!({"reasoningEffort": l})).collect();
    let models = from_codex(&json!({"data": [{"model": "wide", "supportedReasoningEfforts": efforts}]}));
    assert_eq!(models[0].efforts, levels[..8], "the known levels in the order of their strength, then the others as they came; ten were listed, eight are kept");
    assert_eq!(union(&[Model { id: "wide".into(), name: "wide".into(), efforts: levels }]).len(), 8);
}

#[test]
fn a_choice_is_checked_before_anything_is_sent() {
    let models = vec![model("sol", &["low", "high"]), model("luna", &["medium"]), model("plain", &[])];
    assert_eq!(check(false, &models, Some("sol"), Some("luna"), None), Ok(()));
    assert_eq!(check(false, &models, Some("sol"), None, Some("high")), Ok(()), "the effort of the current model");
    assert_eq!(check(false, &models, Some("sol"), Some("luna"), Some("high")), Err("option_unavailable"), "the effort is for the new model");
    assert_eq!(check(false, &models, Some("plain"), None, Some("low")), Err("option_unavailable"), "a model with no efforts takes none");
    assert_eq!(check(false, &models, None, Some("ghost"), None), Err("option_unavailable"), "right shape, not offered");
    assert_eq!(check(true, &models, None, Some("ghost"), None), Ok(()), "Claude knows more models than its list says");
    assert_eq!(check(false, &models, None, None, None), Err("bad_request"), "no choice");
    assert_eq!(check(false, &models, None, Some("a b"), None), Err("bad_request"));
    assert_eq!(check(false, &models, Some("sol"), None, Some("High")), Err("bad_request"));
    assert_eq!(check(false, &models, None, None, Some("medium")), Ok(()), "no model known: any level a model offers");
    assert_eq!(check(false, &models, None, None, Some("xhigh")), Err("option_unavailable"));
    // Claude with no model of the list known: the levels of the program's own choice (the first of its list), not the levels of every model
    let claude = vec![model("default", &["low", "high"]), model("haiku", &["medium"])];
    assert_eq!(check(true, &claude, Some("opus[1m]"), None, Some("high")), Ok(()));
    assert_eq!(check(true, &claude, Some("opus[1m]"), None, Some("medium")), Err("option_unavailable"), "`medium` is a level of haiku, not of the program's own choice");
    assert_eq!(check(false, &claude, None, None, Some("medium")), Ok(()), "the others: any level a model offers");
}

#[test]
fn an_answer_reaches_the_reader_that_waits_once_and_the_words_of_a_refusal_are_cleaned() {
    let (token, rx) = waiter();
    assert!(token.starts_with(TOKEN));
    assert!(waiting(&token));
    let reader = {
        let token = token.clone();
        std::thread::spawn(move || answer(&token, Ok(json!({"configOptions": []}))))
    };
    assert_eq!(wait_for(&token, &rx, Duration::from_secs(5)), Ok(json!({"configOptions": []})));
    assert!(reader.join().unwrap(), "the answer found its waiter");
    assert!(!waiting(&token) && !answer(&token, Ok(json!({}))), "a second answer finds nobody");

    let (refused, rx) = waiter();
    answer(&refused, Err("Unknown model:\u{202e} x\n\x1b[2J".to_string()));
    assert_eq!(wait(&refused, &rx), Err("Unknown model: x2J".to_string()));
}

#[test]
fn the_first_answer_stands_and_the_place_is_taken_at_once() {
    let (token, rx) = waiter();
    assert!(answer(&token, Ok(json!(1))));
    assert!(!waiting(&token), "the place is taken at the first answer");
    assert!(!answer(&token, Ok(json!(2))), "a second answer finds nobody and does not replace the first");
    assert_eq!(wait(&token, &rx), Ok(json!(1)));
}

#[test]
fn a_token_is_the_word_the_readers_of_the_programs_know_and_a_number() {
    assert_eq!(TOKEN, "lico-opt-", "the reader of a program tells the answers it waits for by this start (the host's tests of Claude and agy carry it)");
    let (token, _rx) = waiter();
    assert!(token[TOKEN.len()..].parse::<u64>().is_ok(), "{token}");
    forget(&token);
}

#[test]
fn a_request_that_got_no_answer_or_was_never_sent_leaves_no_waiter_behind() {
    let (late, rx) = waiter();
    assert_eq!(wait_for(&late, &rx, Duration::from_millis(30)), Err("the program did not answer".to_string()));
    assert!(!waiting(&late) && !answer(&late, Ok(json!({}))), "a late answer finds nobody");

    let (unsent, _rx) = waiter();
    assert!(waiting(&unsent));
    forget(&unsent);
    assert!(!waiting(&unsent) && !answer(&unsent, Ok(json!({}))));

    let tokens: Vec<String> = (0..20).map(|_| waiter().0).collect();
    let distinct: std::collections::HashSet<&String> = tokens.iter().collect();
    assert_eq!(distinct.len(), tokens.len(), "tokens are not repeated");
    tokens.iter().for_each(|t| forget(t));
}
