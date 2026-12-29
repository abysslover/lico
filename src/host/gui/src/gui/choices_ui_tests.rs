//! The window of the model and the effort (`M25-P14b`): what the host's body becomes, the words of a typed command, the cursor, the sentences, and the two calls to the host, tried against a host that
//! answers from a script (never a real program).

use std::io::{BufRead, BufReader, Write};
use lico_os::unix::net::UnixListener;

use serde_json::{json, Value};

use super::super::super::scroll_oracle::app;
use super::super::super::ui::Row;
use super::*;

fn offer(id: &str, name: &str, efforts: &[&str]) -> Value {
    json!({"id": id, "name": name, "efforts": efforts})
}

/// The body a host sends for a session of three models, the first two with four efforts and the third with none.
fn body(model: Value, effort: Value, ready: bool, busy: bool) -> Value {
    json!({
        "ok": 1, "session": "session-s0", "generation": 3, "provider": "claude", "ready": ready, "busy": busy, "model": model, "effort": effort,
        "models": [offer("default", "Default", &["low", "medium", "high", "xhigh"]), offer("opus", "Opus", &["low", "medium", "high", "xhigh"]), offer("haiku", "Haiku", &[])],
        "efforts": ["low", "medium", "high", "xhigh"],
    })
}

fn absorbed(model: &str, effort: Option<&str>, ready: bool, busy: bool) -> Choices {
    let mut c = Choices::asking("session-s0", 1, "claude", Group::Model, None);
    c.absorb(&body(json!(model), json!(effort), ready, busy));
    c
}

#[test]
fn the_two_commands_are_taken_alone_or_with_a_word_and_nothing_else_is() {
    assert_eq!(parse_slash("/model"), Some((Group::Model, None)));
    assert_eq!(parse_slash("/effort"), Some((Group::Effort, None)));
    assert_eq!(parse_slash("  /model  "), Some((Group::Model, None)), "spaces round it do not matter");
    assert_eq!(parse_slash("/model sonnet"), Some((Group::Model, Some("sonnet".into()))));
    assert_eq!(parse_slash("/effort  high "), Some((Group::Effort, Some("high".into()))));
    assert_eq!(parse_slash("/model Gemini 4 Neon"), Some((Group::Model, Some("Gemini 4 Neon".into()))), "a name of several words is one word");
    for other in ["", "model", "/models", "/modelx", "/Model", "/effortful", "hello /model", "please /effort high", "/rename x", "/"] {
        assert_eq!(parse_slash(other), None, "{other:?}");
    }
}

#[test]
fn a_command_over_more_than_one_line_is_a_message_and_a_long_word_is_cut_at_eighty_characters() {
    assert_eq!(parse_slash("/model\nsonnet"), None);
    assert_eq!(parse_slash("/model sonnet\nand more"), None);
    let long = format!("/model {}", "é".repeat(200));
    assert_eq!(parse_slash(&long).unwrap().1.unwrap().chars().count(), 80, "characters, not bytes");
}

#[test]
fn the_hosts_body_becomes_the_state_and_the_cursors_stand_on_what_runs_now() {
    let c = absorbed("opus", Some("high"), true, false);
    assert_eq!((c.generation, c.ready, c.busy), (3, true, false), "the generation is the host's");
    assert_eq!((c.model.as_str(), c.effort.as_str()), ("opus", "high"));
    assert_eq!((c.models.len(), c.efforts.len()), (3, 4));
    assert_eq!((c.model_at, c.effort_at), (1, 2), "the cursors are on the model and the effort that run");
    assert_eq!(c.models[2], Offer { id: "haiku".into(), name: "Haiku".into(), efforts: vec![] });
}

#[test]
fn no_model_and_no_effort_in_the_body_is_the_programs_own_choice_and_the_cursors_stand_on_the_first() {
    let mut c = Choices::asking("session-s0", 1, "agy", Group::Model, None);
    c.absorb(&body(Value::Null, Value::Null, true, false));
    assert_eq!((c.model.as_str(), c.effort.as_str(), c.model_at, c.effort_at), ("", "", 0, 0));
    assert!(c.lines()[0].contains("the program's own choice"), "{:?}", c.lines());
    assert!(c.view().cards.iter().all(|k| !k.current) && c.view().levels.iter().all(|l| !l.current), "nothing is marked as running");
}

#[test]
fn a_model_with_a_name_missing_is_shown_by_its_id_and_a_model_with_no_id_is_left_out() {
    let mut c = Choices::asking("s", 1, "codex", Group::Model, None);
    c.absorb(&json!({"ok": 1, "ready": true, "busy": false, "models": [{"id": "gpt-x", "efforts": ["low"]}, {"name": "No id"}, {"id": "gpt-y", "name": ""}], "efforts": ["low"]}));
    assert_eq!(c.models.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["gpt-x", "gpt-y"]);
}

#[test]
fn an_effort_the_model_does_not_take_is_not_enabled_and_nothing_is_while_the_program_has_not_said() {
    let v = absorbed("haiku", Some("low"), true, false).view();
    assert!(v.cards.iter().all(|k| k.enabled), "the models can be chosen");
    assert!(v.levels.iter().all(|l| !l.enabled), "Haiku takes no effort: every picture is grey");
    let v = absorbed("opus", None, true, false).view();
    assert!(v.levels.iter().all(|l| l.enabled));
    for (ready, busy) in [(true, true), (false, false)] {
        let v = absorbed("opus", None, ready, busy).view();
        assert!(v.cards.iter().all(|k| k.enabled == ready) && v.levels.iter().all(|l| l.enabled == ready), "a turn that runs stops no choice: ready {ready}, busy {busy}");
    }
}

#[test]
fn the_effort_pictures_are_one_to_n_bars_of_n_and_the_one_that_runs_and_the_one_the_keys_are_on_are_told() {
    let mut c = absorbed("opus", Some("medium"), true, false);
    c.group = Group::Effort;
    c.effort_at = 3;
    let v = c.view();
    assert_eq!(v.levels.iter().map(|l| (l.lit, l.of)).collect::<Vec<_>>(), [(1, 4), (2, 4), (3, 4), (4, 4)]);
    assert_eq!(v.levels.iter().map(|l| (l.current, l.focused)).collect::<Vec<_>>(), [(false, false), (true, false), (false, false), (false, true)]);
    assert!(v.cards.iter().all(|k| !k.focused), "the keys are on one row");
}

#[test]
fn the_cursor_moves_inside_its_row_and_stops_at_the_ends_and_tab_goes_to_the_other_row() {
    let mut c = absorbed("default", None, true, false);
    c.step(-1);
    assert_eq!(c.model_at, 0, "no wrap at the start");
    c.step(5);
    assert_eq!(c.model_at, 2, "none past the last");
    c.switch_group();
    assert_eq!(c.group, Group::Effort);
    c.step(9);
    assert_eq!(c.effort_at, 3);
    assert_eq!(c.model_at, 2, "the other row keeps its place");
    c.switch_group();
    assert_eq!(c.group, Group::Model);
}

#[test]
fn a_row_has_as_many_places_as_it_has_models_and_at_most_eight_pictures_of_efforts() {
    let c = absorbed("default", None, true, false);
    assert_eq!((c.count(Group::Model), c.count(Group::Effort)), (3, 4));
    let mut nine = c.clone();
    nine.efforts = (0..9).map(|i| format!("e{i}")).collect();
    assert_eq!(nine.count(Group::Effort), 8, "a ninth picture is never drawn, so it has no place");
    assert_eq!(nine.view().levels.len(), 8, "the view holds eight pictures and no more");
    nine.group = Group::Effort;
    nine.step(20);
    assert_eq!(nine.effort_at, 7, "and the cursor does not go to it");
    assert_eq!(Choices::default().count(Group::Model), 0);
}

#[test]
fn a_row_with_nothing_in_it_does_not_take_the_keys_and_the_others_stay_where_they_are() {
    let mut c = Choices::asking("s", 1, "agy", Group::Model, None);
    c.absorb(&json!({"ok": 1, "ready": true, "busy": false, "models": [offer("a", "A", &[])], "efforts": []}));
    c.switch_group();
    assert_eq!(c.group, Group::Model, "no efforts to be on");
    c.step(1);
    assert_eq!(c.model_at, 0);
    let mut none = Choices::asking("s", 1, "agy", Group::Effort, None);
    none.absorb(&json!({"ok": 1, "ready": true, "busy": false, "models": [], "efforts": []}));
    none.step(1);
    none.switch_group();
    assert_eq!((none.model_at, none.effort_at), (0, 0), "an empty list is never indexed");
    assert!(none.view().cards.is_empty());
    // the keys were on the efforts when the answer came and the program has none: they go back to the models
    let mut lost = Choices::asking("s", 1, "agy", Group::Effort, None);
    lost.absorb(&json!({"ok": 1, "ready": true, "busy": false, "models": [offer("a", "A", &[])], "efforts": []}));
    assert_eq!(lost.group, Group::Model, "no efforts to be on");
    let mut kept = Choices::asking("s", 1, "agy", Group::Effort, None);
    kept.absorb(&json!({"ok": 1, "ready": true, "busy": false, "models": [offer("a", "A", &["low"])], "efforts": ["low"]}));
    assert_eq!(kept.group, Group::Effort, "the row that has pictures keeps the keys");
}

fn many(n: usize) -> Choices {
    let models: Vec<Value> = (0..n).map(|i| offer(&format!("m{i}"), &format!("Model {i}"), &["low"])).collect();
    let mut c = Choices::asking("s", 1, "agy", Group::Model, None);
    c.absorb(&json!({"ok": 1, "ready": true, "busy": false, "model": "m0", "models": models, "efforts": ["low"]}));
    c
}

#[test]
fn thirteen_models_are_two_pages_and_the_page_is_the_one_the_cursor_is_on() {
    let mut c = many(13);
    let v = c.view();
    assert_eq!((v.cards.len(), v.page, v.cards[0].index, v.cards[11].index), (12, (1, 2), 0, 11));
    c.step(12);
    let v = c.view();
    assert_eq!((v.cards.len(), v.page, v.cards[0].index), (1, (2, 2), 12));
    assert!(v.cards[0].focused && !v.cards[0].current, "the card the keys are on is on the page");
    assert!(c.lines().iter().any(|l| l.contains("page 2 of 2")), "{:?}", c.lines());
    assert_eq!(many(12).view().page, (1, 1));
    assert!(!many(12).lines().iter().any(|l| l.contains("page")), "one page needs no page line");
}

#[test]
fn the_cards_are_in_one_column_up_to_three_two_up_to_eight_and_three_after_that() {
    assert_eq!((0..=12).map(card_cols).collect::<Vec<_>>(), [1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3]);
}

#[test]
fn the_lines_name_each_model_and_effort_with_a_number_and_mark_the_cursor_and_what_runs() {
    let mut c = absorbed("opus", Some("medium"), true, false);
    assert_eq!(
        c.lines(),
        ["Model: Opus", "  1  Default", "> 2  Opus  (now)", "  3  Haiku", "Effort: medium", "  1  low", "  2  medium  (now)", "  3  high", "  4  xhigh"].map(String::from),
        "the model's row has the keys, on the model that runs; the numbers are the keys of the digits"
    );
    c.group = Group::Effort;
    assert!(c.lines().iter().any(|l| l == "> 2  medium  (now)") && c.lines().iter().any(|l| l == "  2  Opus  (now)"), "the mark moves to the row the keys are on: {:?}", c.lines());
    let h = absorbed("haiku", Some("low"), true, false);
    assert!(h.lines().iter().any(|l| l.contains("low") && l.contains("this model does not take it")), "{:?}", h.lines());
    assert!(!absorbed("haiku", None, false, false).lines().iter().any(|l| l.contains("does not take")), "while nothing can be switched the line says nothing of it");
}

#[test]
fn the_band_holds_the_text_and_the_room_the_pictures_need_whichever_is_more() {
    let c = absorbed("opus", None, true, false);
    let (rows, text) = (c.view().cards.len().div_ceil(card_cols(3)), c.lines().len());
    assert_eq!(c.band_lines(), (LABEL_LINES + CARD_ROW_LINES * rows + LABEL_LINES + TILE_LINES).max(text));
    assert_eq!(c.band_lines(), 1 + 2 * 3 + 1 + 6, "three cards in one column, two rows of lines each");
    let mut bare = Choices::asking("s", 1, "agy", Group::Model, None);
    bare.absorb(&json!({"ok": 1, "ready": true, "busy": false, "models": [offer("a", "A", &[]), offer("b", "B", &[])], "efforts": []}));
    assert_eq!(bare.band_lines(), 1 + 2 * 2, "no efforts: no label and no pictures for them");
    assert!(many(12).band_lines() >= many(12).lines().len(), "the text is never longer than the band");
}

#[test]
fn what_stops_a_switch_is_said_in_a_sentence_and_nothing_is_said_when_it_can_be_done() {
    assert!(absorbed("opus", None, false, false).why_not().unwrap().contains("not said what it offers"));
    assert_eq!(absorbed("opus", None, true, true).why_not(), None, "what is chosen while a turn runs waits for its end");
    assert!(Choices::asking("s", 1, "agy", Group::Model, None).why_not().is_some(), "before the answer there is nothing to switch");
    let mut none = Choices::asking("s", 1, "agy", Group::Model, None);
    none.absorb(&json!({"ok": 1, "ready": true, "busy": false, "models": [], "efforts": []}));
    assert!(none.why_not().unwrap().contains("offers nothing"));
    assert_eq!(absorbed("opus", None, true, false).why_not(), None);
}

#[test]
fn each_word_of_the_host_has_a_sentence_and_another_one_has_the_words_of_the_table() {
    for (word, part) in [("busy", "turn is running"), ("stale_generation", "started again"), ("option_unavailable", "does not offer"), ("session_exited", "has ended"), ("session_disconnected", "not connected"), ("unknown_session", "is gone"), ("host_timeout", "did not answer"), ("host_unreachable", "did not answer")] {
        assert!(error_sentence(word).contains(part), "{word}: {}", error_sentence(word));
    }
    assert_eq!(error_sentence("bad_request"), "Not changed: Lico could not carry that out as it was asked.");
}

// the window with a host that answers from a script

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("lico-choices-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A host that answers each connection with the next reply and keeps what it was asked; one that is not asked within three seconds stops waiting.
fn fake_host(name: &str, replies: Vec<Value>) -> (String, std::thread::JoinHandle<Vec<Value>>) {
    let path = dir(name).join("h.sock");
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let handle = std::thread::spawn(move || {
        let mut asked = Vec::new();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
        for reply in replies {
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(_) if std::time::Instant::now() < end => std::thread::sleep(std::time::Duration::from_millis(5)),
                    Err(_) => return asked,
                }
            };
            stream.set_nonblocking(false).unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            asked.push(serde_json::from_str(&line).unwrap());
            (&stream).write_all(format!("{reply}\n").as_bytes()).unwrap();
        }
        asked
    });
    (path.to_string_lossy().into_owned(), handle)
}

fn window(provider: &str, state: &str, socket: &str) -> crate::gui::App {
    let mut a = app(1.0, false);
    a.socket = socket.into();
    a.ui.rows = vec![Row { session: "session-s0".into(), provider: provider.into(), state: state.into(), generation: 3, ..Default::default() }];
    a
}

fn choices(a: &crate::gui::App) -> &Choices {
    a.ui.panel.as_ref().and_then(|p| p.choices.as_ref()).expect("the window is open")
}

#[test]
fn opening_asks_the_host_what_the_session_offers_and_shows_it() {
    let (socket, host) = fake_host("open", vec![body(json!("opus"), json!("high"), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Model, None);
    assert_eq!(a.ui.panel.as_ref().unwrap().step, Step::Choices);
    let c = choices(&a);
    assert_eq!((c.models.len(), c.model.as_str(), c.loading, c.sentence.as_str()), (3, "opus", false, ""));
    assert_eq!(host.join().unwrap(), [json!({"op": "session.choices", "session": "session-s0"})]);
    let (title, lines) = a.panel_view().unwrap();
    assert_eq!(title, "Model and effort: claude");
    let band = choices(&a).band_lines();
    assert_eq!(lines.len(), band + 1, "the band and the line of the keys (no sentence)");
    assert!(lines[band].starts_with("Tab  the other row"), "{:?}", lines[band]);
    assert!(lines.iter().filter(|l| l.as_str() == " ").count() >= 3, "blank lines hold the room for the pictures: {lines:?}");
}

#[test]
fn a_card_asks_the_host_to_choose_that_model_with_the_generation_and_then_says_it() {
    let (socket, host) = fake_host("pick", vec![body(json!("default"), json!(null), true, false), body(json!("opus"), json!(null), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Model, None);
    a.choices_click_at(Group::Model, 1);
    assert_eq!(host.join().unwrap()[1], json!({"op": "session.choose", "session": "session-s0", "generation": 3, "model": "opus"}));
    let c = choices(&a);
    assert_eq!((c.model.as_str(), c.sentence.as_str(), c.loading), ("opus", "Now on Opus.", false));
    assert_eq!(c.model_at, 1);
}

#[test]
fn an_effort_picture_asks_for_the_effort_only_and_says_it() {
    let (socket, host) = fake_host("effort", vec![body(json!("opus"), json!("low"), true, false), body(json!("opus"), json!("high"), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Effort, None);
    assert_eq!(choices(&a).group, Group::Effort, "the command that was typed names the row the keys start on");
    a.choices_click_at(Group::Effort, 2);
    let asked = host.join().unwrap();
    assert_eq!(asked[1], json!({"op": "session.choose", "session": "session-s0", "generation": 3, "effort": "high"}));
    assert_eq!(choices(&a).sentence, "Effort is now high.");
}

#[test]
fn what_already_runs_is_not_asked_again_and_says_so() {
    let (socket, host) = fake_host("same", vec![body(json!("opus"), json!("high"), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Model, None);
    a.choices_click_at(Group::Model, 1);
    assert_eq!(choices(&a).sentence, "Already on Opus.");
    a.choices_click_at(Group::Effort, 2);
    assert_eq!(choices(&a).sentence, "Effort is already high.");
    assert_eq!(host.join().unwrap().len(), 1, "no second question reached the host");
}

#[test]
fn a_model_that_runs_by_a_name_the_program_does_not_list_has_a_card_and_takes_the_efforts_the_host_takes() {
    let listed = |provider: &str, model: Value| {
        let mut c = Choices::asking("session-s0", 1, provider, Group::Effort, None);
        c.absorb(&body(model, json!("max"), true, false));
        c
    };
    let v = listed("claude", json!("claude-opus-5-6")).view();
    assert_eq!(v.cards.iter().map(|k| (k.name.as_str(), k.current)).collect::<Vec<_>>(), [("Default", false), ("Opus", false), ("Haiku", false), ("claude-opus-5-6", true)]);
    for (provider, model) in [("claude", json!("claude-opus-5-6")), ("claude", Value::Null), ("codex", json!("gpt-of-tomorrow")), ("agy", Value::Null)] {
        assert!(listed(provider, model.clone()).view().levels.iter().all(|l| l.enabled), "{provider} {model}");
    }
    assert_eq!(listed("claude", Value::Null).models.len(), 3, "a session with no model of its own gets no card for it");

    let runs = |effort: &str| body(json!("claude-opus-5-6"), json!(effort), true, false);
    let (socket, host) = fake_host("unlisted", vec![runs("high"), runs("xhigh")]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Effort, None);
    a.choices_click_at(Group::Effort, 3);
    assert_eq!(host.join().unwrap()[1], json!({"op": "session.choose", "session": "session-s0", "generation": 3, "effort": "xhigh"}));
    assert_eq!((choices(&a).sentence.as_str(), choices(&a).models.len()), ("Effort is now xhigh.", 4), "and there is one card for it, not one for each answer");
}

#[test]
fn an_effort_the_model_does_not_take_is_not_asked_and_the_sentence_says_which() {
    let (socket, host) = fake_host("grey", vec![body(json!("haiku"), json!(null), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Model, None);
    a.choices_click_at(Group::Effort, 1);
    assert_eq!(choices(&a).sentence, "Haiku does not take the effort medium.");
    assert_eq!(host.join().unwrap().len(), 1);
}

#[test]
fn a_session_whose_program_has_not_said_what_it_offers_asks_nothing_and_a_click_on_a_grey_card_says_why() {
    for (ready, busy, part) in [(false, true, "not said what it offers"), (false, false, "not said what it offers")] {
        let (socket, host) = fake_host("busy", vec![body(json!("opus"), json!(null), ready, busy)]);
        let mut a = window("claude", "running", &socket);
        a.choices_open(Group::Model, None);
        assert!(choices(&a).sentence.contains(part), "{}", choices(&a).sentence);
        a.choices_click_at(Group::Model, 0);
        assert!(choices(&a).sentence.contains(part));
        assert_eq!(host.join().unwrap().len(), 1, "ready {ready}, busy {busy}");
    }
}

#[test]
fn a_refusal_of_the_host_is_a_sentence_and_changes_nothing() {
    let (socket, host) = fake_host("refused", vec![body(json!("default"), json!(null), true, false), json!({"ok": 0, "error": "busy"})]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Model, None);
    a.choices_click_at(Group::Model, 1);
    host.join().unwrap();
    let c = choices(&a);
    assert_eq!((c.model.as_str(), c.loading), ("default", false));
    assert!(c.sentence.contains("turn is running"), "{}", c.sentence);
}

#[test]
fn a_host_that_is_not_there_is_a_sentence_and_the_window_stays_open() {
    let mut a = window("claude", "running", "/nonexistent/lico.sock");
    a.choices_open(Group::Model, None);
    assert_eq!(a.ui.panel.as_ref().unwrap().step, Step::Choices);
    assert!(choices(&a).sentence.contains("did not answer") && !choices(&a).loading, "{}", choices(&a).sentence);
}

#[test]
fn a_word_after_the_command_switches_to_the_model_of_that_name_or_id_whatever_the_case() {
    for word in ["opus", "OPUS", "Opus"] {
        let (socket, host) = fake_host("word", vec![body(json!("default"), json!(null), true, false), body(json!("opus"), json!(null), true, false)]);
        let mut a = window("claude", "running", &socket);
        a.choices_open(Group::Model, Some(word.into()));
        let asked = host.join().unwrap();
        assert_eq!(asked[1]["model"], "opus", "{word}");
        assert_eq!(choices(&a).sentence, "Now on Opus.");
    }
}

#[test]
fn a_word_that_is_only_the_name_of_a_model_and_not_its_id_still_finds_it() {
    let named = json!({
        "ok": 1, "session": "session-s0", "generation": 3, "provider": "agy", "ready": true, "busy": false, "model": "m1", "effort": null,
        "models": [offer("m1", "Gemini Neon", &[]), offer("m2", "Gemini Dusk", &[])], "efforts": [],
    });
    let mut after = named.clone();
    after["model"] = json!("m2");
    let (socket, host) = fake_host("byname", vec![named, after]);
    let mut a = window("agy", "running", &socket);
    a.choices_open(Group::Model, Some("gemini DUSK".into()));
    assert_eq!(host.join().unwrap()[1]["model"], "m2", "the id is m2, the word was its name");
    assert_eq!(choices(&a).sentence, "Now on Gemini Dusk.");
}

#[test]
fn a_pick_while_the_window_still_waits_for_the_host_asks_nothing() {
    let (socket, host) = fake_host("loading", vec![body(json!("default"), json!(null), true, false), body(json!("opus"), json!(null), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Model, None);
    a.ui.panel.as_mut().and_then(|p| p.choices.as_mut()).unwrap().loading = true;
    a.choices_click_at(Group::Model, 1);
    assert_eq!(choices(&a).model, "default", "nothing changed");
    assert!(choices(&a).loading, "and the call that was on its way is still the only one");
    assert_eq!(host.join().unwrap().len(), 1, "no second question reached the host");
}

#[test]
fn a_word_the_program_does_not_offer_leaves_the_window_open_with_a_sentence_and_asks_nothing_more() {
    let (socket, host) = fake_host("noword", vec![body(json!("default"), json!(null), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Model, Some("gpt-9".into()));
    assert_eq!(choices(&a).sentence, "The program does not offer \"gpt-9\" as a model.");
    assert!(choices(&a).want.is_none(), "the word is used once");
    assert_eq!(host.join().unwrap().len(), 1);
}

#[test]
fn an_effort_word_switches_the_effort_and_one_the_program_does_not_have_does_not() {
    let (socket, host) = fake_host("effortword", vec![body(json!("opus"), json!("low"), true, false), body(json!("opus"), json!("xhigh"), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Effort, Some("XHigh".into()));
    assert_eq!(host.join().unwrap()[1]["effort"], "xhigh");
    let (socket, host) = fake_host("effortword2", vec![body(json!("opus"), json!("low"), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Effort, Some("max".into()));
    assert_eq!(choices(&a).sentence, "The program does not offer \"max\" as an effort.");
    assert_eq!(host.join().unwrap().len(), 1);
}

#[test]
fn a_session_that_has_no_model_to_switch_opens_nothing_and_says_why_on_the_bottom_line() {
    for (provider, state, part) in [("terminal", "running", "only a Claude, Codex or agy"), ("local", "running", "only a Claude, Codex or agy"), ("", "running", "only a Claude, Codex or agy"), ("claude", "exited", "has ended")] {
        let mut a = window(provider, state, "/nonexistent/lico.sock");
        a.choices_open(Group::Model, None);
        assert!(a.ui.panel.is_none(), "{provider} {state}");
        let flash = a.ui.flash.clone().unwrap();
        assert!(flash.starts_with("Model and effort: ") && flash.contains(part), "{flash}");
    }
    let mut none = app(1.0, false);
    none.ui.rows.clear();
    none.choices_open(Group::Model, None);
    assert!(none.ui.panel.is_none() && none.ui.flash.as_deref() == Some("Model and effort: no session is open."));
}

#[test]
fn the_window_is_on_its_own_step_and_the_draft_that_was_typed_comes_back_when_it_closes() {
    let (socket, _host) = fake_host("draft", vec![body(json!("opus"), json!(null), true, false)]);
    let mut a = window("claude", "running", &socket);
    a.ed.put("half a thought");
    a.choices_open(Group::Model, None);
    assert!(a.ed.text().is_empty(), "the input line is the window's while it is open");
    a.panel_close();
    assert_eq!(a.ed.text(), "half a thought");
}

#[test]
fn an_answer_of_an_older_request_is_not_taken_and_neither_is_one_for_a_window_that_was_closed() {
    let mut a = window("claude", "running", "/nonexistent/lico.sock");
    a.choices_open(Group::Model, None);
    a.ui.panel.as_mut().unwrap().choices.as_mut().unwrap().latest = 7;
    a.on_choices_async(6, body(json!("opus"), json!(null), true, false));
    assert_eq!(choices(&a).model, "", "request 6 is older than 7");
    a.on_choices_async(7, body(json!("opus"), json!(null), true, false));
    assert_eq!(choices(&a).model, "opus");
    a.panel_close();
    a.on_choices_async(7, body(json!("haiku"), json!(null), true, false)); // nothing to take it
    assert!(a.ui.panel.is_none());
}

#[test]
fn the_dump_is_null_off_the_window_and_says_the_lists_and_the_sentence_on_it() {
    let (socket, _host) = fake_host("dump", vec![body(json!("opus"), json!("high"), true, false)]);
    let mut a = window("claude", "running", &socket);
    assert!(a.choices_json().is_null() && a.panel_json().is_null());
    a.choices_open(Group::Model, None);
    let j = a.choices_json();
    assert_eq!((j["provider"].as_str(), j["model"].as_str(), j["effort"].as_str(), j["group"].as_str(), j["pictured"].as_bool()), (Some("claude"), Some("opus"), Some("high"), Some("model"), Some(false)));
    assert_eq!(j["ids"], json!(["default", "opus", "haiku"]));
    assert_eq!(j["models"][1]["current"], true);
    assert_eq!((j["efforts"][2]["lit"].as_u64(), j["efforts"][2]["of"].as_u64(), j["efforts"][2]["current"].as_bool()), (Some(3), Some(4), Some(true)));
    assert_eq!(a.panel_json()["choices"], j, "the window's dump carries it");
}

#[test]
fn the_menu_offers_the_window_for_a_session_that_has_one_and_says_why_not_for_the_others() {
    let line = |a: &crate::gui::App| a.menu_entries(1).into_iter().find(|e| e.label == "Model and effort...").map(|e| (e.key, e.reason));
    let mut a = window("claude", "running", "");
    assert_eq!(line(&a), Some(("/model", None)));
    a.ui.rows[0].provider = "local".into();
    assert!(line(&a).unwrap().1.unwrap().contains("only a Claude, Codex or agy"));
    a.ui.rows[0].provider = "agy".into();
    a.ui.rows[0].state = "exited".into();
    assert_eq!(line(&a).unwrap().1, Some("the session has ended"));
    a.ui.rows[0].state = "running".into();
    a.panel_open(Step::Keys);
    assert_eq!(line(&a).unwrap().1, Some("close the open panel first"));
}

#[test]
fn the_command_typed_in_the_chat_of_an_agent_opens_the_window_and_is_not_sent() {
    let (socket, host) = fake_host("slash", vec![body(json!("opus"), json!(null), true, false)]);
    let mut a = window("codex", "running", &socket);
    a.ed.put("/model");
    a.send_draft();
    assert_eq!(a.ui.panel.as_ref().map(|p| p.step), Some(Step::Choices));
    assert!(a.ed.text().is_empty());
    assert_eq!(host.join().unwrap(), [json!({"op": "session.choices", "session": "session-s0"})], "only the question about the choices reached the host: nothing was sent as a message");
}

#[test]
fn the_command_typed_in_a_terminal_or_a_local_session_is_left_to_be_sent_as_it_is() {
    for provider in ["terminal", "local"] {
        let mut a = window(provider, "running", "/nonexistent/lico.sock");
        a.ed.put("/model");
        a.send_draft();
        assert!(a.ui.panel.is_none(), "{provider}: the window does not open");
        assert!(!a.ui.flash.as_deref().unwrap_or("").starts_with("Model and effort"), "{provider}: the text was taken as a command and told so: {:?}", a.ui.flash);
    }
}

// the two roles of an Orchestrator of agy (`choices_roles.rs`, `M31-P07b`)

/// The body a host sends for a session of agy on an Orchestrator: two models a role can be (one with two levels, one with none) and what the settings hold for the two roles.
fn orchestrator(planner: Value, executor: Value) -> Value {
    json!({
        "ok": 1, "session": "session-s0", "generation": 3, "provider": "agy", "ready": true, "busy": false, "model": "orchestrator-x", "effort": null,
        "models": [offer("orchestrator-x", "Orchestrator", &[]), offer("neon", "Neon", &["low", "high"]), offer("flash", "Flash", &[])],
        "efforts": ["low", "high"],
        "roles": {"planner": planner, "executor": executor, "values": ["neon-low", "neon-high", "flash"]},
    })
}

#[test]
fn an_orchestrator_of_agy_has_a_row_of_three_and_a_pick_under_a_role_asks_the_host_for_that_role_only() {
    let label = || json!("Gemini Neon (High)"); // what the program's own `/model` writes: no value of the host's list
    let (socket, host) = fake_host("roles", vec![orchestrator(json!(null), label()), orchestrator(json!("neon-low"), label()), orchestrator(json!("neon-high"), label()), orchestrator(json!("neon-high"), json!(null))]);
    let mut a = window("agy", "running", &socket);
    a.choices_open(Group::Model, None);
    assert_eq!(
        choices(&a).lines()[..5],
        ["  1  Session: Orchestrator  (shown)", "  2  Main (Planner): the program's own choice", "  3  Subagent (Executor): Gemini Neon (High)", "Model: Orchestrator", "> 1  Orchestrator  (now)"].map(String::from),
        "the row of three is above the models, and the rows show the session's own first"
    );
    let (_, lines) = a.panel_view().unwrap();
    assert!(lines.iter().any(|l| l.starts_with("Tab  the next row")), "{lines:?}");

    a.choices_click_at(Group::Who, 1);
    let c = choices(&a);
    assert_eq!((c.who, c.group, c.model.as_str(), c.sentence.as_str()), (1, Group::Model, "default", ""), "a card of the first row asks nothing: the rows show the planner now");
    assert_eq!(c.models.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["The program's own choice", "Neon", "Flash"], "an Orchestrator is no model of a role");
    a.choices_click_at(Group::Model, 1);
    assert_eq!(choices(&a).sentence, "Main (Planner) is written to the settings: Neon, low. A turn's record names only the Orchestrator.", "a model with no level chosen yet takes its first");
    a.choices_click_at(Group::Effort, 1);
    assert_eq!((choices(&a).who, choices(&a).effort.as_str()), (1, "high"), "the rows stay on the planner after the host's answer");

    a.choices_click_at(Group::Who, 2);
    let c = choices(&a);
    assert!(c.model.is_empty() && c.lines().iter().any(|l| l == "Model: Gemini Neon (High)") && !c.lines()[4..].iter().any(|l| l.contains("(now)")), "a label the host does not list is shown as written and no card stands for it: {:?}", c.lines());
    a.choices_click_at(Group::Model, 0);
    assert_eq!(choices(&a).sentence, "Subagent (Executor) is written to the settings: the program's own choice. A turn's record names only the Orchestrator.");

    let asked = host.join().unwrap();
    let choose = |key: &str, value: &str| json!({"op": "session.choose", "session": "session-s0", "generation": 3, key: value});
    assert_eq!(asked[1..], [choose("planner", "neon-low"), choose("planner", "neon-high"), choose("executor", "default")], "each pick names one role and nothing else");

    let mut other = Choices::asking("session-s0", 1, "agy", Group::Model, None);
    let mut body = orchestrator(json!(null), json!(null));
    body["model"] = json!("neon");
    other.absorb(&body);
    assert!(other.roles.is_none() && other.view().whos.is_empty() && absorbed("opus", None, true, false).roles.is_none(), "only an Orchestrator of agy has the row");
}

/// The host's body for a program that offers its orchestration.
fn with_ultracode(on: bool) -> Value {
    let mut reply = body(json!("opus"), json!("high"), true, false);
    reply["ultracode"] = json!(on);
    reply
}

#[test]
fn the_orchestration_is_the_last_picture_of_the_efforts_and_a_click_turns_it_on_and_off() {
    let (socket, host) = fake_host("ultracode", vec![with_ultracode(false), with_ultracode(true), with_ultracode(false)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Effort, None);
    let last = choices(&a).view().levels.last().cloned().unwrap();
    assert_eq!((last.index, last.name.as_str(), last.current, last.enabled), (4, "Ultracode", false, true));
    assert!(choices(&a).lines().iter().any(|l| l.ends_with("5  Ultracode")), "{:?}", choices(&a).lines());
    a.choices_click_at(Group::Effort, 4);
    assert_eq!(choices(&a).sentence, "Ultracode is now on.");
    assert!(choices(&a).view().levels[4].current && choices(&a).view().levels[2].current, "the effort stays what it is: the two are chosen on their own");
    assert!(choices(&a).lines().iter().any(|l| l.ends_with("Ultracode  (on)")));
    a.choices_click_at(Group::Effort, 4);
    assert_eq!(choices(&a).sentence, "Ultracode is now off.");
    let asked = host.join().unwrap();
    let choose = |on: bool| json!({"op": "session.choose", "session": "session-s0", "generation": 3, "ultracode": on});
    assert_eq!(asked[1..], [choose(true), choose(false)]);
}

#[test]
fn the_word_ultracode_typed_after_the_command_turns_it_on_and_never_off() {
    let (socket, host) = fake_host("ultraword", vec![with_ultracode(false), with_ultracode(true)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Effort, Some("ultracode".into()));
    assert_eq!(choices(&a).sentence, "Ultracode is now on.");
    assert_eq!(host.join().unwrap()[1]["ultracode"], json!(true));
    let (socket, host) = fake_host("ultraagain", vec![with_ultracode(true)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Effort, Some("ultracode".into()));
    assert!(choices(&a).sentence.contains("is on already"));
    assert_eq!(host.join().unwrap().len(), 1, "nothing was asked for");
    let c = absorbed("opus", Some("high"), true, false);
    assert!(c.ultra.is_none() && c.view().levels.iter().all(|l| l.name != "Ultracode"), "a program that does not offer it has no such picture");
}

// a choice while a turn runs (`choices_next.rs`, `M33-P05`)

/// The host's body while a turn runs, with what waits for its end.
fn in_a_turn(next: Value) -> Value {
    let mut reply = body(json!("opus"), json!("high"), true, true);
    if !next.is_null() {
        reply["chosen_next"] = next;
    }
    reply
}

#[test]
fn a_pick_while_a_turn_runs_is_kept_for_its_end_said_and_taken_away_by_the_one_that_runs() {
    let (socket, host) = fake_host("turn", vec![in_a_turn(json!(null)), in_a_turn(json!({"effort": "low"})), in_a_turn(json!({"model": "haiku"})), in_a_turn(json!(null))]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Effort, None);
    assert_eq!(choices(&a).sentence, "A turn is running: what you choose is used as soon as this turn ends.");
    a.choices_click_at(Group::Effort, 0);
    let c = choices(&a);
    assert_eq!((c.sentence.as_str(), c.effort.as_str(), c.effort_at), ("Effort low is used as soon as this turn ends.", "high", 0));
    assert!(c.lines().iter().any(|l| l.ends_with("low  (next)")) && c.lines().iter().any(|l| l.ends_with("high  (now)")), "{:?}", c.lines());
    a.choices_click_at(Group::Model, 2);
    let c = choices(&a);
    assert_eq!(c.sentence, "Haiku is used as soon as this turn ends.");
    assert!(c.view().levels.iter().all(|l| !l.enabled), "the efforts are those of the model to come, and Haiku takes none");
    a.choices_click_at(Group::Model, 1);
    assert_eq!((choices(&a).sentence.as_str(), choices(&a).next.is_empty()), ("It stays on Opus.", true));
    let asked = host.join().unwrap();
    assert_eq!(asked[1..].iter().map(|r| (r["effort"].as_str(), r["model"].as_str())).collect::<Vec<_>>(), [(Some("low"), None), (None, Some("haiku")), (None, Some("opus"))]);
}

#[test]
fn the_open_window_says_when_the_turn_has_ended_and_what_is_in_use_now() {
    for (now, said) in [("low", "The turn has ended. In use now: effort low."), ("high", "The turn has ended, but effort low was not taken: the conversation says why.")] {
        let (socket, host) = fake_host(&format!("ended-{now}"), vec![in_a_turn(json!({"effort": "low"})), body(json!("opus"), json!(now), true, false)]);
        let mut a = window("claude", "running", &socket);
        a.choices_open(Group::Effort, None);
        assert_eq!(choices(&a).sentence, "Chosen: effort low. It is used as soon as this turn ends.");
        (a.ui.rows[0].activity, a.ui.rows[0].chosen_next) = ("working".into(), "effort low".into());
        a.choices_follow();
        assert!(choices(&a).busy, "nothing is asked while the turn runs");
        (a.ui.rows[0].activity, a.ui.rows[0].chosen_next) = ("idle".into(), String::new());
        a.choices_follow();
        assert_eq!((choices(&a).sentence.as_str(), choices(&a).busy), (said, false));
        a.choices_follow();
        assert_eq!(host.join().unwrap().len(), 2, "asked once");
    }
}

#[test]
fn the_orchestration_and_a_role_chosen_while_a_turn_runs_say_that_they_wait() {
    let turn = |on: Option<bool>| {
        let mut reply = with_ultracode(false);
        reply["busy"] = json!(true);
        if let Some(on) = on {
            reply["chosen_next"] = json!({"ultracode": on});
        }
        reply
    };
    let (socket, host) = fake_host("ultraturn", vec![turn(None), turn(Some(true)), turn(None)]);
    let mut a = window("claude", "running", &socket);
    a.choices_open(Group::Effort, None);
    a.choices_click_at(Group::Effort, 4);
    assert_eq!(choices(&a).sentence, "Ultracode on is used as soon as this turn ends.");
    assert!(choices(&a).lines().iter().any(|l| l.ends_with("Ultracode  (next: on)")));
    a.choices_click_at(Group::Effort, 4);
    assert_eq!(choices(&a).sentence, "Ultracode stays off.");
    assert_eq!(host.join().unwrap()[1..].iter().map(|r| r["ultracode"].as_bool()).collect::<Vec<_>>(), [Some(true), Some(false)]);

    let role = |next: Option<&str>| {
        let mut reply = orchestrator(json!("neon-low"), json!(null));
        reply["busy"] = json!(true);
        if let Some(next) = next {
            reply["chosen_next"] = json!({"planner": next});
        }
        reply
    };
    let (socket, _host) = fake_host("roleturn", vec![role(None), role(Some("neon-high"))]);
    let mut a = window("agy", "running", &socket);
    a.choices_open(Group::Model, None);
    a.choices_click_at(Group::Who, 1);
    a.choices_click_at(Group::Effort, 1);
    assert_eq!(choices(&a).sentence, "Main (Planner): Neon, high is used as soon as this turn ends.");
    assert!(choices(&a).lines().iter().any(|l| l.ends_with("high  (next)")), "{:?}", choices(&a).lines());
}
