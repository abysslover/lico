//! The model and the effort of a session of Codex and of agy: every turn of Codex carries the choice, and agy is told of it with an option of its own.

use lico_stage::{calls, lines, new_session, texts_of, wait_for, wait_until, Conn, Folder};
use serde_json::{json, Value};

use crate::talks::common::{host_of, input, known, text, until_idle, until_said, valid};

fn choices(conn: &mut Conn, session: &str) -> Value {
    valid(conn, json!({"op": "session.choices", "session": session}))
}

#[track_caller]
fn ready(conn: &mut Conn, session: &str) -> Value {
    wait_for(|| Some(choices(conn, session)).filter(|said| said["ready"] == true))
}

fn choice(session: &str, generation: i64, more: Value) -> Value {
    let mut request = json!({"op": "session.choose", "session": session, "generation": generation});
    request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    request
}

fn models(said: &Value) -> Vec<&str> {
    said["models"].as_array().unwrap().iter().map(|m| text(&m["id"])).collect()
}

/// The turn of that number, once Codex was given it.
#[track_caller]
fn turn(folder: &Folder, number: usize) -> Value {
    let all = wait_for(|| Some(calls(folder, "codex", "turn/start")).filter(|all| all.len() >= number));
    assert_eq!(all.len(), number);
    all[number - 1].clone()
}

fn on(turn: &Value) -> Value {
    json!([turn["model"], turn["effort"]])
}

fn lists_asked(folder: &Folder) -> usize {
    calls(folder, "codex", "model/list").len()
}

#[test]
fn a_codex_session_shows_what_its_program_offers_and_every_turn_after_a_choice_carries_it() {
    let folder = Folder::new();
    let run = host_of(&folder, "codex");
    let mut conn = run.conn();
    let (sid, generation) = new_session(&mut conn, "codex", json!({"mode": "auto"}));
    let first = ready(&mut conn, &sid);
    assert_eq!(models(&first), ["sim-large", "sim-mini"], "the hidden one is not offered");
    assert_eq!(json!([first["models"][1]["efforts"], first["efforts"]]), json!([["low", "medium"], ["low", "medium", "high", "xhigh", "max", "ultra"]]));
    // nobody chose an effort: the one the program says it runs with
    assert_eq!(json!([first["provider"], first["effort"]]), json!(["codex", "medium"]));
    let entry = conn.session(&sid);
    assert!(entry["effort"] == "medium" && entry.get("chosen_effort").is_none(), "{entry}");
    // the commands the host carries out, and no skill that is switched off
    let commands = wait_for(|| Some(choices(&mut conn, &sid)["commands"].take()).filter(|all| all.as_array().is_some_and(|all| !all.is_empty())));
    assert_eq!(commands.as_array().unwrap().iter().map(|c| text(&c["insert"])).collect::<Vec<_>>(), ["/goal", "/compact", "$draw"]);
    conn.ok(input(&sid, generation, "c1", "hello"));
    let given = turn(&folder, 1);
    assert!(given.get("model").is_none() && given.get("effort").is_none(), "nothing was chosen: {given}");
    until_idle(&mut conn, &sid);
    for bad in [json!({"model": "nowhere"}), json!({"model": "sim-mini", "effort": "high"}), json!({"effort": "turbo"})] {
        assert_eq!(conn.refused(choice(&sid, generation, bad.clone())), "option_unavailable", "{bad}");
    }
    assert_eq!(on(&valid(&mut conn, choice(&sid, generation, json!({"model": "sim-mini", "effort": "medium"})))), json!(["sim-mini", "medium"]));
    conn.ok(input(&sid, generation, "c2", "again"));
    assert_eq!(on(&turn(&folder, 2)), json!(["sim-mini", "medium"]));
    until_idle(&mut conn, &sid);
    assert_eq!(valid(&mut conn, choice(&sid, generation, json!({"effort": "low"})))["effort"], "low", "an effort alone is for the model it runs on");

    // chosen while a turn runs: the turn after it carries it
    conn.ok(input(&sid, generation, "c3", "stall"));
    wait_until(|| choices(&mut conn, &sid)["busy"] == true);
    let next = json!({"model": "sim-large", "effort": "high"});
    assert_eq!(valid(&mut conn, choice(&sid, generation, next.clone()))["chosen_next"], next);
    assert_eq!(conn.session(&sid)["chosen_model"], "sim-mini", "what runs now is said as it is");
    std::fs::write(folder.join("codex_received.txt.end"), "").unwrap();
    wait_until(|| {
        let now = conn.session(&sid);
        now["activity"] == "idle" && now.get("chosen_next").is_none()
    });
    conn.ok(input(&sid, generation, "c4", "after"));
    assert_eq!(on(&turn(&folder, 4)), json!(["sim-large", "high"]));
}

/// A Codex session of a host that ended.
fn left_behind(folder: &Folder) -> (String, i64) {
    let run = host_of(folder, "codex");
    let mut conn = run.conn();
    let made = new_session(&mut conn, "codex", json!({"mode": "auto"}));
    known(folder, &made.0);
    made
}

#[test]
fn a_codex_session_without_a_program_shows_what_is_offered_and_its_choice_is_there_after_one_more_start() {
    let folder = Folder::new();
    let (sid, generation) = left_behind(&folder);
    let run = host_of(&folder, "codex");
    let mut conn = run.conn();
    assert_eq!(conn.session(&sid)["state"], "disconnected");
    let before = lists_asked(&folder);
    let said = choices(&mut conn, &sid);
    assert_eq!((models(&said), &said["ready"]), (vec!["sim-large", "sim-mini"], &json!(true)));
    assert_eq!(lists_asked(&folder), before + 1, "asked once, by the host for itself");
    choices(&mut conn, &sid);
    assert_eq!(lists_asked(&folder), before + 1, "and kept");
    assert_eq!(on(&valid(&mut conn, choice(&sid, generation, json!({"model": "sim-mini", "effort": "medium"})))), json!(["sim-mini", "medium"]));
    assert_eq!(conn.refused(choice(&sid, generation, json!({"model": "sim-mini", "effort": "high"}))), "option_unavailable", "the efforts are the ones of the model");
    assert_eq!(valid(&mut conn, choice(&sid, generation, json!({"model": "sim-large", "effort": "ultra"})))["effort"], "ultra");
    drop((conn, run));

    let run = host_of(&folder, "codex");
    let mut conn = run.conn();
    let entry = conn.session(&sid);
    assert_eq!(json!([entry["chosen_model"], entry["chosen_effort"]]), json!(["sim-large", "ultra"]));
    let back = conn.ok(json!({"op": "session.resume", "session": sid, "generation": generation}));
    conn.ok(input(&sid, back["generation"].as_i64().unwrap(), "after", "hello"));
    assert_eq!(on(&turn(&folder, 1)), json!(["sim-large", "ultra"]));
}

#[test]
fn what_a_live_codex_session_was_told_is_shown_for_one_without_a_program_and_the_program_is_not_asked_again() {
    let folder = Folder::new();
    let (sid, _) = left_behind(&folder);
    let run = host_of(&folder, "codex");
    let mut conn = run.conn();
    assert_eq!(conn.session(&sid)["state"], "disconnected");
    let (live, _) = new_session(&mut conn, "codex", json!({"mode": "auto"}));
    let said = ready(&mut conn, &live);
    assert_eq!(said["source"], "program");
    let before = lists_asked(&folder);
    let shown = choices(&mut conn, &sid);
    assert_eq!((models(&shown), &shown["source"]), (models(&said), &json!("asked")));
    assert_eq!(lists_asked(&folder), before);
}

/// What agy was asked to change: the option and its value.
fn options(folder: &Folder) -> Vec<(String, String)> {
    let all = calls(folder, "agy", "session/set_config_option");
    assert!(all.iter().all(|p| !text(&p["sessionId"]).is_empty()));
    all.iter().map(|p| (text(&p["configId"]).to_string(), text(&p["value"]).to_string())).collect()
}

#[test]
fn an_agy_session_switches_its_model_and_then_its_level_and_a_prompt_runs_on_them() {
    let folder = Folder::new();
    let run = host_of(&folder, "agy");
    let mut conn = run.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work"), "mode": "auto"}));
    let first = ready(&mut conn, &sid);
    let offered: Vec<_> = first["models"].as_array().unwrap().iter().map(|m| json!([m["id"], m["efforts"]])).collect();
    assert_eq!(offered, [json!(["gemini-4-neon", ["low", "medium", "high", "xhigh"]]), json!(["gemini-4-carbon", ["low", "medium", "high"]]), json!(["gpt-sim-fixed", []])]);
    assert_eq!(json!([first["provider"], first["model"], first["effort"]]), json!(["agy", "gemini-4-neon", "high"]));
    for bad in [json!({"model": "gemini-4-carbon", "effort": "xhigh"}), json!({"model": "nowhere"})] {
        assert_eq!(conn.refused(choice(&sid, generation, bad.clone())), "option_unavailable", "{bad}");
    }
    assert!(options(&folder).is_empty(), "a refused choice is not sent");
    let of = |conn: &mut Conn, more: Value| on(&valid(conn, choice(&sid, generation, more)));
    assert_eq!(of(&mut conn, json!({"model": "gemini-4-carbon", "effort": "low"})), json!(["gemini-4-carbon", "low"]));
    // the entry of the session says what the program runs on, as the program says it
    assert_eq!(conn.session(&sid)["model"], "gemini-4-carbon-low");
    assert_eq!(options(&folder), [("model".into(), "gemini-4-carbon".into()), ("thought_level".into(), "low".into())], "the model first");
    let record = lines(&run.log, &sid);
    for line in ["[model: gemini-4-carbon]", "[effort: low]"] {
        assert_eq!(record.iter().filter(|l| *l == line).count(), 1, "{record:?}");
    }
    conn.ok(input(&sid, generation, "p1", "model?"));
    until_said(&run.log, &sid, "on: gemini-4-carbon/low");
    until_idle(&mut conn, &sid);
    assert_eq!(of(&mut conn, json!({"effort": "medium"}))[1], "medium");
    assert_eq!(conn.session(&sid)["model"], "gemini-4-carbon-medium");
    // a model of one fixed level: the program drops the level, and the answer says so
    assert_eq!(of(&mut conn, json!({"model": "gpt-sim-fixed"})), json!(["gpt-sim-fixed", null]));
    assert_eq!(conn.session(&sid)["model"], "gpt-sim-fixed");
    assert_eq!(conn.refused(choice(&sid, generation, json!({"effort": "low"}))), "option_unavailable");
}

#[test]
fn a_choice_made_in_a_turn_of_agy_is_kept_and_the_program_is_told_when_the_turn_is_over() {
    let folder = Folder::new();
    let run = host_of(&folder, "agy");
    let mut conn = run.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work"), "mode": "auto"}));
    ready(&mut conn, &sid);
    conn.ok(input(&sid, generation, "s1", "stall"));
    texts_of(&run.log, &sid, "stalling");
    assert_eq!(valid(&mut conn, choice(&sid, generation, json!({"effort": "low"})))["chosen_next"], json!({"effort": "low"}));
    assert!(options(&folder).is_empty());
    std::fs::write(folder.join("agy_received.txt.end"), "").unwrap();
    wait_until(|| {
        let now = conn.session(&sid);
        now["activity"] == "idle" && now.get("chosen_next").is_none()
    });
    assert_eq!(options(&folder).iter().map(|(_, value)| value.as_str()).collect::<Vec<_>>(), ["low"]);
    assert_eq!(choices(&mut conn, &sid)["effort"], "low");
}
