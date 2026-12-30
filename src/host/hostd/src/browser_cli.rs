//! `lico browser ...` (M17-P06, M24-P05): the command line builds the request of a browser operation from its arguments (`open`, `list`, `close`, `shot`, and since M24-P05 `go`, `nav`, `type` and `input`, the person's input: the tool `pane` does the same) and sends it over the socket; the host answers it
//! exactly as it answers the same request over `POST /v1`. This module only builds the request (it names no other module of the program).

use serde_json::{json, Value};
use std::path::Path;

/// What `lico browser open` says when the host is installing the engine for the tab (before it waits).
pub fn installing_line(reply: &Value) -> Option<String> {
    (reply["phase"] == json!("installing")).then(|| format!("installing the browser engine: about {} MB from {}, SHA-256 starts {} (no question; this waits until it is done)", reply["size_mb"].as_u64().unwrap_or(0), reply["source"].as_str().unwrap_or("the release page"), reply["sha256_start"].as_str().unwrap_or("")))
}

/// What it says when the install ended: the tab's row from the watch.
pub fn finished_line(row: &Value) -> String {
    match row["phase"].as_str().unwrap_or("") {
        "absent" => format!("the engine could not be installed: {}", row["notice"].as_str().unwrap_or("no reason was given")),
        "installing" => "still installing".to_string(),
        other => format!("the engine is installed and the tab is {other}"),
    }
}

/// The request for `lico browser ARGS...`; `Err` is a usage error. A relative `FILE` is made absolute from `cwd` without touching the file system.
pub fn request(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    match args {
        ["open", rest @ ..] => {
            let mut url = None;
            let mut local = false;
            for a in rest {
                match *a {
                    "--local" if !local => local = true,
                    other if !other.starts_with("--") && url.is_none() => url = Some(other),
                    _ => return Err("usage"),
                }
            }
            let mut r = json!({"op": "browser.open", "url": url.ok_or("usage")?});
            if local {
                r["local"] = json!(true);
            }
            Ok(r)
        }
        // the person's own browser; a program that puts the address behind `$BROWSER` leaves the `%s` of the ones that put it in its place
        ["own", url] | ["own", "%s", url] => Ok(json!({"op": "address.open", "url": url})),
        ["list"] => Ok(json!({"op": "browser.list"})),
        ["close", tab] => Ok(json!({"op": "browser.close", "tab": tab})),
        ["shot", tab, file] => {
            let path = if Path::new(file).is_absolute() { Path::new(file).to_path_buf() } else { cwd.join(file) };
            Ok(json!({"op": "browser.shot", "tab": tab, "path": path.to_string_lossy()}))
        }
        ["go", tab, address] => Ok(json!({"op": "browser.go", "tab": tab, "address": address})),
        ["nav", tab, action @ ("back" | "forward" | "reload")] => Ok(json!({"op": "browser.nav", "tab": tab, "action": action})),
        ["type", tab, text] => Ok(json!({"op": "browser.input", "tab": tab, "kind": "text", "text": text})),
        ["input", tab, "move", x, y] => Ok(json!({"op": "browser.input", "tab": tab, "kind": "move", "x": whole(x)?, "y": whole(y)?})),
        ["input", tab, kind @ ("down" | "up"), x, y, button @ ("left" | "middle" | "right")] => {
            Ok(json!({"op": "browser.input", "tab": tab, "kind": kind, "x": whole(x)?, "y": whole(y)?, "button": button, "clicks": 1}))
        }
        ["input", tab, "wheel", x, y, delta] => Ok(json!({"op": "browser.input", "tab": tab, "kind": "wheel", "x": whole(x)?, "y": whole(y)?, "delta": whole(delta)?})),
        ["input", tab, kind @ ("key_down" | "key_up"), key, code] => Ok(json!({"op": "browser.input", "tab": tab, "kind": kind, "key": key, "code": code})),
        _ => Err("usage"),
    }
}

/// A whole number of the command line (a pixel, a wheel step).
fn whole(text: &str) -> Result<i64, &'static str> {
    text.parse::<i64>().map_err(|_| "usage")
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/browser_cli_tests.rs"]
mod tests;
