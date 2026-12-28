//! The rule for a session name, a folder path, the text sent to an agent and the label of an account is one rule in two places: the protocol and the host. Both read `tests/fixtures/text_rules.json`
//! (the host also in its own tests, `folders.rs`), so a change of one side alone fails.

use lico_stage::{host, protocol, Folder, Programs, Start};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const TABLE: &str = include_str!("../../../../fixtures/text_rules.json");
const RULES: [&str; 4] = ["name", "folder", "text", "label"];

/// The texts of a part of the table, each with why it is there.
fn entries(rule: &str, kind: &str) -> Vec<(String, String)> {
    let table: Value = serde_json::from_str(TABLE).unwrap();
    let text = |e: &Value| e["text"].as_str().map(str::to_string).unwrap_or_else(|| e["unit"].as_str().unwrap().repeat(e["times"].as_u64().unwrap() as usize));
    table[rule][kind].as_array().unwrap().iter().map(|e| (text(e), e["why"].as_str().unwrap().to_string())).collect()
}

/// The requests that carry a text of the rule and are good in everything else.
fn requests(rule: &str, text: &str) -> Vec<Value> {
    let session = "s0123456789abcdef";
    match rule {
        "name" => vec![json!({"v": 1, "op": "session.rename", "session": session, "name": text}), json!({"v": 1, "op": "session.create", "kind": "claude", "name": text})],
        "folder" => vec![json!({"v": 1, "op": "session.create", "kind": "claude", "cwd": text})],
        "label" => vec![json!({"v": 1, "op": "account.create", "provider": "codex", "label": text})],
        _ => vec![json!({"v": 1, "op": "input", "session": session, "generation": 1, "request_id": "r-1", "text": text})],
    }
}

#[test]
fn the_protocol_takes_every_valid_text_of_the_table_and_refuses_every_invalid_one() {
    for rule in RULES {
        for (text, why) in entries(rule, "valid") {
            for request in requests(rule, &text) {
                assert_eq!(protocol::request(&request), [""; 0], "{rule}, {why}");
            }
        }
        for (text, why) in entries(rule, "invalid") {
            for request in requests(rule, &text) {
                assert!(!protocol::request(&request).is_empty(), "{rule}, {why}: {request}");
            }
        }
    }
}

#[test]
fn the_table_has_every_kind_of_character_the_rule_names_and_holds_none_of_them_raw() {
    for rule in ["name", "label"] {
        let refused = entries(rule, "invalid");
        let named = [
            '\0', '\u{7f}', '\u{85}', '\u{61c}', '\u{200b}', '\u{200e}', '\u{202e}', '\u{2028}', '\u{2060}', '\u{2064}', '\u{2066}', '\u{2069}', '\u{feff}', '\u{e0000}', '\u{e007f}',
        ];
        for c in named {
            assert!(refused.iter().any(|(text, _)| text.contains(c)), "{rule}: {c:?}");
        }
        let taken: BTreeSet<char> = entries(rule, "valid").iter().flat_map(|(text, _)| text.chars().collect::<Vec<_>>()).collect();
        assert!(taken.contains(&'\u{200c}') && taken.contains(&'\u{200d}'), "{rule}");
    }
    assert!(TABLE.is_ascii() && include_str!("text_rules.rs").is_ascii(), "an invisible character is written as an escape");
}

#[test]
fn a_host_takes_every_valid_account_label_of_the_table_and_no_invalid_one() {
    let folder = Folder::new();
    let host = host(&folder, Start::default().args(Programs::new().with(&folder, "codex", &[]).args(&folder)));
    let mut conn = host.conn();
    let mut made = |text: &str| conn.call(json!({"op": "account.create", "provider": "codex", "label": text}));
    for (text, why) in entries("label", "valid") {
        assert_eq!(made(&text)["ok"], 1, "{why}");
    }
    for (text, why) in entries("label", "invalid") {
        assert_eq!(made(&text)["ok"], 0, "{why}");
    }
    let said = conn.ok(json!({"op": "account.list"}));
    let listed: BTreeSet<&str> = said["accounts"].as_array().unwrap().iter().map(|a| a["label"].as_str().unwrap()).collect();
    let valid = entries("label", "valid");
    assert_eq!(listed, valid.iter().map(|(text, _)| text.as_str()).collect());
}
