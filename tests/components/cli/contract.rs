//! Public contract of `lico-cli`: request builders, confirmation gates, usage text, and `mcp-stdio` entrypoints.

use lico_cli::{
    board_cli, choices_cli, cli, continue_cli, decision_cli, find_cli, login_cli, mcp_stdio,
    real_screen_cli, sandbox_cli, session_cli, settings_cli, terminal_cli,
};
use serde_json::json;
use std::path::Path;

#[test]
fn request_builders_cover_board_decision_find_continue_choices_settings_and_real_screen() {
    let cwd = Path::new("/work/proj");
    assert_eq!(
        board_cli::project_request(&["show"], cwd).unwrap(),
        json!({"op": "project.show", "dir": "/work/proj"})
    );
    assert_eq!(
        board_cli::board_request(&["cards", "--state", "open", "--limit", "5"], cwd).unwrap(),
        json!({"op": "board.cards", "dir": "/work/proj", "state": "open", "limit": 5})
    );
    assert_eq!(
        decision_cli::answer_request("answer", &["4", "A"], cwd, "4").unwrap(),
        json!({"op": "decision.answer", "card": 4, "option": "A", "dir": "/work/proj"})
    );
    assert_eq!(
        decision_cli::answer_request("answer", &["4", "A"], cwd, "9"),
        Err("not_confirmed")
    );
    assert_eq!(
        find_cli::request(&["cache", "--limit", "3"]).unwrap(),
        json!({"op": "find.words", "query": "cache", "limit": 3})
    );
    assert_eq!(find_cli::request(&["cache", "--sort", "between"]).unwrap(), json!({"op": "find.words", "query": "cache", "sorts": ["between"]}));
    assert_eq!(find_cli::request(&["cache", "--sort", "all"]), Err("usage"));
    assert_eq!(
        continue_cli::request("s1", &["codex"]).unwrap(),
        json!({"op": "session.continue", "session": "s1", "kind": "codex"})
    );
    assert_eq!(
        choices_cli::request("choose", "s1", &["--model", "sonnet"], || 2).unwrap(),
        json!({"op": "session.choose", "session": "s1", "generation": 2, "model": "sonnet"})
    );
    assert_eq!(
        real_screen_cli::parse_request(&["stop".into(), "--session".into(), "s1".into()]).unwrap(),
        json!({"op": "real_screen.stop", "session": "s1"})
    );
    let flag = |args: &[String], name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    assert_eq!(
        settings_cli::request(&["settings".into(), "--font-size".into(), "16".into()], flag).unwrap(),
        json!({"op": "settings.set", "font_px": 16})
    );
    assert!(cli::USAGE.contains("usage: lico"));
    assert_eq!(login_cli::code_of("  tok\n").as_deref(), Some("tok"));
    assert_eq!(mcp_stdio::run(&[]), 1);
}

#[test]
fn sandbox_and_terminal_builders_resolve_paths_and_reject_bad_usage() {
    let cwd = Path::new("/work/proj");
    let put = sandbox_cli::request_with_stdin(&["put", "--profile", "p1", "--job", "j1", "--src", "in.txt"], cwd, String::new).unwrap();
    assert_eq!(put, json!({"op": "sandbox.put", "profile": "p1", "job": "j1", "src": "/work/proj/in.txt"}));
    assert!(sandbox_cli::request_with_stdin(&["list"], cwd, String::new).is_err());

    let term = terminal_cli::request(&["open", "--cwd", "sub", "--size", "80x24"], cwd).unwrap();
    assert_eq!(term, json!({"op": "terminal.open", "cwd": "/work/proj/sub", "cols": 80, "rows": 24}));
    assert_eq!(
        terminal_cli::plain_text(&["show", "t1", "--text"], &json!({"ok": 1, "lines": [[["hi", 0, 0, 0]], []]})).as_deref(),
        Some("hi\n")
    );
}

#[test]
fn session_cli_contract_covers_local_flags_history_and_multimodal_wait() {
    let cwd = Path::new("/work/proj");
    let req = session_cli::create_request(
        &["--kind", "local", "--endpoint", "127.0.0.1:8000", "--api", "openai", "--model", "m", "--llm-ssh-host", "h", "--vision", "--no-thinking"],
        cwd,
    )
    .unwrap();
    assert_eq!(req["pane_host"], json!("local"));
    assert_eq!(req["vision"], json!(true));
    assert_eq!(req["enable_thinking"], json!(false));
    assert_eq!(session_cli::parse_history(&["s1"]), Ok(("s1".into(), session_cli::HistoryBefore::Latest, 100)));
    assert!(session_cli::wants_help(&["session".into(), "create".into(), "--help".into()]));
    assert!(!session_cli::wants_help(&["session".into(), "send".into(), "s1".into(), "--".into(), "--help".into()]));
    assert!(session_cli::validate_png_bytes(b"\x89PNG\r\n\x1a\n\x00").is_ok());
    assert_eq!(session_cli::validate_png_bytes(b"not-png"), Err("bad_image"));
}
