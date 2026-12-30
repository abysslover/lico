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
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn parses_plain_text_flags_and_stdin_cleanly() {
        let cwd = PathBuf::from("/work/repo");
        assert_eq!(
            parse_broadcast(&["hello\r\nall"], &cwd, || unreachable!()).unwrap(),
            json!({"op": "transfer.broadcast", "text": "hello\nall"})
        );
        assert_eq!(
            parse_broadcast(&["--folder-prefix", "/proj/a", "--include-disconnected", "go"], &cwd, || unreachable!()).unwrap(),
            json!({"op": "transfer.broadcast", "text": "go", "folder_prefix": "/proj/a", "include_disconnected": true})
        );
        assert_eq!(
            parse_broadcast(&["-", "--folder-prefix", "sub/dir"], &cwd, || "from stdin".into()).unwrap(),
            json!({"op": "transfer.broadcast", "text": "from stdin", "folder_prefix": "/work/repo/sub/dir"})
        );
    }

    #[test]
    fn rejects_missing_text_duplicate_flags_and_unknown_options() {
        let cwd = PathBuf::from("/work");
        for bad in [
            &[][..],
            &["--include-disconnected"][..],
            &["hi", "extra"][..],
            &["hi", "--unknown"][..],
            &["hi", "--folder-prefix"][..],
            &["hi", "--from", "s1"][..],
            &["hi", "--include-disconnected", "--include-disconnected"][..],
            &["--help"][..],
        ] {
            assert_eq!(parse_broadcast(bad, &cwd, || "x".into()), Err("usage"), "{bad:?}");
        }
        assert_eq!(parse_broadcast(&["-"], &cwd, String::new), Err("usage"));
    }
}
