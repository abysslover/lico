use super::has_own_words;

#[test]
fn the_persons_own_words_are_seen_and_nothing_else_is() {
    assert!(has_own_words("model = \"x\"\ndeveloper_instructions = \"\"\"\nbe brief\n\"\"\"\n") && has_own_words("[profiles.a]\n  developer_instructions = \"b\""));
    assert!(!has_own_words("") && !has_own_words("model = \"x\"\n# developer_instructions = \"no\"\n"));
}
