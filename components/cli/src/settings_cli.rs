//! `lico settings [FLAGS]`: the request of the operation `settings.set` that the flags make. `cli.rs` sends it over the socket as it does the other commands; the host
//! checks every value again. `Err` is a usage error (a value that is not one of the choices, a number that is not a number, or no flag at all).

use serde_json::{json, Value};

fn on_off(value: String) -> Result<bool, &'static str> {
    match value.as_str() {
        "on" | "true" | "1" => Ok(true),
        "off" | "false" | "0" => Ok(false),
        _ => Err("usage"),
    }
}

/// One of the listed words, as the flag was given.
fn one_of(value: String, choices: &[&str]) -> Result<Value, &'static str> {
    if choices.contains(&value.as_str()) { Ok(json!(value)) } else { Err("usage") }
}

/// The request for the flags among `args` (the whole command line after the socket option, flags in any place). `flag` reads the value of one flag of `args`: the command line gives it, so that this
/// module names nothing of `cli` (it was made a module of its own to give `cli.rs` room, and a module that names the one that names it would be a second one in the cycle of the hubs).
pub fn request(args: &[String], flag: fn(&[String], &str) -> Option<String>) -> Result<Value, &'static str> {
    let flag = |name: &str| flag(args, name);
    let mut request = json!({"op": "settings.set"});
    let mut any = false;
    for (name, key) in [("--clipboard-write", "clipboard_write"), ("--agent-panes", "agent_panes"), ("--agent-talk", "agent_talk"), ("--notifications", "notifications"), ("--claude-chrome", "claude_chrome"), ("--agy-chrome", "agy_chrome"), ("--go-on", "goes_on"), ("--global-rules", "global_rules"), ("--claude-ai", "claude_ai")] {
        if let Some(v) = flag(name) {
            request[key] = json!(on_off(v)?);
            any = true;
        }
    }
    if let Some(v) = flag("--group-by") {
        request["group_by"] = one_of(v, &["account", "workspace"])?;
        any = true;
    }
    if let Some(v) = flag("--font-size") {
        let px: i64 = v.parse().map_err(|_| "usage")?;
        request["font_px"] = json!(px);
        any = true;
    }
    if let Some(v) = flag("--last-cwd") {
        if v.is_empty() {
            request["last_cwd"] = json!("");
        } else {
            let p = std::path::Path::new(&v);
            let abs = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf()) };
            request["last_cwd"] = json!(abs.to_string_lossy());
        }
        any = true;
    }
    if let Some(v) = flag("--last-view") {
        request["last_view"] = one_of(v, &["start", "files", "session"])?;
        any = true;
    }
    if let Some(v) = flag("--last-session") {
        request["last_session"] = json!(v);
        any = true;
    }
    for (name, key) in [("--native-claude", "native_claude"), ("--native-codex", "native_codex")] {
        if let Some(v) = flag(name) {
            request[key] = one_of(v, &["on", "off", "ask"])?;
            any = true;
        }
    }
    if let Some(v) = flag("--show-hidden") {
        request["show_hidden"] = json!(on_off(v)?);
        any = true;
    }
    if any { Ok(request) } else { Err("usage") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flag(args: &[String], name: &str) -> Option<String> {
        args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
    }

    #[test]
    fn agy_chrome_flag_maps_on_and_off_and_rejects_other_values() {
        let on = request(&["settings".into(), "--agy-chrome".into(), "on".into()], flag).unwrap();
        assert_eq!(on, json!({"op": "settings.set", "agy_chrome": true}));
        let off = request(&["settings".into(), "--agy-chrome".into(), "off".into()], flag).unwrap();
        assert_eq!(off, json!({"op": "settings.set", "agy_chrome": false}));
        assert_eq!(request(&["settings".into(), "--agy-chrome".into(), "maybe".into()], flag), Err("usage"));
    }
}
