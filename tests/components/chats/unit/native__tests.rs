use super::*;

#[test]
fn the_reserved_ids_map_to_their_provider_and_nothing_else_does() {
    assert_eq!((provider_of(CLAUDE_ID), provider_of(CODEX_ID), provider_of("a0123456789ab")), (Some("claude"), Some("codex"), None));
    assert_eq!((id_of("claude"), id_of("codex"), id_of("synthetic")), (Some(CLAUDE_ID), Some(CODEX_ID), None));
}

#[test]
fn a_path_under_the_home_folder_is_shown_with_a_tilde() {
    let home = std::env::var_os("HOME").map(PathBuf::from).expect("HOME");
    assert_eq!(shown(&home.join(".claude")), "~/.claude");
    assert_eq!(shown(Path::new("/elsewhere/claude-home")), "/elsewhere/claude-home");
}
