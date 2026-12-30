use super::*;

fn task(id: &str, what: &str, since: u64) -> Task {
    Task { id: id.into(), what: what.into(), kind: "command", since }
}

#[test]
fn what_runs_is_listed_with_its_command_and_what_ended_stands_after_it() {
    let mut t = Tasks::default();
    assert_eq!(t.json(), None);
    // the order of the real program: the call, then the list, then which call the task is
    t.command_called("c1", "sleep 60;\n  echo done");
    t.run_now(vec![task("b1", "wait a minute", 40)], 50);
    assert_eq!(t.json().unwrap(), json!([{"what": "wait a minute", "kind": "command", "since": 40}]));
    t.call_became("c1", "b1");
    assert_eq!(t.json().unwrap()[0]["what"], "sleep 60; echo done");
    t.call_became("c9", "b1");
    assert_eq!(t.json().unwrap()[0]["what"], "sleep 60; echo done", "a call that is not known changes nothing");
    // and the other order: the task was a call of the turn first and is moved to the background later
    t.command_called("c2", "make");
    t.call_became("c2", "b2");
    t.run_now(vec![task("b1", "wait a minute", 40), task("b2", "build", 0), task("b3", "look", 99)], 60);
    assert_eq!(t.json().unwrap(), json!([{"what": "sleep 60; echo done", "kind": "command", "since": 40}, {"what": "make", "kind": "command", "since": 60}, {"what": "look", "kind": "command", "since": 60}]), "a start that is not said, or not over yet, is now");
    t.run_now(vec![task("b2", "build", 0)], 70);
    assert_eq!(t.json().unwrap(), json!([{"what": "make", "kind": "command", "since": 60}, {"what": "look", "kind": "command", "since": 60, "ended": 70}, {"what": "sleep 60; echo done", "kind": "command", "since": 40, "ended": 70}]));
    t.clear();
    assert_eq!(t.json(), None);
}

#[test]
fn the_lists_are_bounded_and_the_words_too() {
    let mut t = Tasks::default();
    for n in 0..200 {
        t.command_called(&format!("c{n}"), &"x".repeat(900));
        t.call_became(&format!("c{n}"), &format!("b{n}"));
    }
    assert_eq!((t.called.len(), t.named.len()), (CALLS, CALLS));
    t.run_now((0..100).map(|n| task(&format!("b{n}"), "\u{1b}[31mred", 1)).collect(), 9);
    let said = t.json().unwrap();
    assert_eq!(said.as_array().unwrap().len(), MOST);
    assert!(!said[0]["what"].as_str().unwrap().contains('\u{1b}'));
    t.run_now(vec![task("b199", "", 1)], 10);
    let said = t.json().unwrap();
    assert_eq!(said.as_array().unwrap().len(), 1 + ENDED);
    assert!(said[0]["what"].as_str().unwrap().chars().count() <= WORDS + 3, "{said}");
}

#[test]
fn the_next_build_goes_on_with_the_list_and_one_that_was_told_nothing_begins_anew() {
    let mut t = Tasks::default();
    t.command_called("c1", "make");
    t.call_became("c1", "b1");
    t.run_now(vec![task("b1", "", 5), Task { kind: "agent", ..task("a1", "reads", 6) }], 7);
    t.run_now(vec![task("b1", "", 5)], 8);
    t.command_called("c2", "ls");
    let mut next = Tasks::of(&t.said());
    assert_eq!((next.json(), next.said()), (t.json(), t.said()));
    next.call_became("c2", "b1");
    assert_eq!(next.json().unwrap()[0]["what"], "ls");
    assert_eq!(next.json().unwrap()[1]["kind"], "agent");
    assert_eq!(Tasks::of(&Value::Null).json(), None);
    assert_eq!((kind_of("tool"), kind_of("other")), ("tool", "task"));
}
