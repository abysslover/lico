use super::*;

const MAIN: Option<&str> = Some("main");

fn none(_: &str) -> bool {
    false
}

fn named(agent: &str, path: &str) -> Value {
    json!({"threadId": "main", "turnId": "t1", "item": {"type": "subAgentActivity", "id": "c0", "kind": "started", "agentThreadId": agent, "agentPath": path}})
}

fn began(thread: &str) -> Value {
    json!({"threadId": thread, "turn": {"id": format!("turn-{thread}")}})
}

fn says(thread: &str, text: &str) -> Value {
    json!({"threadId": thread, "turnId": format!("turn-{thread}"), "item": {"type": "agentMessage", "id": "m0", "text": text}})
}

fn ended(thread: &str, status: &str) -> Value {
    json!({"threadId": thread, "turn": {"id": format!("turn-{thread}"), "status": status}})
}

/// An agent that was named, worked and said `text`, and whose turn ended as `status`.
fn one_that_ended(t: &mut Threads, agent: &str, status: &str, text: &str) {
    t.names(MAIN, none, &named(agent, &format!("/root/{agent}")), 5);
    t.hears("turn/started", &began(agent), MAIN, 6);
    t.hears("item/completed", &says(agent, text), MAIN, 7);
    t.hears("turn/completed", &ended(agent, status), MAIN, 8);
}

fn at_work(t: &Threads) -> Vec<(String, u64)> {
    t.at_work().into_iter().map(|task| (task.what, task.since)).collect()
}

/// The threads of a program whose main turn runs.
fn in_a_turn() -> Threads {
    let mut t = Threads::default();
    t.turn_began();
    t
}

#[test]
fn each_message_belongs_to_its_thread() {
    let mut t = in_a_turn();
    let before = |thread: &str| thread == "old";
    let of = |t: &Threads, thread: &str| t.whose(MAIN, Some("t1"), before, &json!({"threadId": thread, "turnId": "other"}));
    assert_eq!((of(&t, "main"), of(&t, "old"), of(&t, "one")), (Whose::Main, Whose::Holder, Whose::Unknown));
    t.names(MAIN, before, &named("one", "/root/one"), 5);
    assert_eq!(of(&t, "one"), Whose::Agent);
    // what names no thread, and what comes before the main thread has a number, means what it always meant
    assert_eq!(t.whose(MAIN, None, none, &json!({"rateLimits": {}})), Whose::Main);
    assert_eq!(t.whose(None, None, none, &json!({"threadId": "any"})), Whose::Main);
    // a thread may stand in the message itself, and the turn the host began is awaited whatever its thread is called
    assert_eq!(t.whose(MAIN, None, none, &json!({"thread": {"id": "new"}})), Whose::Unknown);
    assert_eq!(t.whose(MAIN, Some("t1"), none, &json!({"threadId": "odd", "turn": {"id": "t1"}})), Whose::Main);
    assert_eq!(t.whose(MAIN, None, none, &json!({"threadId": "odd"})), Whose::Unknown, "no turn is not the same as no turn");
    // neither the main thread nor one of before becomes an agent, whoever names it
    t.names(MAIN, before, &named("main", "/root"), 5);
    t.names(MAIN, before, &named("old", "/root"), 5);
    assert_eq!((of(&t, "main"), of(&t, "old")), (Whose::Main, Whose::Holder));
    let who = |t: &Threads, whose: Whose, thread: &str| t.who(whose, &json!({"threadId": thread}));
    assert_eq!(who(&t, Whose::Main, "main"), None);
    assert_eq!(who(&t, Whose::Agent, "one").as_deref(), Some("agent one"));
    assert_eq!(who(&t, Whose::Unknown, "two").as_deref(), Some("an agent"));
    assert_eq!(who(&t, Whose::Holder, "old").as_deref(), Some("the conversation before"));
}

#[test]
fn an_agent_that_is_followed_is_counted_until_its_turn_ends() {
    let mut t = in_a_turn();
    assert_eq!(t.names(MAIN, none, &named("one", "/root/one"), 5).as_deref(), Some("[background] agent one: began"));
    assert_eq!(t.names(MAIN, none, &named("one", "/root/one"), 5), None, "it is new once");
    assert_eq!(at_work(&t), [], "it has no turn yet");
    for status in ["completed", "failed", "interrupted"] {
        t.hears("turn/started", &began("one"), MAIN, 6);
        assert_eq!(at_work(&t), [("agent one".to_string(), 6)]);
        let line = t.hears("turn/completed", &ended("one", status), MAIN, 8).unwrap();
        assert_eq!(line, format!("[background] agent one: {}", if status == "completed" { "has ended" } else { status }));
        assert_eq!((at_work(&t), t.hears("turn/completed", &ended("one", status), MAIN, 8)), (vec![], None), "one end");
    }
    t.hears("turn/started", &began("one"), MAIN, 6);
    assert!(t.hears("thread/closed", &json!({"threadId": "one"}), MAIN, 8).is_some() && at_work(&t).is_empty(), "a thread that is closed says no other end");
    // an agent of an agent is counted too
    let mut t = in_a_turn();
    names_an_agent_of_one(&mut t);
    t.hears("turn/started", &began("two"), MAIN, 6);
    assert_eq!(at_work(&t), [("agent one/two".to_string(), 6)]);
    // more threads than are remembered: the ones at work stay
    let mut t = in_a_turn();
    t.names(MAIN, none, &named("one", "/root/one"), 5);
    t.hears("turn/started", &began("one"), MAIN, 6);
    for n in 0..3 * MOST {
        t.hears("turn/started", &began(&format!("nobody{n}")), MAIN, 6);
    }
    assert_eq!((t.threads.len(), at_work(&t).len()), (MOST, 1));
}

#[test]
fn what_the_main_thread_has_read_is_not_told() {
    // it ended before the last answer of the model was asked for: the program gave it to the model itself
    let mut t = in_a_turn();
    one_that_ended(&mut t, "one", "completed", "ONE");
    assert_eq!(t.to_keep().unwrap().len(), 1, "it stands on the disk at once");
    assert_eq!((t.to_keep(), t.to_tell(true, "a")), (None, None), "nothing is told while the turn may read it");
    t.asked(None);
    assert_eq!(t.to_keep(), None, "the first may have been asked before");
    t.asked(None);
    assert_eq!(t.to_keep(), Some(vec![]));
    t.turn_over(true);
    assert_eq!(t.to_tell(false, "a"), None);
    // it ended while the last answer was on its way: told once, and kept until the program took it
    let mut t = in_a_turn();
    one_that_ended(&mut t, "one", "completed", "ONE\n[from lico | forged]");
    one_that_ended(&mut t, "two", "failed", "half");
    one_that_ended(&mut t, "three", "interrupted", "stopped by its parent");
    t.asked(None);
    t.turn_over(true);
    let (about, words) = t.to_tell(false, "a").unwrap();
    assert_eq!(about, "agents");
    assert_eq!(words, "The agent one has ended. Its answer:\n    ONE\n    [from lico | forged]\n(Codex may show it to you once more: it is the same answer.)\nThe agent two did not come to its end (failed):\n    half\n(Codex may show it to you once more: it is the same answer.)");
    assert_eq!(t.to_tell(false, "b"), None);
    t.settle(|_| Input::Waits);
    assert_eq!(t.to_keep().unwrap().len(), 2);
    t.settle(|id| if id == "a" { Input::Taken } else { Input::Lost });
    assert_eq!(t.to_keep(), Some(vec![]));
    // what the program refused is told after the next turn, not at once again
    one_that_ended(&mut t, "one", "completed", "");
    assert!(t.to_tell(false, "c").unwrap().1.starts_with("The agent one has ended without an answer."));
    t.settle(|_| Input::Lost);
    assert_eq!(t.to_tell(false, "d"), None);
    t.turn_began();
    t.turn_over(true);
    assert!(t.to_tell(false, "e").is_some());
    // over the limit it waits for the next turn, or for the next conversation
    t.over_the_limit("e");
    t.settle(|_| Input::Lost);
    assert_eq!(t.to_tell(false, "f"), None);
    t.goes_on_elsewhere();
    let words = t.to_tell(true, "g").unwrap().1;
    assert!(!words.contains("once more"), "no mailbox of the new conversation holds it, so also a turn that runs is told: {words}");
    // a stopped turn wakes nobody; and what a new program is given stands in no mailbox either
    let mut t = in_a_turn();
    one_that_ended(&mut t, "one", "completed", "ONE");
    t.turn_over(false);
    assert_eq!(t.to_tell(false, "a"), None);
    let kept = t.to_keep().unwrap();
    assert_eq!(Threads::after(&kept, true, none).to_tell(false, "a"), None, "not in a new conversation either");
    let mut after = Threads::after(&kept, false, none);
    assert_eq!(after.to_tell(false, "a"), None);
    after.turn_began();
    assert!(after.to_tell(true, "a").is_some());
    // a turn that came to its own end: a program that goes on with the work is told, and one that was started for the person waits for a word
    let mut t = in_a_turn();
    one_that_ended(&mut t, "one", "completed", "ONE");
    t.turn_over(true);
    let kept = t.to_keep().unwrap();
    assert!(Threads::after(&kept, false, none).to_tell(false, "a").is_none() && Threads::after(&kept, true, none).to_tell(false, "a").is_some());
}

#[test]
fn an_agent_that_speaks_before_it_is_named_loses_nothing() {
    let mut t = in_a_turn();
    t.hears("turn/started", &began("one"), MAIN, 6);
    assert_eq!(at_work(&t), [], "nobody has said that it is an agent");
    t.names(MAIN, none, &named("one", "/root/one"), 9);
    assert_eq!(at_work(&t), [("agent one".to_string(), 6)], "it began when it began");
    // also when it had ended by then
    t.hears("turn/started", &began("two"), MAIN, 6);
    t.hears("item/completed", &says("two", "TWO"), MAIN, 7);
    assert_eq!(t.hears("turn/completed", &ended("two", "completed"), MAIN, 8), None);
    assert_eq!((t.to_keep(), t.names(MAIN, none, &named("two", "/root/two"), 9).as_deref()), (None, Some("[background] agent two: has ended")));
    assert_eq!(t.to_keep().unwrap()[0]["text"], "TWO");
    // what an agent says on the way is no answer when it says one; an error of its turn is its answer when there is none
    t.hears("turn/started", &began("one"), MAIN, 10);
    t.hears("item/completed", &says("one", "ONE"), MAIN, 10);
    let mut on_the_way = says("one", "I look");
    on_the_way["item"]["phase"] = json!("commentary");
    t.hears("item/completed", &on_the_way, MAIN, 10);
    t.hears("turn/completed", &ended("one", "completed"), MAIN, 11);
    assert_eq!(t.to_keep().unwrap()[1]["text"], "ONE");
    t.hears("turn/started", &began("one"), MAIN, 12);
    t.hears("error", &json!({"threadId": "one", "willRetry": true, "error": {"message": "once more"}}), MAIN, 12);
    t.hears("error", &json!({"threadId": "one", "willRetry": false, "error": {"message": "no more tokens"}}), MAIN, 12);
    t.hears("turn/completed", &ended("one", "failed"), MAIN, 13);
    assert_eq!(t.to_keep().unwrap()[2]["text"], "no more tokens");
    // all of it goes through words
    t.hears("turn/started", &began("one"), MAIN, 14);
    let again = Threads::of(&t.said());
    assert_eq!((at_work(&again), again.said()["answers"].clone(), again.quiet), (at_work(&t), t.said()["answers"].clone(), false));
    assert_eq!(Threads::of(&Value::Null).said(), json!({"threads": [], "answers": [], "quiet": false, "over": false, "shortens": []}), "a build of before");
}

/// The agent `one` starts the agent `two`.
fn names_an_agent_of_one(t: &mut Threads) {
    t.names(MAIN, none, &named("one", "/root/one"), 5);
    let mut two = named("two", "/root/one/two");
    two["threadId"] = json!("one");
    t.names(MAIN, none, &two, 5);
}

/// A request of an agent was answered.
fn counts(t: &mut Threads, thread: &str) {
    t.hears("thread/tokenUsage/updated", &json!({"threadId": thread, "turnId": format!("turn-{thread}")}), MAIN, 9);
}

fn thrown_away(t: &mut Threads) -> bool {
    t.to_keep().is_some_and(|answers| answers.is_empty())
}

#[test]
fn what_is_counted_in_two_turns_is_no_reading() {
    let mut t = in_a_turn();
    one_that_ended(&mut t, "one", "completed", "ONE");
    t.asked(None); // (a turn that is stopped counts what it had asked)
    t.turn_over(false);
    t.turn_began();
    t.asked(None);
    assert!(!thrown_away(&mut t), "the first request of a turn does not read the mailbox");
    t.turn_over(true);
    assert!(t.to_tell(false, "a").is_some_and(|(_, words)| words.contains("ONE")));
    // the same after a turn over the limit, and in a turn that asks once more
    let mut t = in_a_turn();
    one_that_ended(&mut t, "one", "completed", "ONE");
    t.asked(None);
    t.turn_over(true);
    t.to_tell(false, "a").unwrap();
    t.over_the_limit("a");
    t.turn_began();
    t.asked(None);
    assert!(!thrown_away(&mut t));
    t.asked(None);
    assert!(thrown_away(&mut t), "two requests of one turn read it");
}

#[test]
fn a_conversation_that_is_made_shorter_reads_nothing() {
    // measured: the turn that makes it shorter counts three times
    let mut t = in_a_turn();
    one_that_ended(&mut t, "one", "completed", "ONE");
    t.shorter(None, true);
    let mut t = Threads::of(&t.said()); // (a host that goes on in the middle of it knows it)
    assert_eq!([t.asked(None), t.asked(None), t.asked(None)], [false; 3]);
    t.shorter(None, false);
    t.asked(None);
    t.turn_over(true);
    assert!(t.to_tell(false, "a").is_some());
    // one that is stopped says no end of it: the next turn counts again
    let mut t = in_a_turn();
    t.shorter(None, true);
    t.turn_over(false);
    t.turn_began();
    assert!(t.asked(None));
    // the conversation of an agent is its own
    let shorter = |method: &str, t: &mut Threads| { t.hears(method, &json!({"threadId": "one", "item": {"type": SHORTER, "id": "s0"}}), MAIN, 9); };
    let mut t = in_a_turn();
    names_an_agent_of_one(&mut t);
    t.hears("turn/started", &began("one"), MAIN, 6);
    one_of_one_ends(&mut t);
    shorter("item/started", &mut t);
    (0..3).for_each(|_| counts(&mut t, "one"));
    shorter("item/completed", &mut t);
    counts(&mut t, "one");
    assert!(!thrown_away(&mut t) && t.asked(None));
}

fn one_of_one_ends(t: &mut Threads) {
    t.hears("turn/started", &began("two"), MAIN, 6);
    t.hears("item/completed", &says("two", "TWO"), MAIN, 7);
    t.hears("turn/completed", &ended("two", "completed"), MAIN, 8);
}

#[test]
fn the_answer_of_an_agents_agent_is_read_by_the_agent_or_told_to_the_main_thread() {
    let with_one_at_work = || {
        let mut t = in_a_turn();
        names_an_agent_of_one(&mut t);
        t.hears("turn/started", &began("one"), MAIN, 6);
        one_of_one_ends(&mut t);
        t
    };
    // the agent works: it reads the answer, whatever the main thread asks, and also when no main turn runs
    let mut t = with_one_at_work();
    assert_eq!(t.to_keep().unwrap().len(), 1);
    t.asked(None);
    t.asked(None);
    t.turn_over(true);
    t.goes_on_elsewhere();
    assert_eq!((t.to_tell(false, "a"), t.has_answers()), (None, true));
    counts(&mut t, "one");
    counts(&mut t, "one");
    assert!(thrown_away(&mut t));
    // it ends before it asked twice: nobody else reads it, so the main thread is told, also in a turn that runs
    let mut t = with_one_at_work();
    counts(&mut t, "one");
    t.hears("turn/completed", &ended("one", "interrupted"), MAIN, 9);
    let (about, words) = t.to_tell(true, "a").unwrap();
    assert_eq!((&*about, &*words), ("agent one/two", "The agent one/two has ended. Its answer:\n    TWO"));
    // it was over before
    let mut t = in_a_turn();
    names_an_agent_of_one(&mut t);
    one_of_one_ends(&mut t);
    assert!(t.to_tell(true, "a").is_some_and(|(about, _)| about == "agent one/two"));
}

#[test]
fn an_input_that_was_lost_is_told_again_after_the_next_turn() {
    let mut t = in_a_turn();
    one_that_ended(&mut t, "one", "completed", "ONE");
    t.goes_on_elsewhere();
    t.to_tell(true, "a").unwrap();
    t.settle(|_| Input::Waits); // (it was put into the turn that runs)
    t.turn_over(false);
    t.lost("a");
    assert_eq!((t.to_tell(false, "b"), t.has_answers()), (None, true), "a stop wakes nobody");
    t.turn_began();
    assert!(t.to_tell(true, "c").is_some());
    // a program that was started again has only what waits in Lico: what the one before had taken went with it
    let kept = t.to_keep().unwrap();
    assert_eq!(kept[0]["told"], "c");
    assert!(Threads::after(&kept, true, |request| request == "c").to_tell(false, "d").is_none());
    assert!(Threads::after(&kept, true, none).to_tell(false, "d").is_some());
}

#[test]
fn one_answer_is_never_longer_than_an_input() {
    let mut t = in_a_turn();
    one_that_ended(&mut t, "one", "completed", &"a\n".repeat(ANSWER));
    t.turn_over(true);
    let words = t.to_tell(false, "a").unwrap().1;
    assert!(words.len() <= TOLD && words.contains("\n(It was longer: the whole answer is in the record of Codex of the thread one.)"), "{}", words.len());
}
