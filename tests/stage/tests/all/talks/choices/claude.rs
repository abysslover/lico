//! The model and the effort of a Claude session: what its program offers, how it is told, what a turn that runs, a restart and a session without a program make of it.

use lico_stage::{argv, lines, new_session, protocol, sent, wait_for, wait_until, Conn, Folder};
use serde_json::{json, Value};

use crate::talks::common::{after, host_of, input, known, printed, text, valid};

const MODELS: [&str; 5] = ["default", "opus", "fable", "sonnet", "haiku"];
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// What the program was asked to change, whole.
fn asked(folder: &Folder) -> Vec<Value> {
    sent(folder, "claude").into_iter().filter(|m| m["type"] == "control_request" && matches!(m["request"]["subtype"].as_str(), Some("set_model" | "apply_flag_settings"))).collect()
}

fn asks(folder: &Folder) -> Vec<Value> {
    asked(folder).into_iter().map(|mut m| m["request"].take()).collect()
}

fn starts(folder: &Folder) -> usize {
    argv(folder, "claude").len()
}

fn choices(conn: &mut Conn, session: &str) -> Value {
    valid(conn, json!({"op": "session.choices", "session": session}))
}

/// The request of a choice; `more` is what is chosen.
fn choice(session: &str, generation: i64, more: Value) -> Value {
    let mut request = json!({"op": "session.choose", "session": session, "generation": generation});
    request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    request
}

fn models(said: &Value) -> Vec<&str> {
    said["models"].as_array().unwrap().iter().map(|m| text(&m["id"])).collect()
}

/// A new session in the mode `default` whose program has started and has said what it offers (a list of the host's own stands in until then).
fn session(folder: &Folder, conn: &mut Conn) -> (String, i64) {
    let made = new_session(conn, "claude", json!({"mode": "default"}));
    wait_until(|| starts(folder) >= 1);
    wait_until(|| choices(conn, &made.0)["source"] == "program");
    made
}

#[test]
fn a_claude_session_switches_its_model_and_effort_and_keeps_the_choice_for_a_restart() {
    let folder = Folder::new();
    let run = host_of(&folder, "claude");
    let mut conn = run.conn();
    let (sid, generation) = session(&folder, &mut conn);
    let first = choices(&mut conn, &sid);
    // in the order of the program, whose help names three of these and not Haiku
    assert_eq!(models(&first), MODELS);
    assert_eq!(json!([first["efforts"], first["models"][4]["efforts"]]), json!([EFFORTS, EFFORTS]));
    // nobody chose an effort: the one the program works with is said
    assert_eq!(json!([first["provider"], first["model"], first["effort"], first["ready"], first["busy"]]), json!(["claude", "default", "high", true, false]));
    assert_eq!(first["commands"].as_array().unwrap().iter().map(|c| text(&c["insert"])).collect::<Vec<_>>(), ["/compact", "/review"]);
    assert_eq!(first["ultracode"], false);

    let choose = |conn: &mut Conn, more: Value| valid(conn, choice(&sid, generation, more));
    assert_eq!(choose(&mut conn, json!({"model": "sonnet"}))["model"], "sonnet");
    let told = asked(&folder);
    assert_eq!(asks(&folder), [json!({"subtype": "set_model", "model": "sonnet"})]);
    assert!(text(&told[0]["request_id"]).starts_with("lico-opt-"), "{told:?}");
    assert!(lines(&run.log, &sid).contains(&"[model: sonnet]".into()));
    assert_eq!(choices(&mut conn, &sid)["model"], "sonnet");
    assert_eq!(choose(&mut conn, json!({"effort": "high"}))["effort"], "high");
    assert_eq!(asks(&folder).last().unwrap(), &json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": "high"}}));
    for (effort, word) in [("turbo", "option_unavailable"), ("High", "bad_request")] {
        assert_eq!(conn.refused(choice(&sid, generation, json!({"effort": effort}))), word, "{effort}");
    }
    assert_eq!(asked(&folder).len(), 2, "a refused choice sends nothing to the program");
    assert_eq!(choose(&mut conn, json!({"ultracode": true}))["ultracode"], true);
    assert_eq!(asks(&folder).last().unwrap(), &json!({"subtype": "apply_flag_settings", "settings": {"ultracode": true}}));
    assert_eq!(conn.refused(choice(&sid, generation, json!({"ultracode": "on"}))), "bad_request");

    // the program refuses: its words are in the record, and the choice is not kept
    assert_eq!(conn.refused(choice(&sid, generation, json!({"model": "broken-model"}))), "option_unavailable");
    assert!(lines(&run.log, &sid).iter().any(|l| l.starts_with("[model not changed] There is no model named broken-model")));
    assert_eq!(choices(&mut conn, &sid)["model"], "sonnet");
    // the choice of the program itself again: no model in the request
    assert_eq!(choose(&mut conn, json!({"model": "default"}))["model"], "default");
    assert_eq!(asks(&folder).last().unwrap(), &json!({"subtype": "set_model"}));

    choose(&mut conn, json!({"model": "opus", "effort": "low"}));
    conn.ok(json!({"op": "session.mode", "session": sid, "generation": generation, "mode": "auto"})); // it starts the program again
    wait_until(|| starts(&folder) >= 2);
    let given = argv(&folder, "claude").pop().unwrap();
    assert_eq!((after(&given, "--model"), after(&given, "--effort")), (Some("opus"), Some("low")));
    // the orchestration is a word to the running program only: the host asks for it at each start
    assert_eq!(serde_json::from_str::<Value>(after(&given, "--settings").unwrap()).unwrap()["ultracode"], true);
}

#[test]
fn a_choice_made_in_a_turn_is_checked_at_once_and_reaches_the_program_when_the_turn_is_over() {
    let folder = Folder::new();
    let run = host_of(&folder, "claude");
    let mut conn = run.conn();
    let (sid, generation) = session(&folder, &mut conn);
    conn.ok(input(&sid, generation, "t1", "fixture"));
    wait_until(|| conn.session(&sid)["approvals"].as_array().is_some_and(|all| !all.is_empty()));
    let kept = valid(&mut conn, choice(&sid, generation, json!({"model": "sonnet", "effort": "low"})));
    let next = json!({"model": "sonnet", "effort": "low"});
    assert_eq!(json!([kept["busy"], kept["model"], kept["chosen_next"]]), json!([true, "default", next]), "what runs now, and what comes after the turn");
    valid(&mut conn, json!({"op": "status"}));
    assert_eq!(conn.session(&sid)["chosen_next"], next);
    assert_eq!(conn.refused(choice(&sid, generation, json!({"effort": "turbo"}))), "option_unavailable", "it is checked now and not at the end of the turn");
    assert!(asked(&folder).is_empty(), "nothing is asked of the program under its turn");
    assert_eq!(conn.refused(choice(&sid, generation + 5, json!({"model": "sonnet"}))), "stale_generation");
    assert_eq!(conn.refused(choice("s00000000", 1, json!({"model": "sonnet"}))), "unknown_session");
    wait_until(|| {
        // the turn of the fixture asks more than once
        let now = conn.session(&sid);
        for waits in now["approvals"].as_array().into_iter().flatten() {
            conn.call(json!({"op": "approval.answer", "session": sid, "generation": generation, "approval_id": waits["approval_id"], "answer": "deny"}));
        }
        now["activity"] == "idle"
    });
    wait_until(|| asked(&folder).len() >= 2);
    assert_eq!(asks(&folder), [json!({"subtype": "set_model", "model": "sonnet"}), json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": "low"}})]);
    wait_until(|| conn.session(&sid).get("chosen_next").is_none());
    let now = choices(&mut conn, &sid);
    assert_eq!(json!([now["model"], now["effort"], now["busy"]]), json!(["sonnet", "low", false]));
    assert!(now.get("chosen_next").is_none(), "{now}");
    let record = lines(&run.log, &sid);
    assert_eq!(record[record.len() - 2..], ["[model: sonnet]", "[effort: low]"]);

    // a session that no program of a provider runs has nothing to choose
    let (synthetic, own) = new_session(&mut conn, "synthetic", json!({}));
    assert_eq!(conn.refused(json!({"op": "session.choices", "session": synthetic})), "option_unavailable");
    assert_eq!(conn.refused(choice(&synthetic, own, json!({"model": "sonnet"}))), "option_unavailable");
}

#[test]
fn a_choice_of_a_wrong_shape_is_refused_before_the_program_is_asked() {
    let folder = Folder::new();
    let run = host_of(&folder, "claude");
    let mut conn = run.conn();
    let (sid, generation) = session(&folder, &mut conn);
    for bad in [json!({}), json!({"model": "bad model!"}), json!({"effort": "x1"}), json!({"model": ""}), json!({"model": "a", "surprise": 1}), json!({"model": 5})] {
        assert_eq!(conn.refused(choice(&sid, generation, bad.clone())), "bad_request", "{bad}");
    }
    assert_eq!(conn.refused(json!({"op": "session.choose", "session": sid, "model": "sonnet"})), "bad_request", "no generation");
    assert_eq!(conn.refused(json!({"op": "session.choices", "session": sid, "extra": 1})), "bad_request");
    assert_eq!(protocol::request(&choice(&sid, generation, json!({"model": "sonnet", "effort": "low"}))), [""; 0]);
    assert_ne!(protocol::request(&choice(&sid, generation, json!({"effort": "Low"}))), [""; 0]);
    assert_eq!(protocol::request(&json!({"op": "session.choices", "session": sid})), [""; 0]);
    assert!(asked(&folder).is_empty());
}

#[test]
fn the_command_line_shows_and_changes_the_choice_and_a_wrong_use_of_it_prints_how_it_is_used() {
    let folder = Folder::new();
    let run = host_of(&folder, "claude");
    let mut conn = run.conn();
    let (sid, _) = session(&folder, &mut conn);
    let shown = printed(&run, &["session", "choices", &sid]);
    assert_eq!(shown["provider"], "claude");
    assert_eq!(protocol::reply("session.choices", &shown), [""; 0]);
    let done = printed(&run, &["session", "choose", &sid, "--model", "fable", "--effort", "medium"]);
    assert_eq!(json!([done["ok"], done["model"], done["effort"]]), json!([1, "fable", "medium"]));
    for wrong in [&["choose", &sid][..], &["choose", &sid, "--bogus", "1"], &["choose", &sid, "--model"], &["choices", &sid, "extra"]] {
        let bad = run.cli(&[&["session"], wrong].concat());
        assert!(bad.status.code() == Some(1) && String::from_utf8_lossy(&bad.stderr).contains("session choices ID | choose ID"), "{wrong:?}: {bad:?}");
    }
    assert_eq!(run.cli(&["session", "choose", "s00000000", "--model", "x"]).status.code(), Some(2));
}

/// A session of a host that ended, whose program had told the number of its conversation.
fn left_behind(folder: &Folder) -> (String, i64) {
    let run = host_of(folder, "claude");
    let mut conn = run.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    conn.ok(input(&sid, generation, "first", "hello"));
    known(folder, &sid);
    (sid, generation)
}

#[test]
fn a_session_without_a_program_shows_what_the_program_offers_which_is_asked_once_and_takes_a_choice() {
    let folder = Folder::new();
    let (sid, generation) = left_behind(&folder);
    let run = host_of(&folder, "claude");
    let mut conn = run.conn();
    assert_eq!(conn.session(&sid)["state"], "disconnected");
    let before = starts(&folder);
    let said = choices(&mut conn, &sid);
    assert_eq!((models(&said), &said["ready"]), (MODELS.to_vec(), &json!(true)));
    assert_eq!(starts(&folder), before + 1, "the program was started once, to be asked");
    let asking = argv(&folder, "claude").pop().unwrap();
    assert!(asking.contains(&"--input-format".into()), "{asking:?}");
    assert!(!asking.iter().any(|a| matches!(a.as_str(), "--resume" | "--model" | "--permission-prompt-tool")), "{asking:?}");
    assert_eq!(choices(&mut conn, &sid)["models"], said["models"]);
    assert_eq!(starts(&folder), before + 1, "the answer is kept");
    let made = valid(&mut conn, choice(&sid, generation, json!({"model": "haiku", "effort": "low"})));
    assert_eq!(json!([made["model"], made["effort"]]), json!(["haiku", "low"]));
    assert!(asked(&folder).is_empty(), "no program runs that could be told: its next start is given the choice");
}

#[test]
fn what_a_live_session_was_told_is_shown_for_one_without_a_program_and_the_program_is_not_started_for_it() {
    let folder = Folder::new();
    let (sid, _) = left_behind(&folder);
    let run = host_of(&folder, "claude");
    let mut conn = run.conn();
    assert_eq!(conn.session(&sid)["state"], "disconnected");
    let (live, _) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    let said = wait_for(|| Some(choices(&mut conn, &live)).filter(|said| said["source"] == "program"));
    assert!(models(&said).contains(&"haiku"));
    let before = starts(&folder);
    let shown = choices(&mut conn, &sid);
    assert_eq!((models(&shown), &shown["source"]), (models(&said), &json!("asked")));
    assert_eq!(starts(&folder), before);
}
