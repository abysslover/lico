use super::Said;

const QUIET: &str = "{\"ev\":\"state\",\"why\":\"loaded\",\"cursor\":4}";

#[test]
fn the_line_after_an_answer_of_the_host_is_written_once_while_it_says_the_same() {
    let mut said = Said::default();
    assert!(said.writes("loaded", QUIET), "the first line is new");
    for _ in 0..30 {
        assert!(!said.writes("loaded", QUIET), "the same line again is not written");
    }
    assert!(said.writes("loaded", "{\"ev\":\"state\",\"why\":\"loaded\",\"cursor\":5}"), "a line that says something new is written");
    assert!(said.writes("loaded", QUIET), "and so is the old line when it comes after another one");
    assert_eq!(said.json(), serde_json::json!({"formed": 33, "written": 3}));
}

#[test]
fn a_line_that_was_asked_for_and_a_line_of_an_event_are_written_whatever_they_say() {
    let mut said = Said::default();
    assert!(said.writes("loaded", QUIET));
    said.ask();
    assert!(said.writes("loaded", QUIET), "a command on the input asked for it");
    assert!(!said.writes("loaded", QUIET), "one asking is one line: the next repeat is held back again");
    for why in ["status", "subscribed", "hidden", "overflow", "stressed"] {
        let line = format!("{{\"ev\":\"state\",\"why\":\"{why}\"}}");
        assert!(said.writes(why, &line) && said.writes(why, &line), "{why}: an answer or an event is written each time");
    }
    said.ask();
    assert!(said.writes("status", QUIET), "an answer of another kind does not use up the asking");
    assert!(said.writes("loaded", QUIET), "the asked line still comes");
}
