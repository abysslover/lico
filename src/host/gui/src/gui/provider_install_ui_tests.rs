use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};

use lico_gui_primitives::lang::{self, Lang};
use serde_json::{json, Value};

use super::*;
use crate::gui::controls::Action;
use crate::gui::scroll_oracle::app;

fn set_installed_map(a: &mut App, claude: bool, codex: bool, agy: bool) {
    let status = json!({
        "sessions": [],
        "providers_installed": {
            "claude": claude,
            "codex": codex,
            "agy": agy,
        }
    });
    a.ui_status(&status.to_string());
}

fn find_line(a: &App, needle: &str) -> usize {
    let (_, body) = a.panel_view().expect("panel open");
    body.iter().position(|l| l == needle).unwrap_or_else(|| panic!("line {needle:?} not found in {body:?}"))
}

#[test]
fn never_auto_installs_at_startup_and_never_offers_reinstall_for_installed_providers() {
    let mut a = app(1.0, false);
    assert!(a.ui.provider_install.active.is_none());
    assert!(a.ui.provider_install.offered.is_none());
    set_installed_map(&mut a, true, true, true);
    assert!(a.provider_is_installed("claude"));
    assert!(a.provider_is_installed("codex"));
    assert!(a.provider_is_installed("agy"));
    for p in ["claude", "codex", "agy"] {
        a.offer_provider_install(p);
        assert!(a.ui.provider_install.offered.is_none(), "never offer reinstall for installed {p}");
        assert!(!a.open_provider_install(p, ReturnTo::Accounts), "never open installer for installed {p}");
    }
    assert!(a.ui.panel.is_none());
}

#[test]
fn accounts_screen_offers_install_for_uninstalled_provider_and_opens_installer_on_click() {
    let mut a = app(1.0, false);
    set_installed_map(&mut a, false, true, false);
    a.panel_open(Step::Accounts);
    a.open_add_account_from_accounts();
    assert_eq!(a.ui.panel.as_ref().unwrap().provider, "codex", "picks first installed provider");
    let btns = a.provider_buttons();
    assert_eq!(btns.iter().map(|b| (b.provider, b.enabled)).collect::<Vec<_>>(), [("claude", false), ("agy", false), ("codex", true)]);

    // First click on uninstalled Claude tile shows notice and offers [ Install Claude ]
    assert!(a.account_click(&Action::ProviderPick(0)));
    assert_eq!(a.ui.panel.as_ref().unwrap().notice, "Claude is not installed on this machine.");
    let (_, body) = a.panel_view().unwrap();
    assert!(body.iter().any(|l| l == "[ Install Claude ]"), "{body:?}");

    // Clicking the [ Install Claude ] line opens Step::ProviderInstall
    let idx = find_line(&a, "[ Install Claude ]");
    assert!(a.panel_click(idx));
    assert_eq!(a.ui.panel.as_ref().unwrap().step, Step::ProviderInstall);
    let (title, body) = a.panel_view().unwrap();
    assert_eq!(title, "Install Claude");
    let joined = body.join("\n");
    assert!(joined.contains("Claude is not installed on this machine."), "{joined}");
    assert!(joined.contains("Official installer: https://claude.ai/install."), "{joined}");
    assert!(joined.contains("[ Install ]") && joined.contains("[ Back ]"), "{joined}");
}

#[test]
fn accounts_screen_allows_ssh_remote_provider_even_when_not_installed_locally() {
    let mut a = app(1.0, false);
    set_installed_map(&mut a, false, false, false);
    a.panel_open(Step::Accounts);
    a.open_add_account_from_accounts();
    a.ui.panel.as_mut().unwrap().ssh_hosts = vec!["gpu-box".into()];
    a.cycle_label_host(1);
    assert_eq!(a.ui.panel.as_ref().unwrap().new_ssh_host.as_deref(), Some("gpu-box"));
    let btns = a.provider_buttons();
    assert_eq!(btns.iter().map(|b| (b.provider, b.enabled)).collect::<Vec<_>>(), [("claude", true), ("agy", false), ("codex", true)], "SSH target enables claude/codex, never agy");
}

#[test]
fn new_session_wizard_offers_install_for_uninstalled_providers_and_opens_installer() {
    let mut a = app(1.0, false);
    set_installed_map(&mut a, true, false, false);
    a.form_open_wizard(false);
    a.ui.panel.as_mut().unwrap().accounts = vec![("a1".into(), "claude".into(), "Work".into(), true), ("a2".into(), "codex".into(), "Code".into(), true)];
    let tiles = a.wizard_tiles().unwrap();
    assert_eq!(tiles.iter().map(|t| (t.provider, t.enabled)).collect::<Vec<_>>(), [("claude", true), ("agy", false), ("codex", false), ("local", true)]);

    // Click uninstalled Codex tile
    a.wizard_touch(2);
    assert_eq!(a.ui.panel.as_ref().unwrap().notice, "Codex is not installed on this machine.");
    let (_, body) = a.panel_view().unwrap();
    assert!(body.iter().any(|l| l == "Codex: not installed"), "{body:?}");
    assert!(body.iter().any(|l| l == "[ Install Codex ]"), "{body:?}");

    // Click [ Install Codex ] opens Step::ProviderInstall
    let idx = find_line(&a, "[ Install Codex ]");
    assert!(a.panel_click(idx));
    assert_eq!(a.ui.panel.as_ref().unwrap().step, Step::ProviderInstall);
    let (title, body) = a.panel_view().unwrap();
    assert_eq!(title, "Install Codex");
    assert!(body.iter().any(|l| l.contains("https://chatgpt.com/codex/install.")), "{body:?}");
}

#[test]
fn full_lifecycle_prompt_progress_cancel_failed_manual_cmd_and_done_refresh() {
    let mut a = app(1.0, false);
    set_installed_map(&mut a, false, true, false);
    assert!(a.open_provider_install("claude", ReturnTo::AddAccount { from_form: false, label: "Work".into() }));

    // 1. Prompt state with status enrichment
    a.apply_install_status(
        "claude",
        &json!({
            "ok": 1,
            "provider": "claude",
            "state": "idle",
            "url": "https://claude.ai/install.sh",
            "target_dir": "/tmp/user-bin",
            "stage": "",
            "detail": "",
            "manual_cmd": "curl -fsSL https://claude.ai/install.sh | bash",
            "installed": false,
            "installed_path": null
        }),
    );
    let (title, body) = a.panel_view().unwrap();
    assert_eq!(title, "Install Claude");
    assert!(body.iter().any(|l| l == "Official installer: https://claude.ai/install.sh"), "{body:?}");
    assert!(body.iter().any(|l| l == "Target directory: /tmp/user-bin"), "{body:?}");

    // 2. Click [ Install ] -> Installing state with URL, live progress/stage, Cancel button
    let install_idx = find_line(&a, "[ Install ]");
    assert!(a.panel_click(install_idx));
    a.apply_install_start(
        "claude",
        &json!({
            "ok": 1,
            "provider": "claude",
            "status": "installing",
            "url": "https://claude.ai/install.sh",
            "target_dir": "/tmp/user-bin",
            "manual_cmd": "curl -fsSL https://claude.ai/install.sh | bash",
            "installed": false,
            "installed_path": null
        }),
    );
    a.apply_install_status(
        "claude",
        &json!({
            "ok": 1,
            "provider": "claude",
            "state": "running",
            "url": "https://claude.ai/install.sh",
            "target_dir": "/tmp/user-bin",
            "stage": "running",
            "detail": "Extracting binary",
            "manual_cmd": "curl -fsSL https://claude.ai/install.sh | bash",
            "installed": false,
            "installed_path": null
        }),
    );
    let (title, body) = a.panel_view().unwrap();
    assert_eq!(title, "Installing Claude");
    assert!(body.iter().any(|l| l == "Provider: Claude"), "{body:?}");
    assert!(body.iter().any(|l| l == "Downloading from: https://claude.ai/install.sh"), "{body:?}");
    assert!(body.iter().any(|l| l == "Progress: Running official installer..."), "{body:?}");
    assert!(body.iter().any(|l| l == "Detail: Extracting binary"), "{body:?}");
    assert!(body.iter().any(|l| l == "[ Cancel ]"), "{body:?}");

    // 3. Cancel -> clean Cancelled state
    let cancel_idx = find_line(&a, "[ Cancel ]");
    assert!(a.panel_click(cancel_idx));
    assert!(a.ui.provider_install.active.as_ref().unwrap().cancelling);
    a.apply_install_cancel(
        "claude",
        &json!({
            "ok": 1,
            "provider": "claude",
            "state": "cancelled",
            "url": "https://claude.ai/install.sh",
            "target_dir": "/tmp/user-bin",
            "stage": "cancelled",
            "detail": "Cancelled by user",
            "manual_cmd": "curl -fsSL https://claude.ai/install.sh | bash",
            "installed": false,
            "installed_path": null
        }),
    );
    let (_, body) = a.panel_view().unwrap();
    assert!(body.iter().any(|l| l == "Installation of Claude was cancelled."), "{body:?}");
    assert!(body.iter().any(|l| l == "[ Install ]"), "{body:?}");

    // 4. Retry -> Failed state with failure reason + exact manual command + Copy button
    let retry_idx = find_line(&a, "[ Install ]");
    assert!(a.panel_click(retry_idx));
    a.apply_install_status(
        "claude",
        &json!({
            "ok": 1,
            "provider": "claude",
            "state": "failed",
            "url": "https://claude.ai/install.sh",
            "target_dir": "/tmp/user-bin",
            "stage": "failed",
            "detail": "TLS handshake timed out",
            "manual_cmd": "curl -fsSL https://claude.ai/install.sh | bash",
            "installed": false,
            "installed_path": null
        }),
    );
    let (_, body) = a.panel_view().unwrap();
    assert!(body.iter().any(|l| l == "Could not install Claude."), "{body:?}");
    assert!(body.iter().any(|l| l == "Reason: TLS handshake timed out"), "{body:?}");
    assert!(body.iter().any(|l| l == "Manual install command:"), "{body:?}");
    assert!(body.iter().any(|l| l == "curl -fsSL https://claude.ai/install.sh | bash"), "{body:?}");
    let copy_idx = find_line(&a, "[ Copy command ]");
    assert!(a.panel_click(copy_idx));
    assert_eq!(a.ui.panel.as_ref().unwrap().notice, "Manual install command copied.");

    // 5. Try again -> Done state -> immediately marks Claude available without restarting Lico!
    let again_idx = find_line(&a, "[ Try again ]");
    assert!(a.panel_click(again_idx));
    a.apply_install_status(
        "claude",
        &json!({
            "ok": 1,
            "provider": "claude",
            "state": "done",
            "url": "https://claude.ai/install.sh",
            "target_dir": "/tmp/user-bin",
            "stage": "done",
            "detail": "",
            "manual_cmd": "curl -fsSL https://claude.ai/install.sh | bash",
            "installed": true,
            "installed_path": "/tmp/user-bin/claude"
        }),
    );
    assert!(a.provider_is_installed("claude"), "immediately marked installed without restarting Lico");
    let (_, body) = a.panel_view().unwrap();
    assert!(body.iter().any(|l| l == "Claude is installed and ready."), "{body:?}");
    assert!(body.iter().any(|l| l == "Installed at: /tmp/user-bin/claude"), "{body:?}");

    // 6. Click [ Continue ] -> proceeds straight into Step::Label with Claude selected & enabled and typed label kept!
    let cont_idx = find_line(&a, "[ Continue ]");
    assert!(a.panel_click(cont_idx));
    let p = a.ui.panel.as_ref().unwrap();
    assert_eq!(p.step, Step::Label);
    assert_eq!(p.provider, "claude");
    assert_eq!(a.ed.text(), "Work");
    assert!(a.provider_buttons()[0].enabled, "Claude tile is now enabled immediately");
}

#[test]
fn agy_install_done_immediately_enables_agy_without_restart_and_continues_to_new_session() {
    let mut a = app(1.0, false);
    set_installed_map(&mut a, true, true, false);
    a.form_open_wizard(false);
    assert!(!a.wizard_tiles().unwrap()[1].enabled);
    assert!(a.open_provider_install("agy", ReturnTo::NewSession { wizard_home: false, bot_dir: None, one_page: false }));
    a.apply_install_start(
        "agy",
        &json!({
            "ok": 1,
            "provider": "agy",
            "status": "already_installed",
            "url": "https://antigravity.google/cli/install.sh",
            "target_dir": "/tmp/agy-bin",
            "manual_cmd": "curl -fsSL https://antigravity.google/cli/install.sh | bash",
            "installed": true,
            "installed_path": "/tmp/agy-bin/agy"
        }),
    );
    assert!(a.provider_is_installed("agy"));
    assert!(a.ui.panel.as_ref().unwrap().agy);
    assert_eq!(a.ui.provider_install.active.as_ref().unwrap().stage, Stage::Done);

    // Continue from Done proceeds directly to New Session (agy_session_start attempted; without host stays on wizard with agy enabled!)
    a.provider_install_continue();
    assert_eq!(a.ui.panel.as_ref().unwrap().step, Step::NewSession);
    assert!(a.ui.panel.as_ref().unwrap().agy);
    assert!(a.wizard_tiles().unwrap()[1].enabled, "agy tile enabled immediately without restarting Lico");
}

#[test]
fn real_unix_socket_ipc_round_trip_for_install_status_and_cancel() {
    let sock_path = std::env::temp_dir().join(format!("lico_inst_gui_test_{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&sock_path);
    let listener = lico_os::unix::net::UnixListener::bind(&sock_path).expect("bind temp unix socket");
    let seen: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let seen_srv = Arc::clone(&seen);
    let server = std::thread::spawn(move || {
        for _ in 0..8 {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut line = String::new();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            reader.read_line(&mut line).unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            let op = req["op"].as_str().unwrap_or("");
            if op.starts_with("provider.install") {
                seen_srv.lock().unwrap().push(req.clone());
            }
            let reply = match op {
                "provider.install.status" => json!({
                    "ok": 1, "provider": "codex", "state": "idle",
                    "url": "https://chatgpt.com/codex/install.sh", "target_dir": "/tmp/bin",
                    "stage": "", "detail": "", "manual_cmd": "curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh",
                    "installed": false, "installed_path": null
                }),
                "provider.install" => json!({
                    "ok": 1, "provider": "codex", "status": "installing",
                    "url": "https://chatgpt.com/codex/install.sh", "target_dir": "/tmp/bin",
                    "manual_cmd": "curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh",
                    "installed": false, "installed_path": null
                }),
                "provider.install.cancel" => json!({
                    "ok": 1, "provider": "codex", "state": "cancelled",
                    "url": "https://chatgpt.com/codex/install.sh", "target_dir": "/tmp/bin",
                    "stage": "cancelled", "detail": "Stopped", "manual_cmd": "curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh",
                    "installed": false, "installed_path": null
                }),
                _ => json!({"ok": 1}),
            };
            let _ = writeln!(stream, "{reply}");
            if op == "provider.install.cancel" {
                break;
            }
        }
    });

    let mut a = app(1.0, false);
    set_installed_map(&mut a, true, false, true);
    a.socket = sock_path.to_string_lossy().into_owned();
    assert!(a.open_provider_install("codex", ReturnTo::Accounts));
    assert_eq!(a.ui.provider_install.active.as_ref().unwrap().target_dir, "/tmp/bin");

    a.provider_install_start();
    assert_eq!(a.ui.provider_install.active.as_ref().unwrap().stage, Stage::Installing);

    a.provider_install_cancel();
    assert_eq!(a.ui.provider_install.active.as_ref().unwrap().stage, Stage::Cancelled);

    server.join().unwrap();
    let _ = std::fs::remove_file(&sock_path);
    let ops: Vec<String> = seen.lock().unwrap().iter().map(|v| format!("{}:{}", v["op"].as_str().unwrap(), v["provider"].as_str().unwrap())).collect();
    assert_eq!(ops, ["provider.install.status:codex", "provider.install:codex", "provider.install.cancel:codex"]);
}

#[test]
fn korean_translations_cover_all_provider_install_strings_and_keep_manual_command_verbatim() {
    let _ko = lang::scoped(Lang::Korean);
    let checks = [
        ("Install Claude", "Claude 설치"),
        ("Installing Codex", "Codex 설치 중"),
        ("[ Install Claude ]", "[ Claude 설치 ]"),
        ("[ Install ]", "[ 설치 ]"),
        ("[ Cancel ]", "[ 취소 ]"),
        ("[ Copy command ]", "[ 명령 복사 ]"),
        ("[ Try again ]", "[ 다시 시도 ]"),
        ("[ Continue ]", "[ 계속 ]"),
        ("[ Back ]", "[ 뒤로 ]"),
        ("Provider: Claude", "에이전트: Claude"),
        ("Official installer: https://claude.ai/install.sh", "공식 설치 주소: https://claude.ai/install.sh"),
        ("Downloading from: https://claude.ai/install.sh", "다운로드 주소: https://claude.ai/install.sh"),
        ("Target directory: /tmp/bin", "설치 폴더: /tmp/bin"),
        ("Runs in user space without administrator privileges.", "관리자 권한 없이 사용자 공간에 설치합니다."),
        ("Progress: Downloading official installer...", "진행 상태: 공식 설치 프로그램을 다운로드하는 중..."),
        ("Progress: Running official installer...", "진행 상태: 공식 설치 프로그램을 실행하는 중..."),
        ("Progress: Cancelling installation...", "진행 상태: 설치를 취소하는 중..."),
        ("Installation of Codex was cancelled.", "Codex 설치가 취소되었습니다."),
        ("Could not install agy.", "agy을(를) 설치하지 못했습니다."),
        ("Reason: network error", "이유: network error"),
        ("Manual install command:", "수동 설치 명령:"),
        ("Manual install command copied.", "수동 설치 명령을 복사했습니다."),
        ("Claude is installed and ready.", "Claude 설치가 완료되어 바로 사용할 수 있습니다."),
        ("Installed at: /tmp/bin/claude", "설치 위치: /tmp/bin/claude"),
        ("Claude is already installed.", "Claude이(가) 이미 설치되어 있습니다."),
    ];
    for (en, expected) in checks {
        assert_eq!(lang::say(en), expected, "Korean translation for {en:?}");
    }

    // Verify panel_said keeps the raw manual_cmd verbatim even in Korean mode
    let mut a = app(1.0, false);
    set_installed_map(&mut a, false, true, true);
    assert!(a.open_provider_install("claude", ReturnTo::Accounts));
    let cmd = "curl -fsSL https://claude.ai/install.sh | bash";
    a.apply_install_status(
        "claude",
        &json!({"ok": 1, "provider": "claude", "state": "failed", "url": "https://claude.ai/install.sh", "detail": "HTTP 503", "manual_cmd": cmd, "installed": false}),
    );
    let (_, body) = a.panel_view().unwrap();
    let said = a.panel_said(&body);
    assert!(said.iter().any(|l| l == "수동 설치 명령:"), "{said:?}");
    assert!(said.iter().any(|l| l == cmd), "manual command must remain verbatim in Korean: {said:?}");
    assert!(said.iter().any(|l| l == "[ 명령 복사 ]"), "{said:?}");
}
