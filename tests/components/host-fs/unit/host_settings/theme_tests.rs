//! The setting `theme` (`M24-P11d`): the window's look, `dark` (the look it has always had, and the default), `light`, or `system` (the desktop's). The host only keeps the word; the window draws.

use super::{agy_chrome, claude_given, global_rules, settings_path, status_json, theme_value, update_settings, Patch};
use serde_json::{json, Map, Value};
use lico_os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// A state folder with a `handoff` folder in it, and the settings file's path there.
fn state() -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("lico-theme-{}", lico_util::random::random_hex(6)));
    let handoff = root.join("handoff");
    std::fs::create_dir_all(&handoff).unwrap();
    let file = settings_path(&handoff);
    (root, handoff, file)
}

fn write(file: &std::path::Path, text: &str, mode: u32) {
    std::fs::write(file, text).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn map(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[test]
fn the_theme_is_dark_without_a_file_without_the_key_and_with_any_word_that_is_not_one_of_three() {
    let (root, _, file) = state();
    assert_eq!(theme_value(&file), "dark", "no file at all");
    assert_eq!(theme_value(&root.join("no_such_folder").join("settings.json")), "dark", "not even the folder");
    for text in ["{}", r#"{"clipboard_write": true}"#, r#"{"theme": "dark"}"#, r#"{"theme": "Light"}"#, r#"{"theme": "blue"}"#, r#"{"theme": ""}"#, r#"{"theme": 3}"#, r#"{"theme": null}"#, "[1]", "not json"] {
        write(&file, text, 0o600);
        assert_eq!(theme_value(&file), "dark", "{text}");
    }
    for word in ["light", "system"] {
        write(&file, &format!(r#"{{"theme": "{word}"}}"#), 0o600);
        assert_eq!(theme_value(&file), word);
    }
    write(&file, r#"{"theme": "light"}"#, 0o666);
    assert_eq!(theme_value(&file), "dark", "a file that others can write says nothing (as for every setting)");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn status_says_the_theme_only_while_it_is_not_dark_so_that_an_older_window_reads_what_it_always_read() {
    let (root, handoff, file) = state();
    let plain = status_json(&handoff);
    assert!(plain.get("theme").is_none(), "dark is the default and has no field: {plain}");
    assert_eq!(plain, json!({"clipboard_write": false, "agent_panes": true, "notifications": true, "group_by": "account", "font_px": 14}));
    write(&file, r#"{"theme": "light"}"#, 0o600);
    assert_eq!(status_json(&handoff)["theme"], json!("light"));
    write(&file, r#"{"theme": "system"}"#, 0o600);
    assert_eq!(status_json(&handoff)["theme"], json!("system"));
    write(&file, r#"{"theme": "dark"}"#, 0o600);
    assert!(status_json(&handoff).get("theme").is_none(), "a stored dark is no field either");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_patch_takes_one_of_three_words_and_answers_with_the_settings() {
    let (root, handoff, file) = state();
    for word in ["light", "system"] {
        let answer = update_settings(&handoff, Patch { theme: Some(word), ..Default::default() }).unwrap();
        assert_eq!(answer["settings"]["theme"], json!(word), "the answer carries it");
        assert_eq!(theme_value(&file), word, "and the file keeps it");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    for word in ["Light", "LIGHT", "", "auto", "night", "dark ", "0"] {
        assert_eq!(update_settings(&handoff, Patch { theme: Some(word), ..Default::default() }), Err("bad_request"), "{word:?}");
    }
    assert_eq!(theme_value(&file), "system", "a refused word changes nothing");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn dark_takes_the_key_out_and_every_other_key_stays() {
    let (root, handoff, file) = state();
    write(&file, r#"{"notifications": false, "font_px": 17}"#, 0o600);
    update_settings(&handoff, Patch { theme: Some("light"), ..Default::default() }).unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved, json!({"notifications": false, "font_px": 17, "theme": "light"}), "the other keys are kept");
    update_settings(&handoff, Patch { theme: Some("dark"), ..Default::default() }).unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved, json!({"notifications": false, "font_px": 17}), "dark is the default: the key goes, the file is what it was");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_patch_of_the_map_takes_the_theme_and_only_a_word() {
    assert_eq!(Patch::of_map(&map(json!({"theme": "light"}))).theme, Some("light"));
    assert_eq!(Patch::of_map(&map(json!({"theme": 3}))).theme, None, "a number is no theme");
    assert_eq!(Patch::of_map(&map(json!({"group_by": "workspace"}))).theme, None);
}

#[test]
fn chat_verbosity_defaults_to_chat_persists_detail_and_clears_back_to_default() {
    use super::chat_verbosity_value;
    let (root, handoff, file) = state();
    assert_eq!(chat_verbosity_value(&file), "chat");
    assert!(status_json(&handoff).get("chat_verbosity").is_none());

    let rep = update_settings(&handoff, Patch { chat_verbosity: Some("detail"), ..Default::default() }).unwrap();
    assert_eq!(rep["settings"]["chat_verbosity"], json!("detail"));
    assert_eq!(chat_verbosity_value(&file), "detail");

    assert_eq!(update_settings(&handoff, Patch { chat_verbosity: Some("verbose"), ..Default::default() }), Err("bad_request"));

    let back = update_settings(&handoff, Patch { chat_verbosity: Some("chat"), ..Default::default() }).unwrap();
    assert!(back["settings"].get("chat_verbosity").is_none());
    assert_eq!(chat_verbosity_value(&file), "chat");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn claude_reaches_the_chrome_of_the_person_only_when_they_said_so() {
    let (root, handoff, file) = state();
    assert!(!claude_given(&file, "claude_chrome") && status_json(&handoff).get("claude_chrome").is_none(), "off, and nothing is said");
    let on = update_settings(&handoff, Patch { claude_chrome: Some(true), ..Default::default() }).unwrap();
    assert!(claude_given(&file, "claude_chrome") && on["settings"]["claude_chrome"] == json!(true));
    update_settings(&handoff, Patch { claude_chrome: Some(false), ..Default::default() }).unwrap();
    assert!(!claude_given(&file, "claude_chrome") && !std::fs::read_to_string(&file).unwrap_or_default().contains("claude_chrome"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn agy_reaches_the_chrome_of_the_person_by_default_until_they_say_no() {
    let (root, handoff, file) = state();
    assert!(agy_chrome(&file) && status_json(&handoff).get("agy_chrome").is_none(), "on by default, nothing written");
    let off = update_settings(&handoff, Patch { agy_chrome: Some(false), ..Default::default() }).unwrap();
    assert!(!agy_chrome(&file) && !claude_given(&file, "claude_chrome") && off["settings"]["agy_chrome"] == json!(false));
    let on = update_settings(&handoff, Patch { agy_chrome: Some(true), ..Default::default() }).unwrap();
    assert!(agy_chrome(&file) && on["settings"].get("agy_chrome").is_none() && !std::fs::read_to_string(&file).unwrap_or_default().contains("agy_chrome"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn claude_has_the_skills_and_connectors_of_claude_ai_only_when_the_person_said_so() {
    let (root, handoff, file) = state();
    assert!(!claude_given(&file, "claude_ai") && status_json(&handoff).get("claude_ai").is_none(), "off, and nothing is said");
    let on = update_settings(&handoff, Patch { claude_ai: Some(true), ..Default::default() }).unwrap();
    assert!(claude_given(&file, "claude_ai") && !claude_given(&file, "claude_chrome") && on["settings"]["claude_ai"] == json!(true));
    update_settings(&handoff, Patch { claude_ai: Some(false), ..Default::default() }).unwrap();
    assert!(!claude_given(&file, "claude_ai") && !std::fs::read_to_string(&file).unwrap_or_default().contains("claude_ai"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_account_reads_the_rules_of_the_person_until_they_say_no_and_only_the_no_is_kept() {
    let (root, handoff, file) = state();
    assert!(global_rules(&file) && status_json(&handoff).get("global_rules").is_none());
    let off = update_settings(&handoff, Patch { global_rules: Some(false), ..Default::default() }).unwrap();
    assert!(!global_rules(&file) && off["settings"]["global_rules"] == json!(false));
    update_settings(&handoff, Patch { global_rules: Some(true), ..Default::default() }).unwrap();
    assert!(global_rules(&file) && !std::fs::read_to_string(&file).unwrap_or_default().contains("global_rules"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_call_tab_is_shown_until_the_person_hides_it_and_only_the_hidden_one_is_kept() {
    let (root, handoff, file) = state();
    assert!(status_json(&handoff).get("call_tab").is_none(), "shown: nothing is said");
    let hidden = update_settings(&handoff, Patch { call_tab: Some(false), ..Default::default() }).unwrap();
    assert_eq!((&hidden["settings"]["call_tab"], &status_json(&handoff)["call_tab"]), (&json!(false), &json!(false)));
    assert!(std::fs::read_to_string(&file).unwrap().contains("call_tab"));
    let shown = update_settings(&handoff, Patch { call_tab: Some(true), ..Default::default() }).unwrap();
    assert!(shown["settings"].get("call_tab").is_none() && !std::fs::read_to_string(&file).unwrap_or_default().contains("call_tab"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn fold_answers_defaults_to_false_persists_true_and_clears_back_to_default() {
    use super::fold_answers_enabled;
    let (root, handoff, file) = state();
    assert!(!fold_answers_enabled(&file));
    assert!(status_json(&handoff).get("fold_answers").is_none());

    let rep = update_settings(&handoff, Patch { fold_answers: Some(true), ..Default::default() }).unwrap();
    assert_eq!(rep["settings"]["fold_answers"], json!(true));
    assert!(fold_answers_enabled(&file));

    let back = update_settings(&handoff, Patch { fold_answers: Some(false), ..Default::default() }).unwrap();
    assert!(back["settings"].get("fold_answers").is_none());
    assert!(!fold_answers_enabled(&file));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_language_is_english_until_the_person_chooses_another_and_english_takes_the_key_out() {
    use super::language_value;
    let (root, handoff, file) = state();
    assert_eq!(language_value(&file), "en");
    for text in [r#"{"language": "KO"}"#, r#"{"language": "fr"}"#, r#"{"language": 1}"#, "not json"] {
        write(&file, text, 0o600);
        assert_eq!(language_value(&file), "en", "{text}");
        assert!(status_json(&handoff).get("language").is_none(), "{text}");
    }
    write(&file, r#"{"font_px": 17}"#, 0o600);
    let answer = update_settings(&handoff, Patch::of_map(&map(json!({"language": "ko"})))).unwrap();
    assert_eq!((answer["settings"]["language"].as_str(), language_value(&file)), (Some("ko"), "ko"));
    for word in ["", "KO", "korean", "en "] {
        assert_eq!(update_settings(&handoff, Patch { language: Some(word), ..Default::default() }), Err("bad_request"), "{word:?}");
    }
    assert_eq!(status_json(&handoff)["language"], json!("ko"), "a refused word changes nothing");
    let back = update_settings(&handoff, Patch { language: Some("en"), ..Default::default() }).unwrap();
    assert!(back["settings"].get("language").is_none());
    let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved, json!({"font_px": 17}), "the other keys are kept");
    let _ = std::fs::remove_dir_all(&root);
}
