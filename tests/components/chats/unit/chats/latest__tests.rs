use super::*;

fn item(provider: &str, account: Option<&str>, sid: &str, updated: u64) -> ChatItem {
    ChatItem {
        provider: provider.into(),
        provider_session: sid.into(),
        account: account.map(str::to_string),
        account_label: None,
        ssh_host: None,
        cwd: Some("/w".into()),
        global: false,
        title: sid.into(),
        updated_at: updated,
        open_session: None,
        open_state: None,
        file: None,
        turns: None,
        recorded: true,
        live: None,
        subagents: 0,
        deleted: false,
    }
}

#[test]
fn the_pick_is_the_first_item_of_the_provider_and_account_asked_for() {
    let items = vec![item("codex", Some("a1"), "x-new", 9), item("claude", Some("a2"), "c-other", 8), item("claude", Some("a1"), "c-new", 7), item("claude", Some("a1"), "c-old", 1)];
    assert_eq!(pick(&items, "claude", Some("a1")).map(|i| i.provider_session.as_str()), Some("c-new"));
    assert_eq!(pick(&items, "codex", Some("a1")).map(|i| i.provider_session.as_str()), Some("x-new"));
    assert!(pick(&items, "claude", None).is_none(), "a session without an account never takes a chat of an account");
    assert!(pick(&items, "codex", Some("a2")).is_none());
}
