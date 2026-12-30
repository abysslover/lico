//! CLI builders and runners for `lico session move` and `lico project migrate`.

use std::path::Path;

use lico_host_guard::client::{call, connect_timeout, die, expect_ok};
use serde_json::{json, Value};

use crate::session_name::{self, Named};

fn absolute(raw: &str, cwd: &Path) -> String {
    let p = Path::new(raw);
    if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) }.to_string_lossy().to_string()
}

fn is_project_id(raw: &str) -> bool {
    raw.len() == 12 && raw.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn parse_mode(raw: &str) -> Result<&'static str, &'static str> {
    match raw {
        "auto" => Ok("auto"),
        "in-place" | "in_place" => Ok("in_place"),
        "renew" => Ok("renew"),
        _ => Err("usage"),
    }
}

/// Parsed arguments for `lico session move <ID> <NEW_DIR> [--mode auto|in-place|renew]`.
#[derive(Debug, PartialEq, Eq)]
pub struct SessionMoveArgs {
    pub session_ref: String,
    pub dir: String,
    pub mode: Option<&'static str>,
}

pub fn parse_session_move(args: &[&str], cwd: &Path) -> Result<SessionMoveArgs, &'static str> {
    let mut pos: Vec<&str> = Vec::new();
    let mut mode: Option<&'static str> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx] {
            "--mode" if mode.is_none() => {
                idx += 1;
                let val = args.get(idx).copied().ok_or("usage")?;
                mode = Some(parse_mode(val)?);
            }
            s if !s.starts_with('-') => pos.push(s),
            _ => return Err("usage"),
        }
        idx += 1;
    }
    let [session_ref, raw_dir] = pos[..] else { return Err("usage") };
    Ok(SessionMoveArgs { session_ref: session_ref.to_string(), dir: absolute(raw_dir, cwd), mode })
}

pub fn session_move_request(parsed: &SessionMoveArgs, session_id: &str, generation: i64) -> Value {
    let mut req = json!({
        "op": "session.move",
        "session": session_id,
        "generation": generation,
        "dir": parsed.dir,
    });
    if let Some(m) = parsed.mode {
        req["mode"] = json!(m);
    }
    req
}

/// Builds the JSON request for `lico project migrate <OLD_DIR|PROJECT_ID> <NEW_DIR> [flags]`.
pub fn project_migrate_request(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    let mut pos: Vec<&str> = Vec::new();
    let mut mode: Option<&'static str> = None;
    let mut sessions: Option<&'static str> = None;
    let mut no_archive = false;
    let mut wait_archive = false;
    let mut dry_run = false;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx] {
            "--mode" if mode.is_none() => {
                idx += 1;
                mode = Some(parse_mode(args.get(idx).copied().ok_or("usage")?)?);
            }
            "--sessions" if sessions.is_none() => {
                idx += 1;
                sessions = Some(match args.get(idx).copied().ok_or("usage")? {
                    "all" => "all",
                    "open" => "open",
                    "none" => "none",
                    _ => return Err("usage"),
                });
            }
            "--no-archive" if !no_archive => no_archive = true,
            "--wait-archive" if !wait_archive => wait_archive = true,
            "--dry-run" if !dry_run => dry_run = true,
            s if !s.starts_with('-') => pos.push(s),
            _ => return Err("usage"),
        }
        idx += 1;
    }
    if no_archive && wait_archive {
        return Err("usage");
    }
    let [source, target] = pos[..] else { return Err("usage") };
    let mut req = json!({
        "op": "project.migrate",
        "dir": absolute(target, cwd),
    });
    if is_project_id(source) {
        req["project"] = json!(source);
    } else {
        req["from"] = json!(absolute(source, cwd));
    }
    if let Some(m) = mode {
        req["mode"] = json!(m);
    }
    if let Some(s) = sessions {
        req["sessions"] = json!(s);
    }
    if no_archive {
        req["archive"] = json!(false);
    }
    if wait_archive {
        req["wait_archive"] = json!(true);
    }
    if dry_run {
        req["dry_run"] = json!(true);
    }
    Ok(req)
}

pub fn run_session_move(socket: &str, rest: &[&str], usage: &str) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let parsed = parse_session_move(rest, &cwd).unwrap_or_else(|_| die(1, usage));
    let mut conn = connect_timeout(socket, 45);
    let status = call(&mut conn, json!({"op": "status"}));
    let sessions = status["sessions"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let sid = match session_name::resolve(sessions, &parsed.session_ref) {
        Named::One(id) => id,
        Named::Unknown => die(2, "unknown session"),
        Named::Several(msg) => die(2, &msg),
    };
    let generation = sessions
        .iter()
        .find(|s| s["session"].as_str() == Some(&sid))
        .and_then(|s| s["generation"].as_i64())
        .unwrap_or_else(|| die(2, "unknown session"));
    let req = session_move_request(&parsed, &sid, generation);
    expect_ok(call(&mut conn, req));
}

pub fn run_project_migrate(socket: &str, rest: &[&str], usage: &str) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let req = project_migrate_request(rest, &cwd).unwrap_or_else(|_| die(1, usage));
    let mut conn = connect_timeout(socket, 90);
    expect_ok(call(&mut conn, req));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_move_parses_paths_modes_and_rejects_bad_flags() {
        let cwd = Path::new("/work");
        let a = parse_session_move(&["s1234567", "next"], cwd).unwrap();
        assert_eq!(a, SessionMoveArgs { session_ref: "s1234567".into(), dir: "/work/next".into(), mode: None });
        assert_eq!(
            session_move_request(&a, "s1234567", 3),
            json!({"op": "session.move", "session": "s1234567", "generation": 3, "dir": "/work/next"})
        );
        let b = parse_session_move(&["MyChat", "/abs/dir", "--mode", "in-place"], cwd).unwrap();
        assert_eq!(b.mode, Some("in_place"));
        assert_eq!(
            session_move_request(&b, "s9999999", 2),
            json!({"op": "session.move", "session": "s9999999", "generation": 2, "dir": "/abs/dir", "mode": "in_place"})
        );
        assert_eq!(parse_session_move(&["s1", "/b", "--mode", "renew"], cwd).unwrap().mode, Some("renew"));
        assert!(parse_session_move(&["s1"], cwd).is_err());
        assert!(parse_session_move(&["s1", "/b", "--mode", "bad"], cwd).is_err());
        assert!(parse_session_move(&["s1", "/b", "--force"], cwd).is_err());
    }

    #[test]
    fn project_migrate_parses_folder_or_project_id_and_all_flags() {
        let cwd = Path::new("/work");
        assert_eq!(
            project_migrate_request(&["old", "new"], cwd).unwrap(),
            json!({"op": "project.migrate", "from": "/work/old", "dir": "/work/new"})
        );
        assert_eq!(
            project_migrate_request(&["0123456789ab", "/new/proj", "--mode", "in-place", "--sessions", "open", "--no-archive", "--dry-run"], cwd).unwrap(),
            json!({
                "op": "project.migrate",
                "project": "0123456789ab",
                "dir": "/new/proj",
                "mode": "in_place",
                "sessions": "open",
                "archive": false,
                "dry_run": true
            })
        );
        assert_eq!(
            project_migrate_request(&["/old", "/new", "--wait-archive"], cwd).unwrap(),
            json!({"op": "project.migrate", "from": "/old", "dir": "/new", "wait_archive": true})
        );
        assert!(project_migrate_request(&["/old", "/new", "--no-archive", "--wait-archive"], cwd).is_err());
        assert!(project_migrate_request(&["/old"], cwd).is_err());
        assert!(project_migrate_request(&["/old", "/new", "--sessions", "bad"], cwd).is_err());
    }
}
