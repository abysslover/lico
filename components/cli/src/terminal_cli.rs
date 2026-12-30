//! `lico terminal ...` (M23-P02): the command line builds the request of a terminal operation from its arguments and sends it over the socket (the terminal's operations are
//! socket-only). This module only builds the request and, for `show --text`, reads a screen as plain text; it names no other module of the program.

use serde_json::{json, Value};
use std::path::Path;

/// `COLSxROWS` as two numbers; the host checks the bounds.
fn size(text: &str) -> Option<(u64, u64)> {
    let (c, r) = text.split_once('x')?;
    Some((c.parse().ok().filter(|n| *n > 0)?, r.parse().ok().filter(|n| *n > 0)?))
}

/// The request for `lico terminal ARGS...`; `Err` is a usage error. A relative `--cwd` is made absolute from `cwd` without touching the file system; no `--cwd` is the folder the
/// command runs in.
pub fn request(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    match args {
        ["open", rest @ ..] => {
            let mut r = json!({"op": "terminal.open"});
            let (mut dir, mut shell, mut ssh_host, mut dims) = (None, None, None, None);
            let mut it = rest.iter();
            while let Some(flag) = it.next() {
                let slot = match *flag {
                    "--cwd" => &mut dir,
                    "--shell" => &mut shell,
                    "--ssh-host" => &mut ssh_host,
                    "--size" => &mut dims,
                    _ => return Err("usage"),
                };
                if slot.is_some() {
                    return Err("usage");
                }
                *slot = Some(*it.next().ok_or("usage")?);
            }
            if let Some(host) = ssh_host {
                if shell.is_some() {
                    return Err("usage");
                }
                r["ssh_host"] = json!(host);
                if let Some(d) = dir {
                    if d != "~" && !lico_os::rooted(d) {
                        return Err("usage");
                    }
                    r["cwd"] = json!(d);
                }
            } else {
                let dir = dir.map_or_else(|| cwd.to_path_buf(), |d| if Path::new(d).is_absolute() { Path::new(d).to_path_buf() } else { cwd.join(d) });
                r["cwd"] = json!(dir.to_string_lossy());
                if let Some(s) = shell {
                    r["shell"] = json!(s);
                }
            }
            if let Some(d) = dims {
                let (cols, rows) = size(d).ok_or("usage")?;
                r["cols"] = json!(cols);
                r["rows"] = json!(rows);
            }
            Ok(r)
        }
        ["list"] => Ok(json!({"op": "terminal.list"})),
        ["close", tab] => Ok(json!({"op": "terminal.close", "tab": tab})),
        ["send", tab, text, rest @ ..] if matches!(rest, [] | ["--enter"]) => {
            let text = if rest.is_empty() { text.to_string() } else { format!("{text}\r") }; // Enter is a carriage return to a terminal
            Ok(json!({"op": "terminal.input", "tab": tab, "text": text}))
        }
        ["show", tab, rest @ ..] => {
            let mut r = json!({"op": "terminal.watch", "tab": tab, "seq": 0});
            let mut it = rest.iter();
            while let Some(flag) = it.next() {
                match *flag {
                    "--text" => {}
                    "--scroll" => r["scroll"] = json!(it.next().ok_or("usage")?.parse::<u64>().map_err(|_| "usage")?),
                    _ => return Err("usage"),
                }
            }
            Ok(r)
        }
        ["resize", tab, dims] => {
            let (cols, rows) = size(dims).ok_or("usage")?;
            Ok(json!({"op": "terminal.resize", "tab": tab, "cols": cols, "rows": rows}))
        }
        _ => Err("usage"),
    }
}

/// The screen of a `show --text` as plain text: each line's runs joined, the blank lines at the bottom dropped. `None` when the command is not `show --text` or the reply is not a
/// screen.
pub fn plain_text(args: &[&str], reply: &Value) -> Option<String> {
    if !matches!(args, ["show", _, rest @ ..] if rest.contains(&"--text")) || reply["ok"] != json!(1) {
        return None;
    }
    let mut lines: Vec<String> = reply["lines"].as_array()?.iter().map(|l| l.as_array().map(|runs| runs.iter().filter_map(|r| r[0].as_str()).collect()).unwrap_or_default()).collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    Some(lines.iter().map(|l| format!("{l}\n")).collect())
}

#[cfg(test)]
#[path = "../../../tests/components/cli/unit/terminal_cli__tests.rs"]
mod tests;
