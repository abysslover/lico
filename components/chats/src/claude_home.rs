//! The home of the Claude Code program that the host gives a session. The reader of the program's record (`lico_claude_record`) is handed a home and knows nothing of accounts;
//! which home is a question for the accounts of the host, so it is answered here.

use std::path::{Path, PathBuf};

use lico_core::core::Shared;
use serde_json::{json, Map, Value};

use crate::port::AccountsPort;

/// The host's own default Claude home (`CLAUDE_CONFIG_DIR`, else `$HOME/.claude`), when absolute.
pub fn default_home() -> Option<PathBuf> {
    host_home(std::env::var_os("CLAUDE_CONFIG_DIR"), std::env::var_os("HOME"))
}

/// The home the host gives a Claude program for a session: the private one of the account the session is bound to, else the host's own (`CLAUDE_CONFIG_DIR`, else `$HOME/.claude`),
/// as `claude.rs` starts the program. None when the account is gone or the host has no absolute home to name.
pub fn home_of(shared: &Shared, account: Option<&str>, port: &dyn AccountsPort) -> Option<PathBuf> {
    match account {
        Some(account) => absolute(port.provider_home(shared, account)?),
        None => default_home(),
    }
}

/// The two settings of Claude Code that say when it makes a conversation shorter by itself.
const WINDOW: &str = "autoCompactWindow";
const COMPACTION: [&str; 2] = ["autoCompactEnabled", WINDOW];
/// More than a settings file of a person holds.
const MAX_SETTINGS: u64 = 1024 * 1024;

/// What the person set for their own Claude Code about making a conversation shorter, and what the home of an account does not say itself (M31-P07x): a session that is bound to an account is
/// started with it (`--settings`), so that a conversation is as long there as everywhere else. Only these values are read; nothing else of the file leaves this function.
pub fn compaction_for(account_home: &Path) -> Map<String, Value> {
    compaction_of(default_home().as_deref(), Some(account_home))
}

/// The same for an account whose home is on another computer, where the host reads no file.
pub fn own_compaction() -> Map<String, Value> {
    compaction_of(default_home().as_deref(), None)
}

/// For how many days Claude Code keeps the record of a conversation. Without the setting it deletes, when it starts, every record that nobody wrote for 30 days.
const RETENTION: &str = "cleanupPeriodDays";

/// How long the person has their own Claude Code keep a conversation, for a session that is bound to an account whose home does not say it itself (M33-P56): the conversations held there would be deleted
/// after 30 days, whatever the person set. Measured with 2.1.358: the program follows what `--settings` says of it.
pub fn retention_for(account_home: &Path) -> Map<String, Value> {
    retention_of(default_home().as_deref(), Some(account_home))
}

/// The same for an account whose home is on another computer, where the host reads no file.
pub fn own_retention() -> Map<String, Value> {
    retention_of(default_home().as_deref(), None)
}

fn retention_of(own: Option<&Path>, account_home: Option<&Path>) -> Map<String, Value> {
    let days = |home: &Path| settings_of(home)[RETENTION].as_u64().filter(|days| *days > 0);
    if account_home.and_then(days).is_some() {
        return Map::new();
    }
    own.and_then(days).map(|days| (RETENTION.to_string(), json!(days))).into_iter().collect()
}

fn compaction_of(own: Option<&Path>, account_home: Option<&Path>) -> Map<String, Value> {
    if !account_home.map(said_in).unwrap_or_default().is_empty() {
        return Map::new(); // the account has its own word about it
    }
    own.map(said_in).unwrap_or_default()
}

/// The prefix Claude Code gives the name of a skill of Anthropic that it copied from the claude.ai account.
const SYNCED: &str = "anthropic-skills:";
/// More skills than an account has; more words than this would only make the command of the start longer.
const MAX_SYNCED: usize = 200;

/// What keeps the skills and the connectors of claude.ai out of a session (M33-P58): their descriptions stand in every context, about 6,000 tokens, before the first word. A skill is switched off by its
/// name and no file is touched: the names are those the program wrote beside its copies in `home`, so they are read at each start. The skills the person made themselves stay, and so does each one that
/// the settings of the home name. A home where the program has copied nothing yet gets the names of the host's own home, for it copies them while its first session runs. Measured with 2.1.358: 30,360 tokens at
/// the first request became 24,106, and a name the program does not know does no harm.
pub fn without_claude_ai(home: Option<&Path>) -> Map<String, Value> {
    without_of(home, default_home().as_deref())
}

fn without_of(home: Option<&Path>, own: Option<&Path>) -> Map<String, Value> {
    let mut said: Map<String, Value> = [("disableClaudeAiConnectors".to_string(), json!(true))].into_iter().collect();
    said.extend(home.map(|home| skills_off(home, own)).unwrap_or_default());
    said
}

/// The skills among it.
fn skills_off(home: &Path, own: Option<&Path>) -> Map<String, Value> {
    let named = &settings_of(home)["skillOverrides"];
    let copied = synced_in(home).into_iter().chain(own.map(synced_in).unwrap_or_default());
    let mut names: Vec<String> = copied.map(|name| format!("{SYNCED}{name}")).filter(|name| named.get(name).is_none()).collect();
    names.sort();
    names.dedup();
    let off: Map<String, Value> = names.into_iter().take(MAX_SYNCED).map(|name| (name, json!("off"))).collect();
    if off.is_empty() { Map::new() } else { [("skillOverrides".to_string(), Value::Object(off))].into_iter().collect() }
}

/// The skills of Anthropic that the program copied into a home: the lists it keeps in `skills/synced/ACCOUNT/manifest.json`.
fn synced_in(home: &Path) -> Vec<String> {
    let plain = |name: &&str| !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let of = |list: Value| -> Vec<String> {
        let skills = list["skills"].as_array().into_iter().flatten().filter(|s| s["source"].as_str().is_some_and(|from| from.starts_with("anthropic")));
        skills.filter_map(|s| s["name"].as_str().filter(plain).map(String::from)).collect()
    };
    std::fs::read_dir(home.join("skills/synced")).into_iter().flatten().flatten().flat_map(|bucket| of(object_in(&bucket.path().join("manifest.json")))).collect()
}

/// The settings file of a home; null for one that is not there or cannot be read.
fn settings_of(home: &Path) -> Value {
    object_in(&home.join("settings.json"))
}

/// A file that holds one JSON value; null for one that is not there, cannot be read or is too large.
fn object_in(path: &Path) -> Value {
    let usable = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_SETTINGS);
    usable.then(|| std::fs::read(path).ok()).flatten().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// What the settings file of a home says of it: the two settings, and the window of a model (`/autocompact` writes it there, and the help of 2.1.358 says that it goes before the general one).
fn said_in(home: &Path) -> Map<String, Value> {
    let file = settings_of(home);
    let mut said: Map<String, Value> = COMPACTION.iter().filter(|key| file[**key].is_boolean() || file[**key].is_u64()).map(|key| (key.to_string(), file[*key].clone())).collect();
    let of_models: Map<String, Value> = file["modelSettings"].as_object().into_iter().flatten().filter(|(_, of)| of[WINDOW].is_u64()).map(|(model, of)| (model.clone(), json!({WINDOW: of[WINDOW]}))).collect();
    if !of_models.is_empty() {
        said.insert("modelSettings".into(), Value::Object(of_models));
    }
    said
}

/// The host's own home for the program, given the two variables it is made from.
fn host_home(config_dir: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<PathBuf> {
    absolute(config_dir.map(PathBuf::from).or_else(|| home.map(|home| PathBuf::from(home).join(".claude")))?)
}

fn absolute(home: PathBuf) -> Option<PathBuf> {
    home.is_absolute().then_some(home) // a relative home would be read from wherever the host happens to stand
}

#[cfg(test)]
mod tests {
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
}
