use super::*;
use serde_json::json;

/// What `claude auth status` printed in an empty private home (measured 2026-11-27, 2.1.332), with the folder left out.
const SIGNED_OUT: &str = r#"{"loggedIn": false, "authMethod": "none", "apiProvider": "firstParty", "loginExpiresAt": null, "configDirectory": "<dir>"}"#;
const SIGNED_IN: &str = r#"{"loggedIn": true, "authMethod": "claude.ai", "apiProvider": "firstParty", "loginExpiresAt": null, "configDirectory": "<dir>"}"#;

#[test]
fn claude_says_it_in_the_logged_in_field_of_its_object() {
    assert_eq!(reading("claude", true, SIGNED_OUT), Some(false));
    assert_eq!(reading("claude", true, SIGNED_IN), Some(true));
    assert_eq!(reading("claude", true, &format!("  {SIGNED_IN}\n")), Some(true), "white space around the object is nothing");
    assert_eq!(reading("claude", false, SIGNED_OUT), Some(false), "the exit of Claude says nothing: the object does");
}

#[test]
fn a_notice_around_the_object_is_tolerated_and_anything_else_is_no_answer() {
    assert_eq!(reading("claude", true, &format!("update available\n{SIGNED_IN}\n")), Some(true));
    for other in ["", "   ", "not json", "{}", r#"{"loggedIn": "yes"}"#, r#"{"loggedIn": null}"#, r#"{"loggedin": true}"#, "} {", "[true]", "true"] {
        assert_eq!(reading("claude", true, other), None, "{other:?}");
    }
}

#[test]
fn codex_says_it_by_its_exit_and_a_provider_with_no_status_command_says_nothing() {
    assert_eq!(reading("codex", true, ""), Some(true));
    assert_eq!(reading("codex", false, "Not logged in"), Some(false));
    assert_eq!(reading("agy", true, SIGNED_IN), None);
    assert_eq!(reading("", true, SIGNED_IN), None);
}

#[test]
fn the_words_that_ask_are_the_programs_own() {
    assert_eq!(status_words("claude"), Some(&["status"][..]));
    assert_eq!(status_words("codex"), Some(&["login", "status"][..]));
    assert_eq!(status_words("agy"), None);
}

#[test]
fn an_answer_is_asked_again_after_five_minutes_when_known_after_one_when_not_and_never_while_asking() {
    let now = Instant::now();
    let at = |secs: u64| now.checked_sub(Duration::from_secs(secs)).unwrap();
    let entry = |value, asked: Option<Instant>, asking| Entry { value, asked, asking, epoch: 0 };
    assert!(due(None, now), "never asked");
    assert!(due(Some(&entry(None, None, false)), now));
    assert!(!due(Some(&entry(Some(true), Some(at(299)), false)), now));
    assert!(due(Some(&entry(Some(true), Some(at(300)), false)), now));
    assert!(!due(Some(&entry(None, Some(at(59)), false)), now));
    assert!(due(Some(&entry(None, Some(at(60)), false)), now));
    assert!(!due(Some(&entry(Some(false), Some(at(4000)), true)), now), "an ask is in flight");
}

#[test]
fn a_failed_login_sets_signed_out_at_once_and_only_a_failed_login_does() {
    let id = "signin-test-issue";
    assert_eq!(known(id), None);
    issue_seen(Some(id), "rate_limit");
    issue_seen(Some(id), "billing_error");
    assert_eq!(known(id), None, "a limit or a bill says nothing about the login");
    issue_seen(None, "authentication_failed");
    turn_worked(None);
    issue_seen(Some(id), "authentication_failed");
    assert_eq!(known(id), Some(false));
    turn_worked(Some(id));
    assert_eq!(known(id), Some(true), "a good turn is a signed-in account");
}

#[test]
fn an_ask_that_began_before_a_change_never_undoes_it_and_no_answer_changes_nothing() {
    let id = "signin-test-epoch";
    let epoch = begin(id);
    set(id, Some(false)); // a turn failed while the program was being asked
    finish(id, epoch, Some(true));
    assert_eq!(known(id), Some(false), "the old answer must not undo the newer fact");
    let epoch = begin(id);
    finish(id, epoch, Some(true));
    assert_eq!(known(id), Some(true), "an ask with nothing in between is taken");
    let epoch = begin(id);
    finish(id, epoch, None);
    assert_eq!(known(id), Some(true), "no answer leaves the state as it was: unknown is not signed out");
    let t = table().lock().unwrap();
    assert!(!t[id].asking, "the ask is over, so the next one may begin");
}

#[test]
fn only_the_accounts_of_this_machine_are_asked_when_the_host_starts() {
    let rows = vec![
        json!({"account": "near", "ssh_host": null}),
        json!({"account": "far", "ssh_host": "gpu-box"}),
        json!({"account": "blank", "ssh_host": ""}),
        json!({"account": "plain"}),
        json!({"ssh_host": null}),
    ];
    assert_eq!(at_start(&rows), ["near", "blank", "plain"], "a remote one is not asked, a row with no id is nothing");
}

#[test]
fn private_environment_forces_file_token_storage_for_agy_accounts_only() {
    let root = std::env::temp_dir().join(format!("lico_signin_env_{}", lico_util::random::random_hex(6)));
    let shared = crate::test_shared::shared(&root);
    let agy_id = crate::accounts::of(&shared).lock().unwrap().create("agy", "Google").unwrap().id;
    let claude_id = crate::accounts::of(&shared).lock().unwrap().create("claude", "Anthropic").unwrap().id;
    let codex_id = crate::accounts::of(&shared).lock().unwrap().create("codex", "OpenAI").unwrap().id;
    let env_of = |account: &str| -> std::collections::BTreeMap<String, String> {
        let mut cmd = Command::new("true");
        private_environment(&mut cmd, &shared, account).unwrap();
        cmd.get_envs().filter_map(|(k, v)| Some((k.to_string_lossy().into_owned(), v?.to_string_lossy().into_owned()))).collect()
    };
    let agy_env = env_of(&agy_id);
    assert_eq!(agy_env.get("AGY_CLI_FORCE_FILE_TOKEN_STORAGE").map(String::as_str), Some("1"), "agy login stays in isolated file storage");
    assert!(!agy_env.contains_key("DBUS_SESSION_BUS_ADDRESS"), "login never inherits the host session bus");
    assert!(!env_of(&claude_id).contains_key("AGY_CLI_FORCE_FILE_TOKEN_STORAGE"), "claude login is untouched");
    assert!(!env_of(&codex_id).contains_key("AGY_CLI_FORCE_FILE_TOKEN_STORAGE"), "codex login is untouched");
    let _ = std::fs::remove_dir_all(&root);
}
