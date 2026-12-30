use super::*;
use crate::contexts::Begins;
use crate::test_shared::{world, World};

/// A session of Claude that was in `earlier` conversations, one context each, and is in the last of them now.
fn went_through(w: &World, id: &str, conversations: &[&str], model: &str) {
    w.with(id, |s| {
        s.provider = "claude";
        s.state = State::Running;
        for (k, conversation) in conversations.iter().enumerate() {
            if k > 0 { s.begins_context(Begins::HandedOver); }
            s.holds(conversation);
            s.answered_by(&format!("{model}-{k}"));
        }
    });
}

fn tags(shared: &Shared, asked: &[Asked]) -> Vec<String> {
    contexts_of(shared, asked).iter().map(|of| tag(of.as_ref())).collect()
}

#[test]
fn a_conversation_of_a_session_has_its_number_and_its_models_also_when_it_is_an_earlier_one() {
    let w = world(&["s1"]);
    went_through(&w, "s1", &["a", "b", "c"], "m");
    let asked = [("claude", "a", Some("s1")), ("claude", "c", Some("s1")), ("claude", "b", None), ("claude", "unknown", Some("s1")), ("codex", "a", Some("s1"))];
    assert_eq!(tags(&w.shared, &asked), [" [context #0, Claude, m-0]", " [context #2, Claude, m-2]", " [context #1, Claude, m-1]", "", ""]);
}

#[test]
fn two_contexts_in_one_conversation_are_said_as_from_and_to() {
    let w = world(&["s1"]);
    went_through(&w, "s1", &["a", "b", "b"], "m");
    assert_eq!(tags(&w.shared, &[("claude", "b", None)]), [" [context #1-#2, Claude, m-2]"]);
    assert_eq!(contexts_of(&w.shared, &[("claude", "b", None)])[0].as_ref().unwrap().json(), serde_json::json!({"number": 2, "first": 1, "program": "claude", "models": ["m-2"]}));
}

/// The session that went on in another program and the one it was before are both kept; where they say the same it is said, where they do not, the session that the list names is right.
#[test]
fn where_two_sessions_say_different_numbers_only_the_one_that_the_list_names_is_believed() {
    let w = world(&["s1", "s2", "s3"]);
    went_through(&w, "s1", &["a", "b"], "m");
    let before = w.with("s1", |s| s.contexts());
    w.with("s2", |s| (s.provider, s.state) = ("codex", State::Running));
    w.with("s2", |s| s.counts_on_from(before));
    assert_eq!(tags(&w.shared, &[("claude", "b", None)]), [" [context #1, Claude, m-1]"], "both say the same");
    went_through(&w, "s3", &["x", "y", "b"], "n");
    assert_eq!(tags(&w.shared, &[("claude", "b", None), ("claude", "b", Some("s1")), ("claude", "b", Some("s3"))]), ["", " [context #1, Claude, m-1]", " [context #2, Claude, n-2]"]);
}

#[test]
fn the_name_of_a_conversation_is_read_with_and_without_its_account() {
    assert_eq!((named("claude:ab@acct"), named("agy:ab"), named("nothing")), (Some(("claude", "ab")), Some(("agy", "ab")), None));
}
