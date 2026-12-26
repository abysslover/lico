//! `lico session choices ID` and `lico session choose ID [--model NAME] [--effort LEVEL] [--ultracode on|off] [--planner NAME] [--executor NAME]` (M25-P14, M31-P07): the command line of the two operations `ipc/choices.rs` serves. It builds the request
//! from the arguments; `cli.rs` sends it over the socket as it does the other commands (this file names no other module of the program), and the host checks every value.

use serde_json::{json, Value};

/// The request of the command: `verb` is `choices` (no more words) or `choose` (the flags); `generation` is asked for only when the flags are good, so a usage error never waits for
/// the host. `Err` is a usage error (no part to change, a flag twice, a flag that is not one of the five, a flag without its value, a switch that is neither on nor off, a word after `choices`).
pub fn request(verb: &str, session: &str, args: &[&str], generation: impl FnOnce() -> i64) -> Result<Value, &'static str> {
    if verb == "choices" {
        return if args.is_empty() { Ok(json!({"op": "session.choices", "session": session})) } else { Err("usage") };
    }
    let mut parts = serde_json::Map::new();
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let key = match *flag {
            "--model" => "model",
            "--effort" => "effort",
            "--ultracode" => "ultracode", // Claude's switch beside the level (`M31-P07y`)
            "--planner" => "planner", // the two roles of agy's Orchestrator (`M31-P07`): a value the session lists, or `default`
            "--executor" => "executor",
            _ => return Err("usage"),
        };
        if parts.contains_key(key) {
            return Err("usage");
        }
        let word = *it.next().ok_or("usage")?;
        let value = match (key, word) {
            ("ultracode", "on" | "off") => json!(word == "on"),
            ("ultracode", _) => return Err("usage"),
            _ => json!(word),
        };
        parts.insert(key.to_string(), value);
    }
    if parts.is_empty() {
        return Err("usage");
    }
    parts.insert("op".to_string(), json!("session.choose"));
    parts.insert("session".to_string(), json!(session));
    parts.insert("generation".to_string(), json!(generation()));
    Ok(Value::Object(parts))
}

#[cfg(test)]
mod tests {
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
}
