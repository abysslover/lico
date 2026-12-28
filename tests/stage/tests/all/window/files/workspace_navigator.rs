//! M03-P02: persistent workspace-grouped session navigator and adjustable text size across IPC, CLI, HTTP, and GUI.

use lico_stage::accounts::account;
use lico_stage::menus::MORE;
use lico_stage::{centre, claude_args, host, http, new_session, protocol, wait_until, Desk, Folder, Start};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

fn init_git_repo(repo: &Path) {
    std::fs::create_dir_all(repo).unwrap();
    let run = |args: &[&str]| {
        let st = Command::new("git").args(args).current_dir(repo).status().expect("git runs");
        assert!(st.success(), "git {args:?} failed");
    };
    run(&["init", "-q", "-b", "main"]);
    run(&["config", "user.email", "test@example.com"]);
    run(&["config", "user.name", "Test"]);
    std::fs::write(repo.join("README.md"), "hello\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-q", "-m", "init"]);
}

#[test]
fn settings_group_by_and_font_px_across_ipc_cli_and_http() {
    let folder = Folder::new();
    let token_file = folder.join("http.token");
    let h = host(
        &folder,
        Start::default()
            .args(claude_args(&folder))
            .arg("--http-port")
            .arg("auto")
            .arg("--http-token-file")
            .arg(&token_file),
    );
    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    let port = h.http_port.expect("http port");
    let mut conn = h.conn();

    let st0 = conn.call(json!({"op": "status"}));
    assert_eq!(st0["ok"], 1);
    assert_eq!(protocol::reply("status", &st0), Vec::<String>::new());
    assert_eq!(st0["settings"]["group_by"], "account");
    assert_eq!(st0["settings"]["font_px"], 14);

    let (code, http_get) = http::api(port, &token, "GET", "/v1/settings", None);
    assert_eq!(code, 200);
    assert_eq!(http_get["settings"]["group_by"], "account");
    assert_eq!(http_get["settings"]["font_px"], 14);

    let r_cli = h.cli(&["settings", "--group-by", "workspace", "--font-size", "18"]);
    assert!(r_cli.status.success(), "{}", String::from_utf8_lossy(&r_cli.stderr));
    let parsed: Value = serde_json::from_slice(&r_cli.stdout).unwrap();
    assert_eq!(parsed["settings"]["group_by"], "workspace");
    assert_eq!(parsed["settings"]["font_px"], 18);
    assert_eq!(protocol::reply("settings.set", &parsed), Vec::<String>::new());

    let (code, http_post) = http::api(port, &token, "POST", "/v1/settings", Some(json!({"font_px": 12})));
    assert_eq!(code, 200);
    assert_eq!(http_post["settings"]["group_by"], "workspace");
    assert_eq!(http_post["settings"]["font_px"], 12);

    assert_eq!(http::api(port, &token, "POST", "/v1/settings", Some(json!({"font_px": 9}))).0, 400);
    assert_eq!(http::api(port, &token, "POST", "/v1/settings", Some(json!({"group_by": "invalid"}))).0, 400);
    assert_eq!(conn.call(json!({"op": "settings.set", "font_px": 24}))["error"], "bad_request");
}

#[test]
fn gui_workspace_grouping_rolls_worktrees_up_and_font_size_persists_across_window_reopen() {
    let desk = Desk::new();
    let repo = desk.folder.join("alpha-repo");
    init_git_repo(&repo);
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let a1 = account(&mut conn, "claude", "TeamA");
    let a2 = account(&mut conn, "claude", "TeamB");

    // Session 1 in repo root on account a1; Session 2 in git worktree of same repo on account a2; Session 3 scratch on a1.
    let r1 = conn.ok(json!({
        "op": "session.create",
        "kind": "claude",
        "account": a1,
        "mode": "auto",
        "cwd": repo,
        "name": "main-work",
    }));
    let s1 = r1["session"].as_str().unwrap().to_string();
    let r2 = conn.ok(json!({
        "op": "session.create",
        "kind": "claude",
        "account": a2,
        "mode": "auto",
        "cwd": repo,
        "worktree_branch": "feat-wt",
        "name": "wt-work",
    }));
    let s2 = r2["session"].as_str().unwrap().to_string();
    let (s3, _) = new_session(&mut conn, "claude", json!({"account": a1, "mode": "auto"}));
    wait_until(|| {
        let sessions = conn.ok(json!({"op": "status"}))["sessions"].as_array().cloned().unwrap_or_default();
        [&s1, &s2, &s3].iter().all(|id| {
            sessions.iter().any(|s| s["session"] == id.as_str() && s["state"] == "running")
        })
    });

    let window = desk.candidate(&["--ui", "--menu"]);
    window.focus();
    let state = window.until(|u| {
        u["rows"].as_array().is_some_and(|r| r.len() == 3)
            && u["layout"]["rows"].as_array().is_some_and(|r| !r.is_empty())
            && u["list_text"].as_str().is_some_and(|lt| lt.contains("claude / TeamA") && lt.contains("claude / TeamB"))
    });
    assert_eq!(state["settings"]["group_by"], "account");
    assert_eq!(state["settings"]["font_px"], 14);
    let lt = state["list_text"].as_str().unwrap_or("");
    assert!(lt.contains("claude / TeamA") && lt.contains("claude / TeamB"), "{lt}");

    let row_h = |u: &Value| {
        u["layout"]["rows"][0][1].as_f64().unwrap() - u["layout"]["rows"][0][0].as_f64().unwrap()
    };
    let row_h_14 = row_h(&state);

    // Toggle grouping to workspace via Ctrl+Shift+G: s1 and worktree s2 roll up under `workspace / alpha-repo`.
    window.key("ctrl+shift+g");
    let state = window.until(|u| u["settings"]["group_by"] == "workspace");
    let lines: Vec<&str> = state["list_text"].as_str().unwrap_or("").lines().collect();
    assert!(
        lines.contains(&"workspace / alpha-repo") && lines.contains(&"workspace / (scratch)"),
        "{lines:?}"
    );
    let repo_idx = lines.iter().position(|l| *l == "workspace / alpha-repo").unwrap();
    let next_hdr = (repo_idx + 1..lines.len())
        .find(|&i| lines[i].starts_with("workspace / "))
        .unwrap_or(lines.len());
    let under_repo = lines[repo_idx + 1..next_hdr].join("\n");
    assert!(
        under_repo.contains("main-work") && under_repo.contains("wt-work") && under_repo.contains("(wt)"),
        "{under_repo}"
    );

    // Increase font size twice via Ctrl+= and once via More menu -> 17 px; row height grows measurably.
    window.key("ctrl+equal");
    window.until(|u| u["settings"]["font_px"] == 15);
    window.key("ctrl+equal");
    window.until(|u| u["settings"]["font_px"] == 16);
    window.key("alt+m");
    let reveal_in = |text: &str| {
        window
            .menu_reveal(MORE, &|label| label == text)
            .unwrap_or_else(|| panic!("menu entry not found: {text:?}"))
    };
    assert_eq!(reveal_in("Group sessions: workspace")["enabled"], true);
    assert_eq!(reveal_in("Text size: 14 px (reset)")["enabled"], true);
    window.click(centre(&reveal_in("Text size: larger")["rect"]));
    let state = window.until(|u| {
        u["settings"]["font_px"] == 17 && u["layout"]["rows"].as_array().is_some_and(|r| !r.is_empty())
    });
    let row_h_17 = row_h(&state);
    assert!(row_h_17 > row_h_14 + 2.5, "row_h_17={row_h_17} row_h_14={row_h_14}");

    // Reopen window against same host: workspace grouping and 17 px font size persist, and Ctrl+0 resets to 14 px.
    window.kill();
    drop(window);
    let window = desk.candidate(&["--ui", "--menu"]);
    window.focus();
    let state = window.until(|u| {
        u["rows"].as_array().is_some_and(|r| r.len() == 3) && u["settings"]["font_px"] == 17
    });
    assert_eq!(state["settings"]["group_by"], "workspace");
    assert!(state["list_text"].as_str().unwrap_or("").contains("workspace / alpha-repo"));
    window.key("ctrl+0");
    let state = window.until(|u| u["settings"]["font_px"] == 14);
    assert!(
        (row_h(&state) - row_h_14).abs() < 0.5,
        "row_h={} expected={row_h_14}",
        row_h(&state)
    );
}
