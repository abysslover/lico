use super::*;

fn tell(c: &mut Commands) -> Option<String> {
    c.to_tell(|| "b".into()).map(|(_, words)| words)
}

#[test]
fn a_command_that_ends_after_the_turn_is_told_once_and_counted_until_then() {
    let mut c = Commands::default();
    c.started("c0", "sleep 5; echo DONE", 7);
    assert_eq!(c.left(), [], "the turn that started it still runs");
    c.answered();
    c.answered();
    c.turn_over(true);
    assert_eq!((c.left().len(), tell(&mut c)), (1, None));
    let left = |c: &Commands| c.left().into_iter().map(|t| (t.what, t.since)).collect::<Vec<_>>();
    assert_eq!(left(&c), [("sleep 5; echo DONE".to_string(), 7)]);
    let mut said = c.said();
    assert_eq!(left(&Commands::of(&said).unwrap()), left(&c));
    said.as_object_mut().unwrap().remove("since");
    assert_eq!(left(&Commands::of(&said).unwrap()), [("sleep 5; echo DONE".to_string(), 0)], "a build of before says no start");
    c.ended("c0", Some(4), "BEGIN\nDONE\n", false);
    assert_eq!(c.left().len(), 0);
    assert_eq!(tell(&mut c).as_deref(), Some("The command you left running has ended: exit 4.\nCommand: sleep 5; echo DONE\nIts output:\n    BEGIN\n    DONE"));
    assert_eq!(tell(&mut c), None);
    c.ended("c0", Some(0), "", false);
    assert_eq!(tell(&mut c), None, "an end that has no beginning");
}

#[test]
fn an_end_in_the_turn_is_told_only_when_no_later_answer_of_the_model_can_know_it() {
    // the order of the real program: a call's own answer is counted after its command, and the next answer knows the result
    let mut c = Commands::default();
    c.started("c0", "ls", 7);
    c.ended("c0", Some(0), "a", true);
    c.answered();
    c.turn_over(true);
    assert_eq!(tell(&mut c), None, "it ended within its call, however often the program counts");
    c.started("c0", "make", 7);
    c.answered();
    c.ended("c0", Some(0), "a", true);
    c.answered();
    c.answered();
    c.turn_over(true);
    assert_eq!(tell(&mut c), None, "the agent asked for it once more and was told");
    // it ended while the last answer was on its way
    c.started("c1", "make", 7);
    c.answered();
    c.ended("c1", Some(0), "", true);
    c.answered();
    c.turn_over(true);
    assert!(tell(&mut c).is_some_and(|t| t.contains("Command: make")));
    // a program that counts no tokens says nothing of it: no guess
    c.started("c2", "ls", 7);
    c.ended("c2", Some(0), "", true);
    c.turn_over(true);
    assert_eq!(tell(&mut c), None);
}

#[test]
fn what_a_stopped_turn_left_running_is_counted_and_wakes_nobody() {
    let mut c = Commands::default();
    c.started("c0", "sleep 9", 7);
    c.started("c1", "true", 7);
    c.answered();
    c.ended("c1", Some(0), "", true);
    c.turn_over(false);
    assert_eq!((c.left().len(), tell(&mut c)), (1, None));
    c.ended("c0", Some(0), "", false);
    assert_eq!((c.left().len(), tell(&mut c)), (0, None));
}

#[test]
fn a_command_of_the_conversation_before_is_told_by_the_host_alone() {
    let mut c = Commands::default();
    for id in ["c0", "c1"] {
        c.started(id, "make", 7);
    }
    c.answered();
    c.turn_over(true);
    // the conversation goes on in another thread: its turn runs, and however often its model answers, it knows nothing of the command
    c.answered();
    c.ended("c0", Some(0), "", false);
    assert!(tell(&mut c).is_some_and(|words| words.contains("exit 0")), "told at once, not at the end of a long turn");
    // the person stops that turn: what an earlier one left is not of it
    c.turn_over(false);
    c.ended("c1", Some(0), "", false);
    assert!(tell(&mut c).is_some());
}

#[test]
fn a_long_output_is_told_from_its_end_in_whole_lines() {
    let output: String = (0..2_000).map(|n| format!("줄 {n}\n")).collect();
    let text = words("run", None, &output);
    assert!(text.starts_with("The command you left running has ended: its exit is not known.\nCommand: run\nThe end of its output:\n    줄 "), "{text}");
    assert!(text.ends_with("    줄 1999") && text.chars().count() < 2 * TAIL, "{}", text.len());
    assert!(words("run", Some(0), &"x".repeat(9_000)).len() < TAIL + 200, "one long line is cut");
}

#[test]
fn an_end_that_was_lost_with_a_stopped_turn_is_told_again() {
    let mut c = Commands::default();
    c.started("c0", "make", 7);
    c.answered();
    c.turn_over(true);
    c.ended("c0", Some(4), "", false);
    let (request, words) = c.to_tell(|| "b-1".into()).unwrap();
    let mut c = Commands::of(&c.said()).unwrap(); // (the host that goes on with the program knows it too)
    c.lost("b-0");
    assert_eq!(tell(&mut c), None, "another input");
    c.lost(&request);
    assert_eq!(tell(&mut c), Some(words));
    c.lost(&request);
    assert_eq!(tell(&mut c), None, "once for each loss");
}

#[test]
fn a_shorter_conversation_has_read_no_end() {
    let mut c = Commands::default();
    c.started("c0", "make", 7);
    c.answered();
    c.ended("c0", Some(0), "", true);
    c.answered();
    c.shorter();
    c.answered();
    c.turn_over(true);
    assert!(tell(&mut c).is_some(), "one count of before and one of after are no reading");
}
