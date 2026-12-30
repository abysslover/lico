use super::super::scroll_oracle::app as window;
use super::rows::{JobRow, ProfileRow};
use super::*;

#[test]
fn sbx05_push_and_pull_require_confirm_and_cancel_drops_transfer() {
    let mut a = window(1.0, false);
    let mut s = SandboxUi::new();
    s.profiles.push(ProfileRow { id: "box".into(), label: "Box".into(), default_net: "off".into(), default_job: "j1".into() });
    s.jobs.push(JobRow { job_id: "j1".into(), tier: "hdd".into(), net: "off".into(), outbox: 1, path: "/tmp/j1".into() });
    a.ui.sandbox = Some(s);

    a.sandbox_act(ACT_PUSH);
    assert!(matches!(a.ui.sandbox.as_ref().unwrap().mode, Mode::Prompt(PromptKind::PushPath)));
    assert!(a.sandbox_put_text("/tmp/input.txt"));
    a.sandbox_act(ACT_CONFIRM);
    assert_eq!(a.ui.sandbox.as_ref().unwrap().mode, Mode::ConfirmTransfer { kind: TransferKind::Push, job: "j1".into(), path: "/tmp/input.txt".into() });
    assert!(a.ui.sandbox.as_ref().unwrap().busy_op.is_none(), "confirm step does not run host call before user approves");
    a.sandbox_act(ACT_CANCEL);
    assert_eq!(a.ui.sandbox.as_ref().unwrap().mode, Mode::Browse);

    a.sandbox_act(ACT_PULL);
    assert!(matches!(a.ui.sandbox.as_ref().unwrap().mode, Mode::Prompt(PromptKind::PullDest)));
    assert!(a.sandbox_text_mode());
    let json_dump = a.sandbox_json();
    assert_eq!(json_dump["open"], json!(true));
    assert_eq!(json_dump["mode"], json!("prompt:pull"));
}

#[test]
fn async_transitions_load_profiles_jobs_inspect_and_launch_tui() {
    let mut a = window(1.0, false);
    a.ui.sandbox = Some(SandboxUi::new());
    a.on_sandbox_async(1, "profiles", json!({"ok": 1, "profiles": [{"id": "box", "label": "Box", "default_net": "off", "default_job": "demo"}]}));
    a.on_sandbox_async(2, "list", json!({"ok": 1, "exit_code": 0, "stdout": "", "stderr": "", "jobs": [{"job_id": "demo", "tier": "hdd", "net": "off", "outbox": 1, "path": "/tmp/demo"}]}));
    a.on_sandbox_async(3, "inspect", json!({"ok": 1, "exit_code": 0, "stdout": "", "stderr": "", "inspect": {"job": "demo", "inbox": [], "work": [], "outbox": ["out.txt"], "summary": [], "egress_lines": [], "egress": {"total": 2, "allow": 1, "deny": 1}, "verified": true, "verify_note": "ok"}}));
    let dump = a.sandbox_json();
    assert_eq!(dump["selected_job"], json!("demo"));
    assert_eq!(dump["inspect"]["verified"], json!(true));
    a.on_sandbox_async(4, "tui_cmd", json!({"ok": 1, "command": "'/bin/echo' 'hi'"}));
    assert!(a.ui.sandbox.is_none(), "launching TUI closes the modal cleanly");
}
