use super::*;
use crate::wire::valid_name;

/// The part of `claude --help` of Claude Code 2.1.310 that names the two options (wrapped as the program wraps it).
const HELP: &str = "Usage: claude [options] [command] [prompt]\n\nOptions:\n  --effort <level>                      Effort level for the current session\n                                        (low, medium, high, xhigh, max)\n  --environment <environment_id>        Create a new cloud session that runs on\n                                        the given self-hosted environment\n  --fallback-model <model>              Enable automatic fallback to specified\n                                        model(s) when the default model is\n  --model <model>                       Model for the current session. Provide\n                                        an alias for the latest model (e.g.\n                                        'fable', 'opus', or 'sonnet') or a\n                                        model's full name.\n  -v, --version                         Output the version number\n";

/// The table of what a name, a folder path, an input text and an account label may hold, that the protocol rule (`tests/stage/src/protocol.rs`) is tested against as well.
#[test]
fn the_name_folder_and_text_rules_agree_with_the_shared_table() {
    let table: Value = serde_json::from_str(include_str!("../../../fixtures/text_rules.json")).unwrap();
    let entries = |rule: &str, kind: &str| -> Vec<(String, String)> {
        table[rule][kind].as_array().unwrap().iter().map(|e| {
            let text = e["text"].as_str().map(str::to_string).unwrap_or_else(|| e["unit"].as_str().unwrap().repeat(e["times"].as_u64().unwrap() as usize));
            (text, e["why"].as_str().unwrap().to_string())
        }).collect()
    };
    let rules: [(&str, fn(&str) -> bool); 4] = [
        ("name", valid_name),
        ("folder", valid_path_shape),
        ("text", |text| crate::wire::valid_text(&Value::String(text.to_string()))),
        ("label", |text| crate::wire::valid_label(&Value::String(text.to_string()))),
    ];
    for (rule, accepts) in rules {
        let wrong = |kind: &str, want: bool| entries(rule, kind).into_iter().filter(|(text, _)| accepts(text) != want).map(|(_, why)| why).collect::<Vec<_>>();
        assert_eq!(wrong("valid", true), Vec::<String>::new(), "{rule}: refused, but valid in the table");
        assert_eq!(wrong("invalid", false), Vec::<String>::new(), "{rule}: accepted, but invalid in the table");
    }
}

#[test]
fn a_stored_record_gives_back_only_fields_of_the_right_shape() {
    let text = |last: Value| json!({"folders": ["/a", "relative/ok-as-a-list-entry?", 7, "/b\0c"], "last": last}).to_string();
    let good = json!({"kind": "claude", "account": "acc-1", "mode": "default", "cwd": "/work/p", "model": "opus", "effort": "high"});
    assert_eq!(parse_record(&text(good.clone())).1, obj(good.clone()));
    assert_eq!(parse_record(&text(good)).0, ["/a"]);          // a list entry is a full path like `cwd` (a relative one would be read from the host's own folder)
    let bad = json!({"kind": "synthetic", "account": "", "mode": "ask", "cwd": "work", "model": "-x", "effort": "High"});
    assert_eq!(parse_record(&text(bad)).1, Map::new());
    assert_eq!(parse_record(&text(json!({"kind": 1, "model": ["opus"], "effort": null}))).1, Map::new());
    assert_eq!(parse_record("not json"), (Vec::new(), Map::new()));
    for kind in ["claude", "codex", "local", "agy"] {
        assert_eq!(parse_record(&json!({"last": {"kind": kind}}).to_string()).1, obj(json!({"kind": kind})), "{kind}");
    }
    assert_eq!(parse_record(&json!({"last": {"kind": "Agy"}}).to_string()).1, Map::new());
    assert_eq!(parse_record(&json!({"folders": (0..30).map(|n| format!("/f{n}")).collect::<Vec<_>>()}).to_string()).0.len(), RECENT);
}

#[test]
fn what_the_last_session_chose_is_kept_and_what_it_left_out_is_not() {
    let chosen = Settings { cwd: None, name: Some("n".into()), model: Some("opus".into()), effort: None, ..Settings::default() };
    assert_eq!(last_of("codex", None, "auto", &chosen), obj(json!({"kind": "codex", "mode": "auto", "model": "opus"})));
    let all = Settings { cwd: Some("/w".into()), name: None, model: Some("sonnet".into()), effort: Some("low".into()), ..Settings::default() };
    assert_eq!(last_of("claude", Some("a1"), "default", &all), obj(json!({"kind": "claude", "mode": "default", "account": "a1", "cwd": "/w", "model": "sonnet", "effort": "low"})));
}

#[test]
fn the_help_text_gives_the_levels_and_the_aliases_and_nothing_else() {
    let help = parse_help(HELP);
    assert_eq!(help.efforts, ["low", "medium", "high", "xhigh", "max"]);
    assert_eq!(help.models, ["fable", "opus", "sonnet"]);
    assert_eq!(help.issue, None);
}

#[test]
fn a_wrapper_that_leaves_a_process_holding_the_pipe_does_not_hold_the_help_reader() {
    let dir = std::env::temp_dir().join(format!("lico-help-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (script, left) = (dir.join("wrapper.sh"), dir.join("left.pid"));
    std::fs::write(&script, format!("cat <<'END'\n{HELP}END\nsleep 30 &\necho $! > {}\n", left.display())).unwrap();
    let child = Command::new("sh").arg(&script).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let started = Instant::now();
    let help = read_help(child, HELP_LIMIT, HELP_GRACE);
    let took = started.elapsed();
    let _ = Command::new("kill").arg(std::fs::read_to_string(&left).unwrap().trim()).status();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(took < HELP_LIMIT + Duration::from_secs(2), "{took:?}");
    assert_eq!((help.efforts.len(), help.models.len(), help.issue), (5, 3, None));
}

#[test]
fn a_help_text_without_the_entries_offers_nothing_and_says_why() {
    assert_eq!(parse_help("").issue, Some("help_unreadable"));
    let none = parse_help("Usage: tool\n\nOptions:\n  -v, --version   Output the version number\n");
    assert!(none.models.is_empty() && none.efforts.is_empty());
    assert_eq!(none.issue, Some("help_unrecognised"));
}

#[test]
fn only_the_scratch_workspace_of_a_real_session_id_is_ever_removed() {
    let base = std::env::temp_dir().join(format!("lico-folders-unit-{}", std::process::id()));
    let (root, outside) = (base.join("workspaces"), base.join("outside"));
    let file = |dir: &Path| {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("keep.txt"), "x").unwrap();
    };
    let id = "s0123456789abcdef";
    file(&root.join(id));
    file(&outside);
    remove_scratch_in(&root, id, false); // a session with a chosen folder has no scratch workspace to remove
    assert!(root.join(id).join("keep.txt").exists());
    remove_scratch_in(&root, "../outside", true); // not a session id: never joined to the root
    remove_scratch_in(&root, "s0123456789abcdef/../../outside", true);
    remove_scratch_in(&root, "", true);
    assert!(outside.join("keep.txt").exists());
    remove_scratch_in(&root, id, true);
    assert!(!root.join(id).exists());
    lico_os::unix::fs::symlink(&outside, root.join(id)).unwrap(); // a link in its place is not followed
    remove_scratch_in(&root, id, true);
    assert!(outside.join("keep.txt").exists());
    let _ = std::fs::remove_dir_all(&base);
}
