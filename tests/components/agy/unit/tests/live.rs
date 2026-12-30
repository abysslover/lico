//! The model and the effort of a live session (M25-P14).

use super::*;

/// What `session/new` answers with the options (the shape the real program 1.5.18 gave without a sign-in).
fn opened_with_options() -> Value {
    json!({"sessionId": "sess-1",
        "models": {"currentModelId": "gemini-4-neon-high", "availableModels": [{"modelId": "gemini-4-neon-high"}, {"modelId": "gemini-4-neon-low"}, {"modelId": "gemini-4-carbon-low"}]},
        "configOptions": [
            {"id": "model", "currentValue": "gemini-4-neon", "options": [{"value": "gemini-4-neon", "name": "Neon"}, {"value": "gemini-4-carbon", "name": "Carbon"}]},
            {"id": "thought_level", "currentValue": "high", "options": [{"value": "low"}, {"value": "high"}]}]})
}

fn ready_with_options(conn: &mut Conn, now: Instant) -> Vec<Effect> {
    let (open, _) = after_initialize(conn, now, true, true);
    conn.agent(now, &reply(&open["id"], opened_with_options()), false)
}

fn chosen(effects: &[Effect]) -> Vec<(String, String, String, Result<Value, String>)> {
    effects.iter().filter_map(|e| if let Effect::Chosen { token, what, value, result } = e { Some((token.clone(), what.clone(), value.clone(), result.clone())) } else { None }).collect()
}

#[test]
fn what_the_program_offers_comes_out_when_the_conversation_opens_and_not_when_it_says_nothing() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    let effects = ready_with_options(&mut conn, now);
    let offers: Vec<&lico_offered::Offered> = effects.iter().filter_map(|e| if let Effect::Offer(o) = e { Some(o) } else { None }).collect();
    assert_eq!(offers.len(), 1);
    let ids: Vec<&str> = offers[0].models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!((ids, offers[0].model.as_deref(), offers[0].effort.as_deref()), (vec!["gemini-4-neon", "gemini-4-carbon"], Some("gemini-4-neon"), Some("high")));
    let mut bare = Conn::new("/w".into(), None, true);
    assert!(!ready(&mut bare, now).iter().any(|e| matches!(e, Effect::Offer(_))), "an answer with no options offers nothing");
}

#[test]
fn a_switch_is_one_set_config_option_request_and_its_answer_goes_to_the_call_that_asked() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    ready_with_options(&mut conn, now);
    let asked = conn.choose("lico-opt-1", "model", "gemini-4-carbon");
    let request = sent(&asked).remove(0);
    assert_eq!((method_of(&request), &request["params"]), ("session/set_config_option", &json!({"sessionId": "sess-1", "configId": "model", "value": "gemini-4-carbon"})));
    assert!(chosen(&asked).is_empty(), "nothing is said to the call before the program answers");
    let options = json!([{"id": "model", "currentValue": "gemini-4-carbon"}]);
    let done = conn.agent(now, &reply(&request["id"], json!({"configOptions": options})), false);
    assert_eq!(chosen(&done), [("lico-opt-1".to_string(), "model".to_string(), "gemini-4-carbon".to_string(), Ok(json!({"configOptions": options})))]);
    assert!(lines_of(&done).is_empty(), "the answer to a switch is not a line of the transcript");
    let level = sent(&conn.choose("lico-opt-2", "effort", "low")).remove(0);
    assert_eq!(level["params"]["configId"], "thought_level", "the effort is the program's thought level");
}

#[test]
fn a_refusal_of_the_program_reaches_the_call_in_its_own_words_and_is_no_error_line() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    ready_with_options(&mut conn, now);
    let request = sent(&conn.choose("lico-opt-3", "effort", "xhigh")).remove(0);
    let done = conn.agent(now, &failure(&request["id"], -32602, "Thinking level xhigh is not offered for model gemini-4-carbon"), false);
    assert_eq!(chosen(&done), [("lico-opt-3".to_string(), "effort".to_string(), "xhigh".to_string(), Err("Thinking level xhigh is not offered for model gemini-4-carbon".to_string()))]);
    assert!(lines_of(&done).is_empty(), "the words are the host call's to put in the transcript, once");
}

#[test]
fn a_switch_is_refused_at_once_while_a_turn_runs_before_the_conversation_is_open_and_for_a_part_that_is_not_one() {
    let now = Instant::now();
    let mut early = Conn::new("/w".into(), None, true);
    early.start(now);
    assert_eq!(chosen(&early.choose("t1", "model", "gemini-4-neon"))[0].3, Err("busy".to_string()), "no conversation yet");
    let mut conn = Conn::new("/w".into(), None, true);
    ready_with_options(&mut conn, now);
    conn.input("r1", "go");
    let during = conn.choose("t2", "model", "gemini-4-neon");
    assert_eq!((chosen(&during)[0].3.clone(), sent(&during).len()), (Err("busy".to_string()), 0), "a turn is in flight: nothing is sent");
    let mut idle = Conn::new("/w".into(), None, true);
    ready_with_options(&mut idle, now);
    let odd = idle.choose("t3", "mode", "plan");
    assert_eq!((chosen(&odd)[0].3.clone(), sent(&odd).len()), (Err("bad request".to_string()), 0), "only the model and the effort are the person's to switch");
}

#[test]
fn a_switch_the_program_never_answered_is_refused_when_the_program_ends() {
    let now = Instant::now();
    let mut conn = Conn::new("/w".into(), None, true);
    ready_with_options(&mut conn, now);
    conn.choose("t4", "model", "gemini-4-carbon");
    let ended = conn.closed();
    assert_eq!(chosen(&ended), [("t4".to_string(), "model".to_string(), "gemini-4-carbon".to_string(), Err("the program ended".to_string()))]);
}
