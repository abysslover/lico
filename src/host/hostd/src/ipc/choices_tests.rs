//! The two operations of `ipc/choices.rs` on a session in a host with no program: the states, the checks, what is kept and what is said. The programs themselves (the control requests of
//! Claude, `turn/start` of Codex, `session/set_config_option` of agy) are tried with their doubles in `tests/stage/tests/all/talks/choices`.

use super::*;
use crate::core::Shared;
use lico_driver::Link;
use lico_offered::Offered;
use std::sync::atomic::{AtomicBool, Ordering};

fn model(id: &str, efforts: &[&str]) -> Model {
    Model { id: id.into(), name: id.into(), efforts: efforts.iter().map(|e| e.to_string()).collect() }
}

/// A host with one session of `provider` that is running; `offered` is what its program said.
fn world(name: &str, provider: &'static str, offered: Offered) -> (Arc<Shared>, String, i64, crate::handoff::Scratch) {
    let dir = crate::handoff::Scratch::new(name);
    let shared = crate::test_shared::shared(&dir.0);
    let id = "s5a5a5a5a".to_string();
    let mut s = Session::new(id.clone(), false, &shared.cfg.log_dir, 500, 20);
    s.provider = provider;
    s.state = State::Running;
    s.offered = offered;
    let generation = s.generation as i64;
    shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s)));
    (shared, id, generation, dir)
}

fn codex_offer() -> Offered {
    Offered { ready: true, models: vec![model("big", &["low", "medium", "high"]), model("small", &["low"])], model: None, effort: None, ..Default::default() }
}

fn lines(shared: &Shared, id: &str) -> Vec<String> {
    let found = find(shared, id).unwrap();
    let s = found.lock().unwrap();
    s.window_after(-1).iter().map(|(_, bytes)| String::from_utf8_lossy(bytes).trim_end().to_string()).collect()
}

/// A link that records what it is asked and answers from another thread, as the reader of a program does.
struct Programme {
    log: Arc<Mutex<Vec<String>>>,
    refuse: &'static str, // a value this program refuses, with its own words
    words: &'static str,  // the words it says
    fail: Option<&'static str>, // a program whose queue takes nothing: the code its link answers with, after it has seen the token
}

impl Link for Programme {
    fn send_input(&mut self, _: &str, _: &str) -> Result<(), &'static str> {
        Ok(())
    }
    fn stop(&mut self) {}
    fn purge(&mut self) {}
    fn choose(&mut self, token: &str, what: &str, value: &str) -> Result<(), &'static str> {
        self.log.lock().unwrap().push(format!("{what}={value}"));
        if let Some(code) = self.fail {
            self.log.lock().unwrap().push(format!("token={token}"));
            return Err(code);
        }
        let (token, refused, words) = (token.to_string(), value == self.refuse, self.words);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            lico_offered::answer(&token, if refused { Err(words.to_string()) } else { Ok(json!({"configOptions": []})) });
        });
        Ok(())
    }
}

fn attach_with(shared: &Shared, id: &str, refuse: &'static str, words: &'static str, fail: Option<&'static str>) -> Arc<Mutex<Vec<String>>> {
    let log: Arc<Mutex<Vec<String>>> = Default::default();
    find(shared, id).unwrap().lock().unwrap().driver = Some(Box::new(Programme { log: log.clone(), refuse, words, fail }));
    log
}

fn attach(shared: &Shared, id: &str, refuse: &'static str) -> Arc<Mutex<Vec<String>>> {
    attach_with(shared, id, refuse, "Thinking level \u{1b}[31m not offered", None)
}

#[test]
fn only_a_provider_session_that_has_not_ended_has_the_two_operations() {
    for provider in ["", "synthetic"] {
        let (shared, id, _, _dir) = world("kinds", Box::leak(provider.to_string().into_boxed_str()), Offered::default());
        assert_eq!(choices(&shared, &id).unwrap_err(), "option_unavailable", "{provider:?}");
    }
    let (shared, id, generation, _dir) = world("local_effort", "local", Offered::default());
    {
        let found = find(&shared, &id).unwrap();
        let mut s = found.lock().unwrap();
        s.model = Some("qwen".into());
        s.settings.model = Some("qwen".into());
    }
    let log = attach(&shared, &id, "unknown");
    let ch = choices(&shared, &id).unwrap();
    assert_eq!((ch["provider"].as_str(), ch["model"].as_str(), ch["efforts"].clone()), (Some("local"), Some("qwen"), json!(["none", "low", "medium", "high", "xhigh"])));
    assert_eq!(choose(&shared, &id, generation, Some("other"), None, None).unwrap_err(), "option_unavailable");
    let switched = choose(&shared, &id, generation, None, Some("low"), None).unwrap();
    assert_eq!(switched["effort"], json!("low"));
    assert_eq!(*log.lock().unwrap(), vec!["effort=low"]);
    assert_eq!(choices(&world("none", "codex", Offered::default()).0, "s00000000").unwrap_err(), "unknown_session");
    let (shared, id, generation, _dir) = world("exited", "codex", codex_offer());
    find(&shared, &id).unwrap().lock().unwrap().state = State::Exited;
    assert_eq!(choices(&shared, &id).unwrap_err(), "session_exited");
    assert_eq!(choose(&shared, &id, generation, Some("big"), None, None).unwrap_err(), "session_exited");
}

#[test]
fn what_a_session_runs_on_is_the_choice_for_claude_and_the_program_s_word_for_the_others() {
    let (shared, id, _, _dir) = world("now", "codex", codex_offer());
    let found = find(&shared, &id).unwrap();
    let mut s = found.lock().unwrap();
    s.model = Some("reported".into());
    assert_eq!(current(&s), (Some("reported".to_string()), None), "the model the program reported, until a choice is made");
    s.offered.effort = Some("medium".into());
    assert_eq!(current(&s), (Some("reported".to_string()), Some("medium".to_string())), "the effort the program works with is said before a person chose one");
    s.settings.model = Some("big".into());
    s.settings.effort = Some("low".into());
    assert_eq!(current(&s), (Some("big".to_string()), Some("low".to_string())), "a choice is before the report");
    s.provider = "claude";
    s.settings = Default::default();
    s.offered.effort = None;
    assert_eq!(current(&s), (Some("default".to_string()), None), "Claude with no choice is on the program's own");
    s.settings.model = Some("sonnet".into());
    s.settings.effort = Some("high".into());
    assert_eq!(current(&s), (Some("sonnet".to_string()), Some("high".to_string())));
}

#[test]
fn the_lists_come_from_the_program_of_the_session_then_from_what_the_host_asked_then_for_claude_from_its_help() {
    let (shared, id, _, _dir) = world("lists", "claude", Offered::default());
    let found = find(&shared, &id).unwrap();
    let mut s = found.lock().unwrap();
    let help = crate::folders::Help { models: vec!["sonnet".into(), "opus".into()], efforts: ["low", "medium", "high", "xhigh", "max"].map(String::from).to_vec(), issue: None };
    let ids = |models: Vec<Model>| models.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    let by_help = Outside { help: Some(help.clone()), asked: Vec::new() };
    assert_eq!(source(&s, &by_help), "help");
    let claude = lists(&s, &by_help);
    assert_eq!(ids(claude.clone()), ["default", "sonnet", "opus"]);
    assert_eq!(claude[1].efforts, ["low", "medium", "high", "xhigh", "max"], "the strongest too: a running program takes it (measured with 2.1.358)");
    let asked = vec![model("default", &["low"]), model("opus", &["low"]), model("haiku", &["low", "high"])];
    let by_both = Outside { help: Some(help), asked: asked.clone() };
    assert_eq!((source(&s, &by_both), ids(lists(&s, &by_both))), ("asked", vec!["default".to_string(), "opus".into(), "haiku".into()]), "what the host asked the program for itself is before the help, which does not name Haiku");
    s.offered = codex_offer();
    assert_eq!((source(&s, &by_both), ids(lists(&s, &by_both))), ("program", vec!["big".to_string(), "small".into()]), "what the program of the session said is before both");
    s.provider = "codex";
    s.offered = Offered::default();
    assert_eq!((source(&s, &by_both), ids(lists(&s, &by_both))), ("asked", vec!["default".to_string(), "opus".into(), "haiku".into()]), "Codex with no list of its own: what the host asked it, and never Claude's help");
    assert_eq!((source(&s, &Outside::default()), lists(&s, &Outside::default()).len()), ("none", 0), "nothing said, nothing asked");
    s.provider = "agy";
    assert_eq!((source(&s, &by_both), lists(&s, &by_both).len()), ("program", 0), "agy says it itself: what was asked of another program is not its list");
}

#[test]
fn only_a_session_that_is_not_connected_is_given_the_question_and_only_when_its_program_has_not_said() {
    let calls = Mutex::new(Vec::<String>::new());
    let ask = |provider: &str, program: &std::path::Path, args: &[String]| {
        calls.lock().unwrap().push(format!("{provider} {} {}", program.display(), args.join(" ")));
        vec![model("asked", &["low"])]
    };
    let silent = |_: &str, _: &std::path::Path, _: &[String]| Vec::<Model>::new();
    // (provider, state, what the program said, is it asked, is the help read)
    let cases: [(&'static str, State, Offered, bool, bool); 7] = [
        ("codex", State::Running, Offered::default(), false, false),         // running: its program is about to say it
        ("codex", State::Disconnected, Offered::default(), true, false),     // not connected: the host asks the program for itself
        ("codex", State::Disconnected, codex_offer(), false, false),         // it has said
        ("claude", State::Disconnected, Offered::default(), true, false),    // asked: the help is not needed
        ("claude", State::Running, Offered::default(), false, true),         // running with nothing yet: the help for the moment
        ("agy", State::Disconnected, Offered::default(), false, false),      // agy says it itself
        ("claude", State::Exited, Offered::default(), true, false),          // (eligible() refuses it later; here only the question)
    ];
    for (n, (provider, state, said, asked, helped)) in cases.into_iter().enumerate() {
        let (mut shared, id, _, _dir) = world(&format!("outside{n}"), provider, said);
        {
            let cfg = &mut Arc::get_mut(&mut shared).unwrap().cfg;
            (cfg.claude, cfg.claude_args, cfg.codex, cfg.codex_args) = ("claude-x".into(), vec!["--arg".into()], "codex-x".into(), vec!["app-server".into()]);
        }
        let found = find(&shared, &id).unwrap();
        found.lock().unwrap().state = state;
        calls.lock().unwrap().clear();
        let got = outside(&shared, &found, &ask);
        assert_eq!((!calls.lock().unwrap().is_empty(), !got.asked.is_empty(), got.help.is_some()), (asked, asked, helped), "case {n}: {provider}");
        if asked {
            let line = calls.lock().unwrap()[0].clone();
            assert_eq!(line, if provider == "claude" { "claude claude-x --arg" } else { "codex codex-x app-server" }, "the program and the arguments of the host's own setting");
        }
    }
    let (mut shared, id, _, _dir) = world("outside_silent", "claude", Offered::default());
    Arc::get_mut(&mut shared).unwrap().cfg.claude = "claude-x".into();
    let found = find(&shared, &id).unwrap();
    found.lock().unwrap().state = State::Disconnected;
    let got = outside(&shared, &found, &silent);
    assert!(got.asked.is_empty() && got.help.is_some(), "a program that says nothing leaves Claude its help");
}

#[test]
fn the_reply_says_what_is_on_what_is_offered_and_whether_a_turn_is_running() {
    let (shared, id, generation, _dir) = world("reply", "codex", codex_offer());
    let reply = choices(&shared, &id).unwrap();
    assert_eq!((reply["provider"].as_str(), reply["ready"].as_bool(), reply["busy"].as_bool(), reply["generation"].as_i64()), (Some("codex"), Some(true), Some(false), Some(generation)));
    assert_eq!(reply["source"], json!("program"), "a live session's own list");
    assert_eq!(reply["models"], json!([{"id": "big", "name": "big", "efforts": ["low", "medium", "high"]}, {"id": "small", "name": "small", "efforts": ["low"]}]));
    assert_eq!(reply["efforts"], json!(["low", "medium", "high"]), "the levels any model takes, weakest first");
    find(&shared, &id).unwrap().lock().unwrap().set_busy(true);
    assert_eq!(choices(&shared, &id).unwrap()["busy"], json!(true));
    find(&shared, &id).unwrap().lock().unwrap().set_busy(false);
    find(&shared, &id).unwrap().lock().unwrap().add_approval(1, "run: x".into());
    assert_eq!(choices(&shared, &id).unwrap()["busy"], json!(true), "an approval that waits is a turn that has not ended");
    let (shared, id, _, _dir) = world("not_ready", "codex", Offered::default());
    let waiting = choices(&shared, &id).unwrap();
    assert_eq!((&waiting["ready"], &waiting["source"]), (&json!(false), &json!("none")), "the program has not said what it offers yet");
}

#[test]
fn a_choice_is_refused_for_a_wrong_generation_an_empty_request_and_what_is_not_offered() {
    let (shared, id, generation, _dir) = world("refused", "codex", codex_offer());
    assert_eq!(choose(&shared, &id, generation + 1, Some("big"), None, None).unwrap_err(), "stale_generation");
    assert_eq!(choose(&shared, &id, generation, None, None, None).unwrap_err(), "bad_request");
    assert_eq!(choose(&shared, &id, generation, Some("nowhere"), None, None).unwrap_err(), "option_unavailable");
    assert_eq!(choose(&shared, &id, generation, Some("small"), Some("high"), None).unwrap_err(), "option_unavailable", "the effort is checked against the new model");
    let found = find(&shared, &id).unwrap();
    {
        let s = found.lock().unwrap();
        assert_eq!((s.settings.model.clone(), s.settings.effort.clone()), (None, None), "a refused choice keeps nothing");
    }
    found.lock().unwrap().set_busy(true);
    assert_eq!(choose(&shared, &id, generation, Some("nowhere"), None, None).unwrap_err(), "option_unavailable", "checked now, and not when the turn ends");
    assert!(found.lock().unwrap().choice.is_empty());
}

#[test]
fn a_choice_while_a_turn_runs_or_an_approval_waits_is_kept_said_and_used_when_the_turn_ends() {
    let (shared, id, generation, _dir) = world("waits", "codex", codex_offer());
    let found = find(&shared, &id).unwrap();
    found.lock().unwrap().model = Some("big".into());
    found.lock().unwrap().set_busy(true);
    let next = |reply: Reply| reply.unwrap().get("chosen_next").cloned();
    assert_eq!(next(choose(&shared, &id, generation, None, Some("high"), None)), Some(json!({"effort": "high"})));
    assert_eq!(next(choose(&shared, &id, generation, Some("small"), None, None)), Some(json!({"model": "small"})), "an effort that the model to come does not take goes with it");
    assert_eq!(choose(&shared, &id, generation, None, Some("high"), None).unwrap_err(), "option_unavailable", "the effort is for the model to come");
    assert_eq!(next(choose(&shared, &id, generation, Some("big"), None, None)), None, "choosing what it runs on takes the wait away");
    found.lock().unwrap().set_busy(false);
    found.lock().unwrap().add_approval(1, "run: x".into());
    assert_eq!(next(choose(&shared, &id, generation, Some("small"), Some("low"), None)), Some(json!({"model": "small", "effort": "low"})), "an approval that waits is a turn that has not ended");
    assert_eq!(found.lock().unwrap().settings.model, None, "nothing is changed before the end");
    assert!(lines(&shared, &id).is_empty());
    let mut s = found.lock().unwrap();
    s.approvals.clear();
    s.settle_choice();
    assert_eq!((s.settings.model.clone(), s.settings.effort.clone(), s.choice.is_empty()), (Some("small".into()), Some("low".into()), true));
    drop(s);
    assert_eq!(lines(&shared, &id), ["[model: small]", "[effort: low]"]);
}

fn agy_offer() -> Offered {
    Offered { ready: true, models: vec![model("neon", &["low", "high"]), model("fixed", &[])], model: Some("neon".into()), effort: Some("high".into()), ..Default::default() }
}

#[test]
fn the_end_of_an_agy_turn_asks_the_program_for_what_waited_and_the_next_prompt_holds_it_back() {
    let (shared, id, generation, _dir) = world("agy_waits", "agy", agy_offer());
    let log = attach(&shared, &id, "");
    let found = find(&shared, &id).unwrap();
    found.lock().unwrap().set_busy(true);
    assert_eq!(choose(&shared, &id, generation, None, Some("low"), None).unwrap()["chosen_next"], json!({"effort": "low"}));
    turn_over(&shared, &id);
    assert!(log.lock().unwrap().is_empty() && !found.lock().unwrap().choice.is_empty(), "it is at its next prompt already");
    found.lock().unwrap().set_busy(false);
    turn_over(&shared, &id);
    assert_eq!(*log.lock().unwrap(), ["effort=low"]);
    let s = found.lock().unwrap();
    assert!(s.choice.is_empty() && !s.choosing);
    drop(s);
    assert_eq!(lines(&shared, &id), ["[effort: low]"]);
}

#[test]
fn what_waited_and_is_refused_or_loses_its_program_is_said_in_the_transcript_and_waits_no_more() {
    let (shared, id, generation, _dir) = world("agy_waits_refused", "agy", agy_offer());
    attach(&shared, &id, "low");
    let found = find(&shared, &id).unwrap();
    found.lock().unwrap().set_busy(true);
    choose(&shared, &id, generation, None, Some("low"), None).unwrap();
    found.lock().unwrap().set_busy(false);
    turn_over(&shared, &id);
    let said = lines(&shared, &id);
    assert!(said[0].starts_with("[effort not changed] Thinking level") && said[1].contains("choose it again") && found.lock().unwrap().choice.is_empty(), "{said:?}");
    found.lock().unwrap().set_busy(true);
    choose(&shared, &id, generation, Some("fixed"), None, None).unwrap();
    found.lock().unwrap().set_state(State::Disconnected);
    assert_eq!(lines(&shared, &id)[2], "[model not changed] the program ended first: choose fixed again");
    let (shared, id, generation, _dir) = world("claude_waits_lost", "claude", Offered { ready: true, models: vec![model("default", &["low"]), model("opus", &["low"])], ..Default::default() });
    let found = find(&shared, &id).unwrap();
    found.lock().unwrap().set_busy(true);
    choose(&shared, &id, generation, Some("opus"), Some("low"), None).unwrap();
    let mut s = found.lock().unwrap();
    s.set_state(State::Disconnected);
    assert_eq!((s.settings.model.as_deref(), s.settings.effort.as_deref(), s.choice.is_empty()), (Some("opus"), Some("low"), true), "the next start of the program takes it");
}

#[test]
fn a_codex_choice_is_kept_for_the_next_turns_said_in_the_header_and_written_in_the_transcript() {
    let (shared, id, generation, _dir) = world("codex", "codex", codex_offer());
    let reply = choose(&shared, &id, generation, Some("big"), Some("medium"), None).unwrap();
    assert_eq!((reply["model"].as_str(), reply["effort"].as_str()), (Some("big"), Some("medium")));
    let found = find(&shared, &id).unwrap();
    {
        let s = found.lock().unwrap();
        assert_eq!((s.settings.model.as_deref(), s.settings.effort.as_deref(), s.model.as_deref()), (Some("big"), Some("medium"), Some("big")), "in the settings of the session: a restart keeps it");
    }
    assert_eq!(lines(&shared, &id), ["[model: big]", "[effort: medium]"]);
    let alone = choose(&shared, &id, generation, None, Some("low"), None).unwrap();
    assert_eq!((alone["model"].as_str(), alone["effort"].as_str()), (Some("big"), Some("low")), "the effort alone is for the model it runs on");
    choose(&shared, &id, generation, None, Some("medium"), None).unwrap();
    let weaker = choose(&shared, &id, generation, Some("small"), None, None).unwrap();
    assert_eq!((weaker["model"].as_str(), weaker["effort"].clone()), (Some("small"), Value::Null), "an effort the new model does not take is not sent with it");
}

#[test]
fn a_model_chosen_while_no_program_runs_keeps_an_effort_it_takes() {
    let mut s = Session::new("s6a6a6a6a".into(), false, &std::env::temp_dir(), 500, 20);
    s.provider = "codex";
    let asked = codex_offer().models; // what the host asked the program: the session itself has no list
    s.choose_for_turns(&asked, Some("big"), Some("high"));
    s.choose_for_turns(&asked, Some("big"), None);
    assert_eq!(s.settings.effort.as_deref(), Some("high"));
    s.choose_for_turns(&asked, Some("small"), None);
    assert_eq!((s.settings.model.as_deref(), s.settings.effort.as_deref()), (Some("small"), None), "one that it does not take is taken back");
}

#[test]
fn claude_s_orchestration_is_offered_only_when_the_program_says_so_and_is_kept_for_the_next_start() {
    let (shared, id, generation, _dir) = world("ultracode", "claude", codex_offer());
    attach(&shared, &id, "");
    assert_eq!(choices(&shared, &id).unwrap().get("ultracode"), None, "the program did not say that it can");
    assert_eq!(choose(&shared, &id, generation, None, None, Some(true)).unwrap_err(), "option_unavailable");
    let found = find(&shared, &id).unwrap();
    {
        let mut s = found.lock().unwrap();
        s.offered.said.ultracode = Some(false);
        s.state = State::Disconnected;
    }
    let on = choose(&shared, &id, generation, None, None, Some(true)).unwrap();
    assert_eq!(on["ultracode"], json!(true));
    assert!(found.lock().unwrap().settings.ultracode, "the next start begins with it");
    assert_eq!(lines(&shared, &id), ["[ultracode: on]"]);
    assert_eq!(choose(&shared, &id, generation, None, None, Some(false)).unwrap()["ultracode"], json!(false));
}

#[test]
fn the_commands_of_the_program_are_in_the_reply_only_when_it_said_some() {
    let (shared, id, _, _dir) = world("commands", "codex", codex_offer());
    assert_eq!(choices(&shared, &id).unwrap().get("commands"), None);
    find(&shared, &id).unwrap().lock().unwrap().offered.said.commands = vec![lico_offered::Command { insert: "$draw".into(), about: "Draw".into(), hint: String::new() }];
    assert_eq!(choices(&shared, &id).unwrap()["commands"], json!([{"insert": "$draw", "about": "Draw", "hint": ""}]));
}

#[test]
fn a_disconnected_claude_session_takes_the_choice_into_its_settings_and_the_next_start_applies_it() {
    let (shared, id, generation, _dir) = world("claude_off", "claude", Offered::default());
    let found = find(&shared, &id).unwrap();
    found.lock().unwrap().state = State::Disconnected;
    // the help of a program that is not there offers only the program's own choice: a model name is still taken (Claude says for itself what it knows), a level is not
    assert_eq!(choose(&shared, &id, generation, None, Some("high"), None).unwrap_err(), "option_unavailable");
    let reply = choose(&shared, &id, generation, Some("sonnet"), None, None).unwrap();
    assert_eq!(reply["model"], json!("sonnet"));
    let s = found.lock().unwrap();
    assert_eq!((s.settings.model.as_deref(), s.settings.effort.clone()), (Some("sonnet"), None));
    drop(s);
    choose(&shared, &id, generation, Some("default"), None, None).unwrap();
    assert_eq!(found.lock().unwrap().settings.model, None, "`default` takes the choice away");
}

#[test]
fn an_agy_switch_asks_the_program_the_model_first_and_the_level_after_and_waits_for_each() {
    let (shared, id, generation, _dir) = world("agy", "agy", Offered { ready: true, models: vec![model("neon", &["low", "high"]), model("fixed", &[])], model: Some("neon".into()), effort: Some("high".into()), ..Default::default() });
    let log = attach(&shared, &id, "");
    let reply = choose(&shared, &id, generation, Some("neon"), Some("low"), None).unwrap();
    assert_eq!(*log.lock().unwrap(), ["model=neon", "effort=low"]);
    assert_eq!(reply["provider"], json!("agy"));
    assert_eq!(lines(&shared, &id), ["[model: neon]", "[effort: low]"]);
}

#[test]
fn the_words_of_a_program_that_refuses_are_cleaned_put_in_the_transcript_and_the_answer_is_option_unavailable() {
    let (shared, id, generation, _dir) = world("agy_refuse", "agy", Offered { ready: true, models: vec![model("neon", &["low", "high"])], model: Some("neon".into()), effort: Some("high".into()), ..Default::default() });
    attach(&shared, &id, "low");
    assert_eq!(choose(&shared, &id, generation, None, Some("low"), None).unwrap_err(), "option_unavailable");
    let said = lines(&shared, &id);
    assert_eq!(said.len(), 1);
    assert!(said[0].starts_with("[effort not changed] Thinking level") && !said[0].contains('\u{1b}'), "{said:?}");
}

#[test]
fn an_answer_is_taken_once_and_a_session_with_no_link_or_no_program_refuses() {
    let (token, rx) = lico_offered::waiter();
    assert!(lico_offered::answer(&token, Err("no".into())));
    assert_eq!(lico_offered::wait(&token, &rx), Err("no".to_string()));
    assert!(!lico_offered::answer(&token, Ok(json!({}))), "a second answer to the same token finds nobody");
    let (shared, id, generation, _dir) = world("agy_gone", "agy", Offered { ready: true, models: vec![model("neon", &["low"])], model: None, effort: None, ..Default::default() });
    assert_eq!(choose(&shared, &id, generation, Some("neon"), None, None).unwrap_err(), "session_disconnected", "no link at all");
    find(&shared, &id).unwrap().lock().unwrap().state = State::Disconnected;
    let log = attach(&shared, &id, "");
    assert_eq!(choose(&shared, &id, generation, Some("neon"), None, None).unwrap_err(), "session_disconnected", "a program that is not running has no setting to change");
    assert!(log.lock().unwrap().is_empty(), "and nothing is sent to its link");
}

#[test]
fn the_call_waits_without_holding_the_session_lock_so_the_reader_of_the_program_can_answer() {
    let (shared, id, generation, _dir) = world("lock", "agy", Offered { ready: true, models: vec![model("neon", &["low"])], model: None, effort: None, ..Default::default() });
    attach(&shared, &id, "");
    let done = Arc::new(AtomicBool::new(false));
    let flag = done.clone();
    let worker = {
        let shared = shared.clone();
        let id = id.clone();
        std::thread::spawn(move || {
            let reply = choose(&shared, &id, generation, Some("neon"), None, None);
            flag.store(true, Ordering::SeqCst);
            reply
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(5));
    let found = find(&shared, &id).unwrap();
    let got = found.try_lock().is_ok() || done.load(Ordering::SeqCst); // while the call waits for the program, another thread (the reader) can take the lock
    assert!(got, "the lock was held while the call waited");
    assert!(worker.join().unwrap().is_ok());
}

#[test]
fn a_refusal_with_no_words_says_so_in_the_transcript() {
    let (shared, id, generation, _dir) = world("agy_mute", "agy", Offered { ready: true, models: vec![model("neon", &["low", "high"])], model: Some("neon".into()), effort: Some("high".into()), ..Default::default() });
    attach_with(&shared, &id, "low", "", None);
    assert_eq!(choose(&shared, &id, generation, None, Some("low"), None).unwrap_err(), "option_unavailable");
    assert_eq!(lines(&shared, &id), ["[effort not changed] no reason given"]);
}

#[test]
fn a_request_the_link_cannot_take_is_refused_with_its_code_and_leaves_no_waiter() {
    let (shared, id, generation, _dir) = world("agy_full", "agy", Offered { ready: true, models: vec![model("neon", &["low"])], model: None, effort: None, ..Default::default() });
    let log = attach_with(&shared, &id, "", "", Some("busy"));
    assert_eq!(choose(&shared, &id, generation, Some("neon"), None, None).unwrap_err(), "busy");
    let token = log.lock().unwrap().iter().find_map(|line| line.strip_prefix("token=").map(str::to_string)).expect("the link saw a token");
    assert!(!lico_offered::waiting(&token), "nobody waits for a request that was never sent, and its place is not kept");
    assert!(lines(&shared, &id).is_empty(), "a switch that was not made says nothing");
}

#[test]
fn the_model_a_program_says_it_runs_on_goes_to_the_header_only_when_it_is_a_model_name() {
    assert_eq!(resolved(Some(&json!({"model": "claude-sonnet-5-5"}))), Some("claude-sonnet-5-5".to_string()));
    for odd in [json!({"model": "a b!"}), json!({"model": "sonnet[1m]"}), json!({"model": 5}), json!({"model": ""}), json!({}), Value::Null] {
        assert_eq!(resolved(Some(&odd)), None, "{odd}");
    }
    assert_eq!(resolved(None), None, "no answer, no word");
}

#[test]
fn a_choice_of_claude_is_written_to_the_registry_so_a_restart_starts_with_it() {
    let (shared, id, generation, _dir) = world("claude_saved", "claude", Offered::default());
    find(&shared, &id).unwrap().lock().unwrap().state = State::Disconnected;
    choose(&shared, &id, generation, Some("sonnet"), None, None).unwrap();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(shared.cfg.registry_dir.join("sessions.json")).unwrap()).unwrap();
    let record = saved["sessions"].as_array().unwrap().iter().find(|r| r["session"] == json!(id)).expect("the session is in the registry");
    assert_eq!(record["chosen_model"], json!("sonnet"));
}

#[test]
fn a_switch_of_a_claude_session_is_asked_of_the_claude_program_and_a_session_of_another_kind_is_not_asked_of_it() {
    let (shared, id, _, _dir) = world("claude_control", "claude", Offered::default());
    let found = crate::core::find(&shared, &id).unwrap();
    let (failure, said) = crate::program_calls_tests::asked(|_| ask(&found, "model", "opus").err());
    assert!(matches!(failure, Some(Failure::Code("busy"))), "the answer of the program is the answer of the host");
    assert_eq!(said, ["claude control model opus"]);
    let (shared, id, _, _dir) = world("codex_control", "codex", Offered::default());
    let found = crate::core::find(&shared, &id).unwrap();
    let (failure, said) = crate::program_calls_tests::asked(|_| ask(&found, "model", "opus").err());
    assert!(matches!(failure, Some(Failure::Code("session_disconnected"))), "a Codex session with no link of a driver kind has no one to ask");
    assert!(said.is_empty(), "no program of a provider is asked for it");
}
