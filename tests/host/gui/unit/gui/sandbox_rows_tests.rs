use super::*;
use serde_json::json;

#[test]
fn parsers_and_formatters_cover_contract() {
    let profs = parse_profiles(&json!({"profiles": [{"id": "box", "label": "Sandbox Box", "default_net": "allowlist", "default_job": "demo"}]}));
    assert_eq!(profs.len(), 1);
    assert_eq!(profs[0].label, "Sandbox Box");
    assert_eq!(next_net("off"), "allowlist");
    assert_eq!(next_net("allowlist"), "web");
    assert_eq!(next_net("web"), "off");

    let jobs = parse_jobs(&json!({"jobs": [{"job_id": "j1", "tier": "hdd", "net": "off", "outbox": 2, "path": "/tmp/j1"}]}));
    assert_eq!(jobs.len(), 1);
    assert!(job_row_line(&jobs[0], 60).contains("j1  [hdd]  net=off  outbox=2"));

    let ins = parse_inspect(&json!({
        "inspect": {
            "job": "j1",
            "inbox": ["in.txt"],
            "work": ["run.log"],
            "outbox": ["out.txt (verified SHA-256)"],
            "summary": ["Done ok"],
            "egress_lines": ["total=2 allow=1 deny=1"],
            "egress": {"total": 2, "allow": 1, "deny": 1},
            "verified": true,
            "verify_note": "outbox verified SHA-256"
        }
    }))
    .unwrap();
    assert!(ins.verified);
    assert_eq!((ins.egress_total, ins.egress_allow, ins.egress_deny), (2, 1, 1));
    let lines = inspect_lines(&ins, 80);
    assert!(lines.iter().any(|l| l.contains("Verify: verified")));
    assert!(lines.iter().any(|l| l.contains("total=2 allow=1 deny=1")));
    assert!(error_text("path_forbidden").contains(".."));
    assert!(output_preview("line1\nline2\nline3", "", 2).lines().count() == 2);
}
