use super::*;

#[test]
fn the_sentence_names_the_counts_of_the_most_filled_accounts_and_nothing_else() {
    let o = json!({"total": 3, "by_account": [{"account": "a1", "label": "Busy", "chats": 2}, {"account": "native-claude", "label": "Native (~/.claude)", "chats": 1}]});
    assert_eq!(sentence(&o).unwrap(), "3 chats of this folder exist under other accounts or homes (Busy: 2; Native (~/.claude): 1)");
    assert_eq!(sentence(&json!({"total": 1, "by_account": [{"account": "a1", "label": "Solo", "chats": 1}]})).unwrap(), "1 chat of this folder exists under other accounts or homes (Solo: 1)");
    assert_eq!(sentence(&json!({"total": 0, "by_account": []})), None);
}
