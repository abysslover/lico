use super::*;
use std::path::PathBuf;

#[test]
fn parses_pause_renew_continue_and_fleet_status_cancel() {
    let cwd = PathBuf::from("/work");
    assert_eq!(
        parse_pause_all(&["--folder-prefix", "sub", "--reason", "Stage 2"], &cwd).unwrap(),
        json!({"op": "fleet.pause", "folder_prefix": "/work/sub", "reason": "Stage 2"})
    );
    assert_eq!(
        parse_renew_all(&["--batch-size", "2", "--gap-ms", "1500", "--wait"], &cwd).unwrap(),
        (json!({"op": "fleet.renew", "batch_size": 2, "gap_ms": 1500}), true)
    );
    assert_eq!(
        parse_continue_stopped(&["--to", "auto", "--from", "claude", "--batch-size", "1", "--wait"], &cwd).unwrap(),
        (json!({"op": "fleet.continue_stopped", "to": "auto", "from": "claude", "batch_size": 1}), true)
    );
    assert_eq!(parse_fleet_cmd(&["status"]).unwrap(), json!({"op": "fleet.status"}));
    assert_eq!(parse_fleet_cmd(&["cancel"]).unwrap(), json!({"op": "fleet.cancel"}));
}

#[test]
fn rejects_bad_flags_and_out_of_range_values() {
    let cwd = PathBuf::from("/work");
    assert_eq!(parse_renew_all(&["--batch-size", "5"], &cwd), Err("usage"));
    assert_eq!(parse_renew_all(&["--batch-size", "0"], &cwd), Err("usage"));
    assert_eq!(parse_renew_all(&["--gap-ms", "999999"], &cwd), Err("usage"));
    assert_eq!(parse_continue_stopped(&["--to", "other"], &cwd), Err("usage"));
    assert_eq!(parse_continue_stopped(&["--from", "auto"], &cwd), Err("usage"));
    assert_eq!(parse_fleet_cmd(&["other"]), Err("usage"));
}
