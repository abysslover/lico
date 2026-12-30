//! `lico session broadcast TEXT|- [--folder-prefix PATH] [--include-disconnected]` CLI helper (`M33-P74`).

use serde_json::{json, Value};
use std::path::Path;

use lico_host_guard::client::{call, connect, die, expect_ok};

fn with_lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Parses `lico session broadcast` arguments after `"broadcast"` into a `transfer.broadcast` request JSON.
pub fn parse_broadcast(args: &[&str], cwd: &Path, read_stdin: impl FnOnce() -> String) -> Result<Value, &'static str> {
    let mut raw_text: Option<&str> = None;
    let mut folder_prefix: Option<String> = None;
    let mut include_disconnected = false;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx] {
            "--help" | "-h" => return Err("usage"),
            "--include-disconnected" => {
                if include_disconnected {
                    return Err("usage");
                }
                include_disconnected = true;
            }
            "--folder-prefix" => {
                if folder_prefix.is_some() {
                    return Err("usage");
                }
                idx += 1;
                let dir = args.get(idx).copied().filter(|s| !s.is_empty()).ok_or("usage")?;
                let resolved = if dir == "~" || dir.starts_with("~/") || lico_os::rooted(dir) {
                    dir.to_string()
                } else {
                    cwd.join(dir).to_string_lossy().into_owned()
                };
                folder_prefix = Some(resolved);
            }
            "-" if raw_text.is_none() => raw_text = Some("-"),
            other if !other.starts_with('-') && raw_text.is_none() => raw_text = Some(other),
            _ => return Err("usage"),
        }
        idx += 1;
    }

    let Some(arg) = raw_text else {
        return Err("usage");
    };
    let text = if arg == "-" { read_stdin() } else { with_lf(arg) };
    if text.is_empty() {
        return Err("usage");
    }

    let mut req = json!({"op": "transfer.broadcast", "text": text});
    if let Some(prefix) = folder_prefix {
        req["folder_prefix"] = json!(prefix);
    }
    if include_disconnected {
        req["include_disconnected"] = json!(true);
    }
    Ok(req)
}

/// Executes `lico session broadcast ...` against the host socket and prints the JSON reply.
pub fn run_broadcast(socket: &str, rest: &[&str], usage: &str, read_stdin: impl FnOnce() -> String) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let req = parse_broadcast(rest, &cwd, read_stdin).unwrap_or_else(|_| die(1, usage));
    expect_ok(call(&mut connect(socket), req));
}

#[cfg(test)]
#[path = "../../../tests/components/cli/unit/broadcast_cli__tests.rs"]
mod tests;
