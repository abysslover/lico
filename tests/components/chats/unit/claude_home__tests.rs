use super::*;

#[test]
fn the_hosts_own_home_is_the_config_dir_else_dot_claude_in_the_home_and_never_a_relative_path() {
    use std::ffi::OsString;
    let var = |text: &str| Some(OsString::from(text));
    assert_eq!(host_home(var("/cfg"), var("/users/p")), Some(PathBuf::from("/cfg")), "the program's own variable first");
    assert_eq!(host_home(None, var("/users/p")), Some(PathBuf::from("/users/p/.claude")));
    assert_eq!(host_home(var("cfg"), var("/users/p")), None, "a relative CLAUDE_CONFIG_DIR is no home, and the other variable is not tried instead");
    assert_eq!(host_home(None, var("home/p")), None);
    assert_eq!(host_home(None, None), None);
}

#[test]
fn an_account_keeps_its_conversations_as_long_as_the_person_said_for_their_own() {
    let root = std::env::temp_dir().join(format!("lico-retention-{}", std::process::id()));
    let (own, account) = (root.join("own"), root.join("account"));
    for dir in [&own, &account] { std::fs::create_dir_all(dir).unwrap(); }
    let given = |to: Option<&Path>| serde_json::to_string(&retention_of(Some(&own), to)).unwrap();
    assert_eq!(given(Some(&account)), "{}", "the person said nothing");
    std::fs::write(own.join("settings.json"), r#"{"cleanupPeriodDays": 3650, "model": "m"}"#).unwrap();
    assert_eq!(given(Some(&account)), r#"{"cleanupPeriodDays":3650}"#);
    assert_eq!(given(None), r#"{"cleanupPeriodDays":3650}"#, "a home on another computer is not read");
    std::fs::write(account.join("settings.json"), r#"{"autoCompactWindow": 150000}"#).unwrap();
    assert_eq!(given(Some(&account)), r#"{"cleanupPeriodDays":3650}"#, "a word about something else is none about this");
    std::fs::write(account.join("settings.json"), r#"{"cleanupPeriodDays": 90}"#).unwrap();
    assert_eq!(given(Some(&account)), "{}", "the account has its own word");
    std::fs::write(account.join("settings.json"), "{}").unwrap();
    for wrong in ["0", "-1", "\"3650\"", "1.5"] {
        std::fs::write(own.join("settings.json"), format!(r#"{{"cleanupPeriodDays": {wrong}}}"#)).unwrap();
        assert_eq!(given(Some(&account)), "{}", "{wrong} is no number of days");
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_account_is_given_the_persons_own_length_of_a_conversation_and_nothing_else_of_the_file() {
    let root = std::env::temp_dir().join(format!("lico-compaction-{}", std::process::id()));
    let (own, account) = (root.join("own"), root.join("account"));
    for dir in [&own, &account] { std::fs::create_dir_all(dir).unwrap(); }
    assert!(compaction_of(Some(&own), Some(&account)).is_empty(), "no file, no word");
    std::fs::write(own.join("settings.json"), r#"{"autoCompactEnabled": true, "autoCompactWindow": 300000, "env": {"A_NAME": "x"}, "model": "m"}"#).unwrap();
    assert_eq!(serde_json::to_string(&compaction_of(Some(&own), Some(&account))).unwrap(), r#"{"autoCompactEnabled":true,"autoCompactWindow":300000}"#);
    std::fs::write(account.join("settings.json"), r#"{"autoCompactWindow": 150000}"#).unwrap();
    assert!(compaction_of(Some(&own), Some(&account)).is_empty(), "the account has its own word");
    std::fs::write(account.join("settings.json"), r#"{"modelSettings": {"m": {"autoCompactWindow": 150000}}}"#).unwrap();
    assert!(compaction_of(Some(&own), Some(&account)).is_empty(), "also when it is said of one model");
    assert_eq!(compaction_of(Some(&own), None).len(), 2, "a home on another computer is not read");
    std::fs::write(account.join("settings.json"), "not json").unwrap();
    std::fs::write(own.join("settings.json"), r#"{"modelSettings": {"m": {"autoCompactWindow": 200000, "effortLevel": "high"}, "n": {"effortLevel": "low"}}}"#).unwrap();
    assert_eq!(serde_json::to_string(&compaction_of(Some(&own), Some(&account))).unwrap(), r#"{"modelSettings":{"m":{"autoCompactWindow":200000}}}"#, "the window of a model goes with it, and nothing else of the model");
    std::fs::write(own.join("settings.json"), r#"{"autoCompactWindow": {"a": 1}}"#).unwrap();
    assert!(compaction_of(Some(&own), Some(&account)).is_empty(), "a value of another kind is not passed on");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_skills_that_came_from_claude_ai_are_off_by_name_and_those_of_the_person_and_their_own_word_stay() {
    let home = std::env::temp_dir().join(format!("lico-synced-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(Value::Object(without_of(None, None)), json!({"disableClaudeAiConnectors": true}), "a home nobody can name");
    assert_eq!(Value::Object(without_of(Some(&home), None)), json!({"disableClaudeAiConnectors": true}), "a home where nothing was copied yet");
    let bucket = home.join("skills/synced/one_two");
    std::fs::create_dir_all(bucket.join("pdf")).unwrap();
    std::fs::write(home.join("skills/synced/.bucket-one_two"), "").unwrap();
    let skill = |name: &str, source: &str| json!({"name": name, "skillId": name, "source": source});
    let list = json!({"lastUpdated": 1, "skills": [skill("pdf", "anthropic"), skill("docs", "anthropic-example"), skill("xlsx", "anthropic"), skill("my-own", "user"), skill("a b\"", "anthropic"), {"name": "nameless"}]});
    std::fs::write(bucket.join("manifest.json"), list.to_string()).unwrap();
    std::fs::write(home.join("settings.json"), r#"{"skillOverrides": {"anthropic-skills:xlsx": "name-only"}}"#).unwrap();
    let off = json!({"anthropic-skills:docs": "off", "anthropic-skills:pdf": "off"});
    assert_eq!(Value::Object(without_of(Some(&home), None)), json!({"disableClaudeAiConnectors": true, "skillOverrides": off}));
    assert_eq!(Value::Object(skills_off(&home, None)), json!({"skillOverrides": off}));
    let fresh = home.join("fresh");
    assert_eq!(Value::Object(skills_off(&fresh, Some(&home))), json!({"skillOverrides": {"anthropic-skills:docs": "off", "anthropic-skills:pdf": "off", "anthropic-skills:xlsx": "off"}}), "the first session of an account: the names of the host's own home, and not its settings");
    assert!(bucket.join("pdf").is_dir() && bucket.join("manifest.json").is_file(), "no file is touched");
    std::fs::write(bucket.join("manifest.json"), "[1, ").unwrap();
    assert!(skills_off(&home, None).is_empty(), "a list that cannot be read switches nothing off");
    let _ = std::fs::remove_dir_all(&home);
}
