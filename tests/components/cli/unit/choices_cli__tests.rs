use super::*;

#[test]
fn the_request_carries_what_the_flags_say_and_nothing_else() {
    assert_eq!(request("choose", "s1", &["--model", "sonnet"], || 3).unwrap(), json!({"op": "session.choose", "session": "s1", "generation": 3, "model": "sonnet"}));
    assert_eq!(request("choose", "s1", &["--effort", "low", "--model", "m"], || 3).unwrap(), json!({"op": "session.choose", "session": "s1", "generation": 3, "model": "m", "effort": "low"}));
    assert_eq!(request("choose", "s1", &["--ultracode", "on"], || 3).unwrap(), json!({"op": "session.choose", "session": "s1", "generation": 3, "ultracode": true}));
    assert_eq!(request("choices", "s1", &[], || panic!("choices needs no generation")).unwrap(), json!({"op": "session.choices", "session": "s1"}));
    assert_eq!(request("choose", "s1", &["--planner", "neon-high", "--executor", "default"], || 3).unwrap(), json!({"op": "session.choose", "session": "s1", "generation": 3, "planner": "neon-high", "executor": "default"}));
}

#[test]
fn a_request_with_no_part_a_repeat_an_unknown_flag_or_a_missing_value_is_a_usage_error_before_the_host_is_asked() {
    for bad in [&[][..], &["--model"], &["--model", "a", "--model", "b"], &["--mode", "x"], &["model", "a"], &["--effort", "low", "--bogus", "1"], &["--ultracode", "yes"]] {
        assert_eq!(request("choose", "s1", bad, || panic!("the host is not asked for {bad:?}")), Err("usage"), "{bad:?}");
    }
    assert_eq!(request("choices", "s1", &["--model", "a"], || panic!("no")), Err("usage"));
}
