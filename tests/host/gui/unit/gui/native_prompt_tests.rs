use super::*;

#[test]
fn the_entries_are_read_from_the_account_list() {
    let list = json!({"native": [{"account": "native-claude", "provider": "claude", "label": "Native (~/.claude)", "state": "ask", "chosen": null, "chats": 4}]});
    let got = parse_entries(&list);
    assert_eq!(got, vec![NativeEntry { id: "native-claude".into(), provider: "claude".into(), label: "Native (~/.claude)".into(), state: "ask".into(), chosen: String::new(), chats: Some(4) }]);
    assert!(parse_entries(&json!({"accounts": []})).is_empty());
}
