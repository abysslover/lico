use super::*;
use crate::session::Session;
use crate::test_shared::{world, World, ONE, TWO};
use serde_json::json;

/// `ONE` went on in `TWO`, which takes nothing up yet: what it is told waits.
fn went_on(answers: &[(&str, usize)]) -> World {
    let w = world(&[ONE, TWO]);
    w.with(TWO, |s: &mut Session| s.going_on = true);
    let answers: Vec<Value> = answers.iter().map(|(who, long)| json!({"who": who, "thread": who, "status": "completed", "text": "", "words": format!("BEGIN {who} {} END {who}", "x".repeat(*long)), "told": who})).collect();
    keep(&w.shared, ONE, &answers);
    w
}

fn waits(w: &World) -> Vec<String> {
    w.with(TWO, |s| s.waiting.iter().map(|(_, text)| text.clone()).collect())
}

#[test]
fn answers_that_are_too_long_for_one_input_go_along_in_several() {
    let w = went_on(&[("a", 20_000), ("b", 20_000), ("c", 40_000), ("d", 5)]);
    w.with(TWO, |s| s.record_input("d", "it went along with what waited", crate::session::Origin::Host, 5));
    go_along(&w.shared, ONE, TWO);
    let told = waits(&w);
    assert_eq!(told.len(), 2);
    for (at, who) in [(0, "a"), (0, "b"), (1, "c")] {
        assert!(told[at].contains(&format!("BEGIN {who} ")) && told[at].ends_with(if at == 0 { " END b" } else { " END c" }), "{who}");
    }
    assert!(told.iter().all(|text| text.starts_with("[from lico | ") && text.contains(" | agents]\nBEGIN ")));
    assert!(kept(&w.shared, ONE).is_empty());
}

#[test]
fn an_answer_the_new_session_does_not_take_stays_with_the_one_before() {
    let w = went_on(&[("a", 40_000), ("b", 40_000)]);
    w.with(TWO, |s| assert!(s.wait("full", "x".repeat(2 * 1024 * 1024 - 45_000)))); // (the room of what waits holds one of them)
    go_along(&w.shared, ONE, TWO);
    assert_eq!(waits(&w).len(), 2);
    assert_eq!(kept(&w.shared, ONE).iter().map(|answer| answer["who"].clone()).collect::<Vec<_>>(), ["b"]);
    let said = w.with(TWO, |s| s.window_after(-1).into_iter().map(|(_, line)| String::from_utf8(line).unwrap()).collect::<Vec<_>>());
    assert!(said.iter().any(|line| line.starts_with("[background] 1 answer(s) of agents could not be told here")), "{said:?}");
}
