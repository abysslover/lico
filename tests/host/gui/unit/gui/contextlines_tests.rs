use super::*;
use lico_gui_primitives::lang::{self, Lang};
use serde_json::json;

const NOW: u64 = 2_000_000_000;

fn entry() -> Value {
    json!({"provider": "claude", "session": "s1", "account": "a1", "contexts": {
        "number": 24, "provider": "claude", "account": "a1", "since": NOW - 600, "models": ["claude-opus-5-6", "claude-sonnet-5-5"],
        "before": [
            {"number": 23, "provider": "claude", "account": "a1", "since": NOW - 5_000, "until": NOW - 600, "models": ["claude-opus-5-6"]},
            {"number": 22, "provider": "codex", "account": "c1", "since": NOW - 9_000, "until": NOW - 5_000, "models": []},
            {"number": 21, "provider": "local", "account": null, "since": 0, "models": ["m"]}
        ]}})
}

fn said(row: &Row) -> Vec<String> {
    lines(row, NOW, |account| format!("<{account}>"))
}

#[test]
fn the_one_that_goes_on_says_its_number_its_agent_and_since_when_and_the_ones_before_stand_under_it() {
    let row = Row::of_status(&entry()).unwrap();
    let at = |ago: u64| back_at(NOW, NOW - ago);
    assert_eq!(said(&row), [
        format!("Context #24, Claude, <a1>, claude-opus-5-6, claude-sonnet-5-5, since {}", at(600)),
        format!("#23, Claude, claude-opus-5-6, {} - {}", at(5_000), at(600)),
        format!("#22, Codex, <c1>, {} - {}", at(9_000), at(5_000)),
        "#21, Local LLM, m".to_string(),
    ], "one of before names its account only when it was another, and what is not known is left out");
}

#[test]
fn a_session_in_the_home_of_the_program_says_that_home_and_one_that_was_not_counted_says_nothing() {
    let mut first = entry();
    first["contexts"] = json!({"number": 0, "provider": "claude", "account": null, "since": NOW, "models": []});
    first["native"] = json!("Native (~/.claude)");
    assert_eq!(said(&Row::of_status(&first).unwrap()), [format!("Context #0, Claude, Native (~/.claude), since {}", back_at(NOW, NOW))]);
    first["contexts"] = Value::Null;
    assert!(said(&Row::of_status(&first).unwrap()).is_empty(), "a host of a build before");
}

#[test]
fn the_line_is_said_in_korean_and_keeps_what_is_a_name() {
    let all = lines(&Row::of_status(&entry()).unwrap(), NOW, |_| "Main".into()); // (a name that is a word of the window too)
    let _frame = lang::scoped(Lang::Korean);
    assert_eq!(lang::say(&all[0]), format!("컨텍스트 #24, Claude, Main, claude-opus-5-6, claude-sonnet-5-5, {}부터", back_at(NOW, NOW - 600)));
    assert_eq!(lang::say(&all[2]), all[2]);
    let mut timeless = entry();
    timeless["contexts"]["since"] = json!(0);
    let timeless = lines(&Row::of_status(&timeless).unwrap(), NOW, |_| "Main".into());
    assert_eq!(lang::say(&timeless[0]), "컨텍스트 #24, Claude, Main, claude-opus-5-6, claude-sonnet-5-5");
}
