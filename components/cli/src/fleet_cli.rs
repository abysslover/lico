//! CLI helpers for Fleet Control (`M33-P75`):
//! - `lico session pause-all [--folder-prefix PATH] [--reason TEXT]`
//! - `lico session renew-all [--folder-prefix PATH] [--batch-size 1..4] [--gap-ms N] [--wait]`
//! - `lico session continue-stopped [--to auto|agy|codex|claude] [--from claude|codex|agy] [--folder-prefix PATH] [--batch-size 1..4] [--gap-ms N] [--wait]`
//! - `lico fleet status | cancel`

use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

use lico_host_guard::client::{call, connect, die, expect_ok};

fn resolve_prefix(dir: &str, cwd: &Path) -> Result<String, &'static str> {
    if dir.is_empty() {
        return Err("usage");
    }
    if dir == "~" || dir.starts_with("~/") || lico_os::rooted(dir) {
        Ok(dir.to_string())
    } else {
        Ok(cwd.join(dir).to_string_lossy().into_owned())
    }
}

/// Parses `lico session pause-all ...` into a `fleet.pause` request JSON.
pub fn parse_pause_all(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    let mut req = json!({"op": "fleet.pause"});
    let mut idx = 0;
    while idx < args.len() {
        match args[idx] {
            "--folder-prefix" if req.get("folder_prefix").is_none() => {
                idx += 1;
                let dir = args.get(idx).copied().ok_or("usage")?;
                req["folder_prefix"] = json!(resolve_prefix(dir, cwd)?);
            }
            "--reason" if req.get("reason").is_none() => {
                idx += 1;
                let text = args.get(idx).copied().filter(|s| !s.is_empty()).ok_or("usage")?;
                req["reason"] = json!(text);
            }
            _ => return Err("usage"),
        }
        idx += 1;
    }
    Ok(req)
}

/// Parses `lico session renew-all ...` into `(request, wait)`.
pub fn parse_renew_all(args: &[&str], cwd: &Path) -> Result<(Value, bool), &'static str> {
    let mut req = json!({"op": "fleet.renew"});
    let mut wait = false;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx] {
            "--folder-prefix" if req.get("folder_prefix").is_none() => {
                idx += 1;
                let dir = args.get(idx).copied().ok_or("usage")?;
                req["folder_prefix"] = json!(resolve_prefix(dir, cwd)?);
            }
            "--batch-size" if req.get("batch_size").is_none() => {
                idx += 1;
                let n: i64 = args.get(idx).and_then(|s| s.parse().ok()).filter(|&n| (1..=4).contains(&n)).ok_or("usage")?;
                req["batch_size"] = json!(n);
            }
            "--gap-ms" if req.get("gap_ms").is_none() => {
                idx += 1;
                let n: i64 = args.get(idx).and_then(|s| s.parse().ok()).filter(|&n| (0..=60_000).contains(&n)).ok_or("usage")?;
                req["gap_ms"] = json!(n);
            }
            "--wait" if !wait => wait = true,
            _ => return Err("usage"),
        }
        idx += 1;
    }
    Ok((req, wait))
}

/// Parses `lico session continue-stopped ...` into `(request, wait)`.
pub fn parse_continue_stopped(args: &[&str], cwd: &Path) -> Result<(Value, bool), &'static str> {
    let mut req = json!({"op": "fleet.continue_stopped"});
    let mut wait = false;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx] {
            "--to" if req.get("to").is_none() => {
                idx += 1;
                let v = args.get(idx).copied().filter(|s| matches!(*s, "auto" | "agy" | "codex" | "claude")).ok_or("usage")?;
                req["to"] = json!(v);
            }
            "--from" if req.get("from").is_none() => {
                idx += 1;
                let v = args.get(idx).copied().filter(|s| matches!(*s, "agy" | "codex" | "claude")).ok_or("usage")?;
                req["from"] = json!(v);
            }
            "--folder-prefix" if req.get("folder_prefix").is_none() => {
                idx += 1;
                let dir = args.get(idx).copied().ok_or("usage")?;
                req["folder_prefix"] = json!(resolve_prefix(dir, cwd)?);
            }
            "--batch-size" if req.get("batch_size").is_none() => {
                idx += 1;
                let n: i64 = args.get(idx).and_then(|s| s.parse().ok()).filter(|&n| (1..=4).contains(&n)).ok_or("usage")?;
                req["batch_size"] = json!(n);
            }
            "--gap-ms" if req.get("gap_ms").is_none() => {
                idx += 1;
                let n: i64 = args.get(idx).and_then(|s| s.parse().ok()).filter(|&n| (0..=60_000).contains(&n)).ok_or("usage")?;
                req["gap_ms"] = json!(n);
            }
            "--wait" if !wait => wait = true,
            _ => return Err("usage"),
        }
        idx += 1;
    }
    Ok((req, wait))
}

/// Parses `lico fleet status | cancel`.
pub fn parse_fleet_cmd(args: &[&str]) -> Result<Value, &'static str> {
    match args {
        ["status"] => Ok(json!({"op": "fleet.status"})),
        ["cancel"] => Ok(json!({"op": "fleet.cancel"})),
        _ => Err("usage"),
    }
}

fn run_batch(socket: &str, req: Value, wait: bool) {
    let mut conn = connect(socket);
    let reply = call(&mut conn, req);
    if reply["ok"] != json!(1) {
        die(2, &reply.to_string());
    }
    if !wait || reply["status"] != json!("started") {
        println!("{reply}");
        return;
    }
    loop {
        std::thread::sleep(Duration::from_millis(200));
        let st = call(&mut conn, json!({"op": "fleet.status"}));
        if st["ok"] != json!(1) {
            die(2, &st.to_string());
        }
        if st["active"] != json!(true) {
            println!("{st}");
            return;
        }
    }
}

pub fn run_pause_all(socket: &str, rest: &[&str], usage: &str) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let req = parse_pause_all(rest, &cwd).unwrap_or_else(|_| die(1, usage));
    expect_ok(call(&mut connect(socket), req));
}

pub fn run_renew_all(socket: &str, rest: &[&str], usage: &str) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let (req, wait) = parse_renew_all(rest, &cwd).unwrap_or_else(|_| die(1, usage));
    run_batch(socket, req, wait);
}

pub fn run_continue_stopped(socket: &str, rest: &[&str], usage: &str) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let (req, wait) = parse_continue_stopped(rest, &cwd).unwrap_or_else(|_| die(1, usage));
    run_batch(socket, req, wait);
}

pub fn run_fleet(socket: &str, rest: &[&str], usage: &str) {
    let req = parse_fleet_cmd(rest).unwrap_or_else(|_| die(1, usage));
    expect_ok(call(&mut connect(socket), req));
}

#[cfg(test)]
mod tests {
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
}
