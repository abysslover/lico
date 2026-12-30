//! `session archive`, `session close|delete|purge`, and `session focus` CLI helpers (`lico-cli`).

use serde_json::{json, Value};

use lico_host_guard::client::{call, connect, die, expect_ok, Conn};

#[derive(Debug, PartialEq, Eq)]
pub enum ArchiveTarget {
    Conv { provider: String, provider_session: String },
    Session(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct ArchiveArgs {
    pub target: ArchiveTarget,
    pub archived: bool,
    pub force: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CloseArgs {
    pub target: String,
    pub worktree: Option<&'static str>,
    pub force_dirty: bool,
    pub hide_tab: bool,
}

/// Parses `lico session archive <ID|NAME|PREFIX|PROVIDER:CONV> [--unarchive] [--force]`.
pub fn parse_archive(args: &[&str]) -> Result<ArchiveArgs, &'static str> {
    let mut target: Option<&str> = None;
    let mut archived = true;
    let mut force = false;
    for tok in args {
        match *tok {
            "--unarchive" if archived => archived = false,
            "--force" if !force => force = true,
            other if other.starts_with('-') => return Err("usage"),
            word if target.is_none() && !word.is_empty() => target = Some(word),
            _ => return Err("usage"),
        }
    }
    let raw = target.ok_or("usage")?;
    let parsed = if let Some((provider, conv)) = raw.split_once(':') {
        if !matches!(provider, "claude" | "codex" | "agy") || conv.is_empty() {
            return Err("usage");
        }
        ArchiveTarget::Conv { provider: provider.to_string(), provider_session: conv.to_string() }
    } else {
        ArchiveTarget::Session(raw.to_string())
    };
    Ok(ArchiveArgs { target: parsed, archived, force })
}

/// Builds a `session.archive` request for `PROVIDER:CONV` (omitting `force` when false so older daemons accept unforced calls).
pub fn archive_request_conv(provider: &str, provider_session: &str, archived: bool, force: bool) -> Value {
    let mut req = json!({"op": "session.archive", "provider": provider, "provider_session": provider_session, "archived": archived});
    if force {
        req["force"] = json!(true);
    }
    req
}

/// Builds a `session.archive` request for a resolved session ID (omitting `force` when false).
pub fn archive_request_session(session: &str, archived: bool, force: bool) -> Value {
    let mut req = json!({"op": "session.archive", "session": session, "archived": archived});
    if force {
        req["force"] = json!(true);
    }
    req
}

/// Parses `lico session close|delete|purge <ID|NAME|PREFIX> [--hide-tab] [--keep-worktree|--remove-worktree] [--force-dirty]`.
pub fn parse_close_or_purge(op: &str, args: &[&str]) -> Result<CloseArgs, &'static str> {
    let Some(target) = args.first().copied().filter(|s| !s.is_empty() && !s.starts_with('-')) else {
        return Err("usage");
    };
    let mut worktree: Option<&'static str> = None;
    let mut force_dirty = false;
    let mut hide_tab = false;
    for tok in &args[1..] {
        match *tok {
            "--keep-worktree" if worktree.is_none() => worktree = Some("keep"),
            "--remove-worktree" if worktree.is_none() => worktree = Some("remove"),
            "--force-dirty" if !force_dirty => force_dirty = true,
            "--hide-tab" if op == "close" && !hide_tab => hide_tab = true,
            _ => return Err("usage"),
        }
    }
    Ok(CloseArgs { target: target.to_string(), worktree, force_dirty, hide_tab })
}

/// Parses `lico session focus <ID|NAME|PREFIX>`.
pub fn parse_focus(args: &[&str]) -> Result<String, &'static str> {
    match args {
        [word] if !word.is_empty() && !word.starts_with('-') => Ok((*word).to_string()),
        _ => Err("usage"),
    }
}

/// Resolves `<ID|NAME|PREFIX>` against the host's sessions (`session.list`, falling back to `status` when `word` is not an exact id).
fn resolve_session(conn: &mut Conn, word: &str) -> (String, Option<i64>) {
    let mut sessions = call(conn, json!({"op": "session.list"}))["sessions"].as_array().cloned().unwrap_or_default();
    if !sessions.iter().any(|s| s["session"].as_str() == Some(word)) {
        sessions = call(conn, json!({"op": "status"}))["sessions"].as_array().cloned().unwrap_or_default();
    }
    let id = match crate::session_name::resolve(&sessions, word) {
        crate::session_name::Named::One(id) => id,
        crate::session_name::Named::Unknown => word.to_string(),
        crate::session_name::Named::Several(line) => die(2, &line),
    };
    let generation = sessions.iter().find(|s| s["session"].as_str() == Some(id.as_str())).and_then(|s| s["generation"].as_i64());
    (id, generation)
}

/// Executes `lico session archive ...`.
pub fn run_archive(socket: &str, rest: &[&str], usage: &str) {
    let parsed = parse_archive(rest).unwrap_or_else(|_| die(1, usage));
    let mut conn = connect(socket);
    let req = match parsed.target {
        ArchiveTarget::Conv { provider, provider_session } => archive_request_conv(&provider, &provider_session, parsed.archived, parsed.force),
        ArchiveTarget::Session(word) => {
            let (id, _) = resolve_session(&mut conn, &word);
            archive_request_session(&id, parsed.archived, parsed.force)
        }
    };
    expect_ok(call(&mut conn, req));
}

/// Executes `lico session close|delete|purge ...`.
pub fn run_close_or_purge(socket: &str, op: &str, rest: &[&str], usage: &str) {
    let parsed = parse_close_or_purge(op, rest).unwrap_or_else(|_| die(1, usage));
    let host_op = if op == "close" { "session.close" } else { "session.purge" };
    let mut conn = connect(socket);
    let (id, generation) = resolve_session(&mut conn, &parsed.target);
    let generation = generation.unwrap_or_else(|| die(2, "unknown session"));
    let mut req = json!({"op": host_op, "session": id, "generation": generation});
    if let Some(policy) = parsed.worktree {
        req["worktree"] = json!(policy);
    }
    if parsed.force_dirty {
        req["force_dirty"] = json!(true);
    }
    if parsed.hide_tab {
        req["hide_tab"] = json!(true);
    }
    expect_ok(call(&mut conn, req));
}

/// Refuses `lico session focus` when invoked from inside an agent session (`LICO_SESSION` set).
pub fn focus_allowed(in_session: bool) -> Result<(), &'static str> {
    if in_session {
        Err("session focus is not allowed from inside an agent session: the person switches tabs in the window or from their own shell")
    } else {
        Ok(())
    }
}

/// Executes `lico session focus <ID|NAME|PREFIX>`.
pub fn run_focus(socket: &str, rest: &[&str], usage: &str) {
    if let Err(msg) = focus_allowed(std::env::var_os("LICO_SESSION").is_some()) {
        die(1, msg);
    }
    let word = parse_focus(rest).unwrap_or_else(|_| die(1, usage));
    let mut conn = connect(socket);
    let (id, _) = resolve_session(&mut conn, &word);
    expect_ok(call(&mut conn, json!({"op": "session.focus", "session": id})));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_archive_handles_session_and_provider_conv_with_flags() {
        assert_eq!(
            parse_archive(&["agy:7c4a0135-0bac"]),
            Ok(ArchiveArgs { target: ArchiveTarget::Conv { provider: "agy".into(), provider_session: "7c4a0135-0bac".into() }, archived: true, force: false })
        );
        assert_eq!(
            parse_archive(&["InhouseData-Refiner", "--force"]),
            Ok(ArchiveArgs { target: ArchiveTarget::Session("InhouseData-Refiner".into()), archived: true, force: true })
        );
        assert_eq!(
            parse_archive(&["--unarchive", "s236224"]),
            Ok(ArchiveArgs { target: ArchiveTarget::Session("s236224".into()), archived: false, force: false })
        );
        assert_eq!(parse_archive(&[]), Err("usage"));
        assert_eq!(parse_archive(&["local:abc"]), Err("usage"));
        assert_eq!(parse_archive(&["agy:"]), Err("usage"));
        assert_eq!(parse_archive(&["s1", "--unknown"]), Err("usage"));
        assert_eq!(parse_archive(&["s1", "s2"]), Err("usage"));

        // force is omitted when false so older daemons accept unforced calls
        let plain = archive_request_conv("agy", "c1", true, false);
        assert!(plain.get("force").is_none() && plain["archived"] == json!(true));
        let forced = archive_request_conv("agy", "c1", true, true);
        assert_eq!(forced["force"], json!(true));
        let by_sess = archive_request_session("s1", true, false);
        assert!(by_sess.get("force").is_none() && by_sess["session"] == json!("s1"));
    }

    #[test]
    fn parse_close_or_purge_supports_hide_tab_on_close_only() {
        assert_eq!(
            parse_close_or_purge("close", &["MySession", "--hide-tab", "--keep-worktree"]),
            Ok(CloseArgs { target: "MySession".into(), worktree: Some("keep"), force_dirty: false, hide_tab: true })
        );
        assert_eq!(parse_close_or_purge("purge", &["MySession", "--hide-tab"]), Err("usage"));
        assert_eq!(parse_close_or_purge("delete", &["MySession", "--hide-tab"]), Err("usage"));
        assert_eq!(parse_close_or_purge("close", &[]), Err("usage"));
        assert_eq!(parse_close_or_purge("close", &["--hide-tab"]), Err("usage"));
    }

    #[test]
    fn parse_focus_requires_single_target_word() {
        assert_eq!(parse_focus(&["DataSpec-Refiner"]), Ok("DataSpec-Refiner".into()));
        assert_eq!(parse_focus(&["s90bb9a6"]), Ok("s90bb9a6".into()));
        assert_eq!(parse_focus(&[]), Err("usage"));
        assert_eq!(parse_focus(&["a", "b"]), Err("usage"));
        assert_eq!(parse_focus(&["--bad"]), Err("usage"));
        assert!(focus_allowed(false).is_ok());
        assert!(focus_allowed(true).is_err());
    }
}
