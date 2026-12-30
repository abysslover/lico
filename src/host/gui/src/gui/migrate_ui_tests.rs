//! Unit tests for Slice 5 GUI surface (`migrate_ui.rs`):
//! - Menu & right-click visibility rules (`chatmenu`, `dirmenu`, `menu`).
//! - `SessionMove`: prefill, `Tab` mode cycling (`auto` / `in_place` / `renew`), exact IPC request payload, completion & error paths.
//! - `ProjectMigrate`: `AskDir` -> `dry_run` `Preview` -> `blocking` highlight -> `M` mode toggle -> `Y` confirm -> sidebar navigates to `<NEW>` & refreshes `status`/`chats`.
//! - `N` / `Esc` cancellation and Korean localization coverage.

use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};

use lico_gui_primitives::lang::{self, Lang};
use lico_os::unix::net::UnixListener;
use serde_json::{json, Value};

use super::*;
use crate::gui::chatmenu::{self, Kind as ChatKind};
use crate::gui::dirmenu::{self, Ctx as DirCtx, Kind as DirKind};
use crate::gui::menu::Cmd;
use crate::gui::scroll_oracle::app;
use crate::gui::ui::Row;

fn local_row(provider: &str, state: &str, cwd: &str) -> Row {
    Row {
        session: "sess-abc12345".into(),
        provider: provider.into(),
        state: state.into(),
        generation: 4,
        cwd: cwd.into(),
        model: "Opus".into(),
        effort: "high".into(),
        ..Default::default()
    }
}

fn spawn_mock_host(replies: Vec<Value>) -> (String, Arc<Mutex<Vec<Value>>>, std::thread::JoinHandle<()>) {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("lico_migrate_ui_test_{}_{id}.sock", std::process::id()));
    let _ = std::fs::remove_file(&base);
    let listener = UnixListener::bind(&base).expect("bind mock socket");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_bg = Arc::clone(&seen);
    let base_bg = base.clone();
    let handle = std::thread::spawn(move || {
        for reply in replies {
            let Ok((mut stream, _)) = listener.accept() else { break };
            let mut line = String::new();
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            if reader.read_line(&mut line).is_ok() {
                if let Ok(req) = serde_json::from_str::<Value>(&line) {
                    seen_bg.lock().unwrap().push(req);
                }
            }
            let out = format!("{reply}\n");
            let _ = stream.write_all(out.as_bytes());
        }
        let _ = std::fs::remove_file(&base_bg);
    });
    (base.to_string_lossy().into_owned(), seen, handle)
}

#[test]
fn move_session_visibility_rules_match_supported_providers_and_exclusions() {
    let mut a = app(1.0, false);
    a.session = "sess-abc12345".into();
    assert_eq!(a.move_session_reason(), Some("no session is open"));

    for provider in ["claude", "codex", "agy", "local"] {
        a.ui.rows = vec![local_row(provider, "running", "/work/old")];
        assert_eq!(a.move_session_reason(), None, "{provider} running local should be eligible");
        a.ui.rows[0].state = "disconnected".into();
        assert_eq!(a.move_session_reason(), None, "{provider} disconnected local should be eligible");
    }

    // Exclusions: exited, pinned Bot, remote SSH, git worktree, unsupported provider
    a.ui.rows = vec![local_row("claude", "exited", "/work/old")];
    assert_eq!(a.move_session_reason(), Some("the session has ended"));

    a.ui.rows = vec![Row { bot: "bot-1".into(), ..local_row("claude", "running", "/work/old") }];
    assert_eq!(a.move_session_reason(), Some("pinned Bot cannot move here"));

    a.ui.rows = vec![Row { ssh_host: "gpu-box".into(), ..local_row("claude", "running", "/work/old") }];
    assert_eq!(a.move_session_reason(), Some("this machine only"));

    a.ui.rows = vec![Row { worktree_repo: "/work/repo".into(), worktree_branch: "feat".into(), ..local_row("claude", "running", "/work/wt") }];
    assert_eq!(a.move_session_reason(), Some("git worktree session cannot move"));

    a.ui.rows = vec![local_row("terminal", "running", "/work/old")];
    assert_eq!(a.move_session_reason(), Some("not a provider session"));
}

#[test]
fn migrate_project_reason_and_dirmenu_visibility() {
    let mut a = app(1.0, false);
    assert_eq!(a.migrate_project_reason(), Some("no folder here"));
    a.ui.sidebar.cwd = "/work/proj".into();
    assert_eq!(a.migrate_project_reason(), None);
    a.ui.sidebar.ssh_host = Some("srv".into());
    assert_eq!(a.migrate_project_reason(), Some("this machine only"));
    a.ui.sidebar.ssh_host = None;
    a.ui.sidebar.global_scope = true;
    assert_eq!(a.migrate_project_reason(), Some("no folder here"));

    let local = dirmenu::items(&DirCtx { listed: true, ..DirCtx::default() });
    let mp = local.iter().find(|i| i.kind == DirKind::MigrateProject).expect("MigrateProject in dirmenu");
    assert_eq!((mp.label, mp.reason), ("Migrate project...", None));

    let remote = dirmenu::items(&DirCtx { listed: true, remote: true, ..DirCtx::default() });
    let mp_r = remote.iter().find(|i| i.kind == DirKind::MigrateProject).unwrap();
    assert_eq!(mp_r.reason, Some("this machine only"));
}

#[test]
fn session_move_mode_toggle_prefill_request_payload_and_completion() {
    let replies = vec![
        json!({"ok": 1, "session": "sess-abc12345", "generation": 5, "from": "/work/old", "dir": "/work/new", "how": "renewed", "path": "/work/new/.lico/doc/handoffs/h.md"}),
        json!({"ok": 1, "cwd": "/work/new", "parent": "/work", "entries": []}),
        json!({"ok": 1}),
    ];
    let (sock, seen, handle) = spawn_mock_host(replies);

    let mut a = app(1.0, false);
    a.socket = sock;
    a.session = "sess-abc12345".into();
    a.ui.rows = vec![local_row("codex", "running", "/work/old")];
    a.ui.sidebar.cwd = "/work/other".into();
    a.ed.put("draft text");

    a.run_cmd(Cmd::MoveSession);
    assert_eq!(a.ui.panel.as_ref().map(|p| p.step), Some(Step::Migrate));
    assert!(a.text_mode());
    assert_eq!(a.ed.text(), "/work/other", "pre-fills current sidebar folder when different from session cwd");
    assert_eq!(a.migrate_ref().unwrap().mode, MigrateMode::Auto);

    // Cycle mode via click on Mode line (line 2): auto -> in_place -> renew
    assert!(a.migrate_click(2));
    assert_eq!(a.migrate_ref().unwrap().mode, MigrateMode::InPlace);
    assert!(a.migrate_click(2));
    assert_eq!(a.migrate_ref().unwrap().mode, MigrateMode::Renew);

    // Non-absolute path rejected without leaving AskDir
    a.migrate_submit("relative/path");
    assert_eq!(a.migrate_ref().unwrap().stage, MigrateStage::AskDir);
    assert!(a.ui.panel.as_ref().unwrap().notice.contains("absolute"));

    // Submit valid absolute destination -> sends exact session.move request -> completes
    a.migrate_submit("/work/new");
    handle.join().unwrap();

    let reqs = seen.lock().unwrap();
    assert_eq!(reqs[0], json!({
        "op": "session.move",
        "session": "sess-abc12345",
        "generation": 4,
        "dir": "/work/new",
        "mode": "renew"
    }));
    assert_eq!(reqs[1]["op"], json!("folder.list"));
    assert_eq!(reqs[1]["cwd"], json!("/work/new"));

    assert!(a.ui.panel.is_none(), "panel closes on success");
    assert_eq!(a.ed.text(), "draft text", "stashed draft restored");
    assert_eq!(a.ui.rows[0].cwd, "/work/new");
    assert_eq!(a.ui.rows[0].generation, 5);
    assert_eq!(a.generation, 5);
    assert_eq!(a.ui.sidebar.cwd, "/work/new", "sidebar navigated to <NEW>");
    assert_eq!(a.ui.flash.as_deref(), Some("Moved to /work/new (renewed with handoff)."));
}

#[test]
fn project_migrate_ask_dir_to_dry_run_preview_blocking_highlight_then_confirm_and_navigate() {
    let blocked_reply = json!({
        "ok": 1,
        "dry_run": true,
        "ready": false,
        "from": "/work/old_proj",
        "dir": "/work/new_proj/sub",
        "project": "bbf6bdc0edf7",
        "project_dir": "/work/new_proj",
        "board_moved": true,
        "handoffs": {"copied": 11, "skipped": 0, "renamed": 0, "inboxes_updated": 4, "entries_rewritten": 11},
        "bots": [{"bot": "bot1234567", "session": "bsess999999", "from": "/work/old_proj", "dir": "/work/new_proj/sub", "how": "in_place"}],
        "sessions": [{"session": "s123456789", "provider": "agy", "from": "/work/old_proj", "dir": "/work/new_proj/sub", "how": "in_place", "generation": 3}],
        "skipped": [{"session": "wt1234567", "reason": "worktree_unsupported"}],
        "blocking": [{"session": "busy123456", "reason": "busy"}],
        "settings_updated": true,
        "workspace_tabs_updated": 2,
        "archive": "triggered"
    });
    let ready_reply = json!({
        "ok": 1,
        "dry_run": true,
        "ready": true,
        "from": "/work/old_proj",
        "dir": "/work/new_proj/sub",
        "project": "bbf6bdc0edf7",
        "project_dir": "/work/new_proj",
        "board_moved": true,
        "handoffs": {"copied": 11, "skipped": 0, "renamed": 0, "inboxes_updated": 4, "entries_rewritten": 11},
        "bots": [{"bot": "bot1234567", "session": "bsess999999", "from": "/work/old_proj", "dir": "/work/new_proj/sub", "how": "in_place"}],
        "sessions": [{"session": "s123456789", "provider": "agy", "from": "/work/old_proj", "dir": "/work/new_proj/sub", "how": "in_place", "generation": 3}],
        "skipped": [{"session": "wt1234567", "reason": "worktree_unsupported"}],
        "blocking": [],
        "settings_updated": true,
        "workspace_tabs_updated": 2,
        "archive": "triggered"
    });
    let done_reply = json!({
        "ok": 1,
        "dry_run": false,
        "ready": true,
        "from": "/work/old_proj",
        "dir": "/work/new_proj/sub",
        "project": "bbf6bdc0edf7",
        "project_dir": "/work/new_proj",
        "board_moved": true,
        "handoffs": {"copied": 11, "skipped": 0, "renamed": 0, "inboxes_updated": 4, "entries_rewritten": 11},
        "bots": [{"bot": "bot1234567", "session": "bsess999999", "from": "/work/old_proj", "dir": "/work/new_proj/sub", "how": "in_place"}],
        "sessions": [{"session": "s123456789", "provider": "agy", "from": "/work/old_proj", "dir": "/work/new_proj/sub", "how": "in_place", "generation": 4}],
        "skipped": [],
        "blocking": [],
        "settings_updated": true,
        "workspace_tabs_updated": 2,
        "archive": "triggered"
    });
    let folder_reply = json!({"ok": 1, "cwd": "/work/new_proj/sub", "parent": "/work/new_proj", "entries": []});
    let settings_reply = json!({"ok": 1});
    let chats_reply = json!({"ok": 1, "scope": "all", "total": 0, "items": []});

    let (sock, seen, handle) = spawn_mock_host(vec![blocked_reply, ready_reply, done_reply, folder_reply, settings_reply, chats_reply]);
    let mut a = app(1.0, false);
    a.socket = sock;
    a.ui.sidebar.cwd = "/work/old_proj".into();
    a.ui.sidebar.chats.load_count = 1;

    // Step 1: Open via Cmd::MigrateProject -> AskDir
    a.run_cmd(Cmd::MigrateProject);
    assert_eq!(a.ui.panel.as_ref().map(|p| p.step), Some(Step::Migrate));
    assert_eq!(a.migrate_ref().unwrap().stage, MigrateStage::AskDir);
    assert_eq!(a.ed.text(), "/work/old_proj");

    // Step 2: Submit destination -> dry_run preview with blocking session highlighted
    a.migrate_submit("/work/new_proj/sub");
    assert_eq!(a.migrate_ref().unwrap().stage, MigrateStage::Preview);
    assert!(!a.text_mode());
    let (title, body) = a.panel_view().unwrap();
    assert_eq!(title, "Migrate project: preview");
    let text = body.join("\n");
    assert!(text.contains("Source: /work/old_proj"), "{text}");
    assert!(text.contains("Destination: /work/new_proj/sub"), "{text}");
    assert!(text.contains("Decision Board: bbf6bdc0edf7 -> /work/new_proj (git root)"), "{text}");
    assert!(text.contains("Handoffs: 11 files to copy, 11 inbox entries to rewrite (4 inboxes)"), "{text}");
    assert!(text.contains("Pinned Bots (1):") && text.contains("bsess99 -> /work/new_proj/sub"), "{text}");
    assert!(text.contains("Sessions (1):") && text.contains("s123456 (agy) -> /work/new_proj/sub"), "{text}");
    assert!(text.contains("Skipped (1):") && text.contains("wt12345"), "{text}");
    assert!(text.contains("BLOCKED") && text.contains("[!] busy123"), "blocking session highlighted: {text}");
    assert!(!text.contains("Y  Run migration") && text.contains("R  Re-check"), "{text}");

    // Trying to confirm while blocked is refused
    a.migrate_confirm_run();
    assert_eq!(a.migrate_ref().unwrap().stage, MigrateStage::Preview);
    assert!(a.ui.panel.as_ref().unwrap().notice.contains("blocking"));

    // Step 3: Re-check (R) -> now ready!
    let r_line = body.iter().position(|l| l.starts_with("R  ")).unwrap();
    assert!(a.migrate_click(r_line));
    let (_, body2) = a.panel_view().unwrap();
    assert!(body2.iter().any(|l| l == "Y  Run migration"), "{body2:?}");

    // Step 4: Toggle mode with M (auto -> renew) and confirm with Y
    let m_line = body2.iter().position(|l| l.starts_with("M  ")).unwrap();
    assert!(a.migrate_click(m_line));
    assert_eq!(a.migrate_ref().unwrap().mode, MigrateMode::Renew);

    let (_, body3) = a.panel_view().unwrap();
    let y_line = body3.iter().position(|l| l == "Y  Run migration").unwrap();
    assert!(a.migrate_click(y_line));
    handle.join().unwrap();

    let reqs = seen.lock().unwrap();
    assert_eq!(reqs[0], json!({"op": "project.migrate", "from": "/work/old_proj", "dir": "/work/new_proj/sub", "mode": "auto", "dry_run": true}));
    assert_eq!(reqs[1], json!({"op": "project.migrate", "from": "/work/old_proj", "dir": "/work/new_proj/sub", "mode": "auto", "dry_run": true}));
    assert_eq!(reqs[2], json!({"op": "project.migrate", "from": "/work/old_proj", "dir": "/work/new_proj/sub", "mode": "renew", "dry_run": false}));
    assert_eq!(reqs[3]["op"], json!("folder.list"));
    assert_eq!(reqs[3]["cwd"], json!("/work/new_proj/sub"));
    assert!(reqs.iter().any(|r| r["op"] == json!("session.chats")), "refreshed chats: {reqs:?}");

    assert!(a.ui.panel.is_none(), "panel closed after migration");
    assert_eq!(a.ui.sidebar.cwd, "/work/new_proj/sub", "sidebar navigated to <NEW>");
    assert_eq!(a.ui.flash.as_deref(), Some("Migrated project: board, 11 handoffs, 1 bot, 1 session moved."));
}

#[test]
fn cancel_in_preview_and_error_handling_preserve_state() {
    let mut a = app(1.0, false);
    a.ed.put("kept draft");
    a.open_project_migrate("/work/old".into());
    a.on_migrate_async(
        AsyncJob::ProjectMigrate { req_id: 1, dry_run: true, from: "/work/old".into(), dir: "/work/taken".into() },
        json!({"ok": 0, "error": "project_exists"}),
    );
    assert_eq!(a.migrate_ref().unwrap().stage, MigrateStage::AskDir);
    assert_eq!(a.ed.text(), "/work/taken", "keeps typed dir on error");
    assert!(a.ui.panel.as_ref().unwrap().notice.contains("another project"), "{}", a.ui.panel.as_ref().unwrap().notice);

    // Move to preview then click N Cancel -> closes panel and restores draft
    a.on_migrate_async(
        AsyncJob::ProjectMigrate { req_id: 2, dry_run: true, from: "/work/old".into(), dir: "/work/new".into() },
        json!({"ok": 1, "dry_run": true, "ready": true, "from": "/work/old", "dir": "/work/new", "handoffs": {"copied": 0, "inboxes_updated": 0, "entries_rewritten": 0}, "bots": [], "sessions": [], "blocking": []}),
    );
    assert_eq!(a.migrate_ref().unwrap().stage, MigrateStage::Preview);
    let (_, body) = a.panel_view().unwrap();
    let n_line = body.iter().position(|l| l == "N  Cancel").unwrap();
    assert!(a.migrate_click(n_line));
    assert!(a.ui.panel.is_none());
    assert_eq!(a.ed.text(), "kept draft");
}

#[test]
fn chatmenu_places_move_to_folder_right_under_rename_only_when_eligible() {
    let with_move = chatmenu::items_with_move("Opus", "high", true);
    let kinds: Vec<ChatKind> = with_move.iter().map(|i| i.kind).collect();
    assert_eq!(kinds, [ChatKind::Model, ChatKind::Effort, ChatKind::Rename, ChatKind::MoveFolder, ChatKind::Reset]);
    assert_eq!(with_move[3].label, "Move to folder...");
}

#[test]
fn new_migrate_gui_strings_translate_into_korean() {
    let _ko = lang::scoped(Lang::Korean);
    let samples = [
        "Move to folder...",
        "Migrate project...",
        "Move session to folder",
        "Migrate project",
        "Migrate project: preview",
        "BLOCKED — finish or close these sessions before migrating:",
        "M  Session mode: auto (in-place, fallback renew)",
        "Y  Run migration",
        "N  Cancel",
        "Moved to /work/new (in-place).",
        "Migrated project: board, 11 handoffs, 1 session moved.",
        "Handoffs: 11 files to copy, 11 inbox entries to rewrite (4 inboxes)",
        "Decision Board: bbf6bdc0edf7 -> /work/new (git root)",
        "pinned Bot cannot move here",
        "git worktree session cannot move",
    ];
    for s in samples {
        let out = lang::say(s);
        assert!(out.chars().any(|c| ('가'..='힣').contains(&c)), "missing Korean translation for {s:?} -> {out:?}");
    }
}
