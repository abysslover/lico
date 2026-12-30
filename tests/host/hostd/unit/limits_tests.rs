use super::*;
use crate::test_shared::world;

#[test]
fn a_program_without_an_account_is_said_while_it_runs_or_when_its_limits_are_known_and_nothing_else_stands_for_it() {
    let w = world(&["s1111111111111111"]);
    let of = |w: &crate::test_shared::World| json(&w.shared).as_array().unwrap().iter().map(|e| e["provider"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(!of(&w).contains(&"claude".to_string()));
    w.with("s1111111111111111", |s| {
        s.provider = "claude";
        s.state = State::Running;
    });
    assert_eq!(of(&w).iter().filter(|p| *p == "claude").count(), 1);
    w.with("s1111111111111111", |s| s.account = Some("a1".into()));
    assert!(!of(&w).contains(&"claude".to_string()), "it runs on an account, which the list of the accounts says");
}
