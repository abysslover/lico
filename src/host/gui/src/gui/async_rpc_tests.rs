//! Permanent regression guardrails ensuring no non-test GUI code makes blocking synchronous
//! `host_call` / `host_call_within` RPCs for long-running operations or with timeouts >= 3 seconds
//! (which would freeze the `winit` event loop past desktop WM `_NET_WM_PING` thresholds).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::gui::panel::confirm::Act;
use crate::gui::panel::sendto::Source;
use crate::gui::scroll_oracle::app;
use crate::gui::ui::Row;

const BANNED_SYNC_OPS: [&str; 11] = [
    "session.renew",
    "session.continue",
    "session.create",
    "transfer.send",
    "project.migrate",
    "session.move",
    "session.options",
    "host.renew",
    "fleet.pause",
    "fleet.renew",
    "fleet.continue_stopped",
];

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn is_test_only_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.ends_with("_tests.rs") || name.ends_with("_oracle.rs") || name == "scroll_oracle.rs"
}

/// Drops any inline `#[cfg(test)]` module at the bottom of a file so only production code is audited.
fn non_test_code(src: &str) -> &str {
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        if line.trim() == "#[cfg(test)]" {
            return &src[..offset];
        }
        offset += line.len();
    }
    src
}

fn strip_line_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut esc = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

/// Extracts the balanced `(...)` argument text starting at the `(` index in `src`.
fn balanced_parens(src: &str, open_idx: usize) -> Option<&str> {
    let bytes = src.as_bytes();
    if bytes.get(open_idx) != Some(&b'(') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for (i, &b) in bytes.iter().enumerate().skip(open_idx) {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&src[open_idx + 1..i]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits top-level comma-separated arguments (ignoring commas inside nested brackets or strings).
fn split_top_level_args(args: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for (i, &b) in args.as_bytes().iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                out.push(args[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(args[start..].trim());
    out
}

#[test]
fn no_non_test_gui_code_makes_long_or_slow_synchronous_host_calls() {
    let src_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_root, &mut files);
    files.sort();
    assert!(!files.is_empty(), "expected GUI source files under {}", src_root.display());

    let mut violations = Vec::new();
    let mut panel_call_seconds: Option<u64> = None;

    for path in &files {
        if is_test_only_file(path) {
            continue;
        }
        let rel = path.strip_prefix(&src_root).unwrap_or(path).display().to_string();
        let raw = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        let prod = non_test_code(&raw);
        let cleaned: String = prod
            .lines()
            .map(|l| format!("{}\n", strip_line_comment(l)))
            .collect();

        if rel.ends_with("panel.rs") {
            for line in cleaned.lines() {
                if let Some(rest) = line.trim().strip_prefix("const CALL_SECONDS: u64 =") {
                    if let Ok(v) = rest.trim().trim_end_matches(';').trim().parse::<u64>() {
                        panel_call_seconds = Some(v);
                    }
                }
            }
        }

        for needle in [".host_call(", ".host_call_within("] {
            let mut search_from = 0usize;
            while let Some(pos) = cleaned[search_from..].find(needle) {
                let abs = search_from + pos;
                let line_no = cleaned[..abs].bytes().filter(|&b| b == b'\n').count() + 1;
                let open = abs + needle.len() - 1;
                search_from = open + 1;
                let Some(arg_str) = balanced_parens(&cleaned, open) else {
                    violations.push(format!("{rel}:{line_no}: unclosed call to {needle}"));
                    continue;
                };

                // Look at a small preceding window (up to 6 lines) too, in case the request JSON was bound to `let req = ...;` right above.
                let window_start = cleaned[..abs]
                    .rmatch_indices('\n')
                    .nth(6)
                    .map_or(0, |(idx, _)| idx + 1);
                let context = &cleaned[window_start..open + arg_str.len() + 2];
                for op in BANNED_SYNC_OPS {
                    let quoted = format!("\"{op}\"");
                    if context.contains(&quoted) {
                        violations.push(format!("{rel}:{line_no}: synchronous {needle} invokes long-running op {quoted}"));
                    }
                }

                if needle == ".host_call_within(" {
                    let args = split_top_level_args(arg_str);
                    let timeout_expr = args.get(1).copied().unwrap_or("");
                    let is_panel_wrapper = rel.ends_with("panel.rs") && timeout_expr == "CALL_SECONDS";
                    if !is_panel_wrapper {
                        match timeout_expr.parse::<u64>() {
                            Ok(secs) if secs < 3 => {}
                            Ok(secs) => violations.push(format!(
                                "{rel}:{line_no}: synchronous host_call_within timeout {secs}s >= 3s (convert to spawn_host_call)"
                            )),
                            Err(_) => violations.push(format!(
                                "{rel}:{line_no}: synchronous host_call_within uses non-literal timeout `{timeout_expr}` (must be literal < 3s or spawn_host_call)"
                            )),
                        }
                    }
                }
            }
        }
    }

    let default_s = panel_call_seconds.expect("panel.rs must define `const CALL_SECONDS: u64`");
    assert!(default_s < 3, "panel.rs default CALL_SECONDS={default_s}s must be < 3s");
    assert!(violations.is_empty(), "Synchronous GUI RPC violations:\n{}", violations.join("\n"));
}

#[test]
fn exit_and_continue_closes_panel_guards_duplicates_and_applies_async_completion() {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row {
        session: "session-s0".into(),
        provider: "claude".into(),
        state: "running".into(),
        generation: 3,
        fill: Some((310_000, Some(1_000_000))),
        ..Default::default()
    }];
    a.session = "session-s0".into();

    // Simulate an in-flight renew already active for session-s0: opening Reset and picking E closes panel & blocks duplicate RPC.
    a.ui.inflight.renew.insert("session-s0".into());
    a.ask_open(Act::Context);
    assert!(a.context_asked().is_some());
    a.context_pick("E");
    assert!(a.ui.panel.is_none(), "panel must close immediately");
    assert_eq!(a.ui.flash.as_deref(), Some("Already renewing this session..."));

    // Completion clears the in-flight guard and applies the success flash.
    a.on_session_renew_done("session-s0".into(), 3, false, false, json!({"ok": 1, "generation": 4}));
    assert!(!a.ui.inflight.renew.contains("session-s0"), "in-flight guard cleared after completion");
    assert_eq!(a.ui.flash.as_deref(), Some("The session goes on in an empty context."));
    assert!(a.dirty);

    // Error path for cross-provider renew ("Continue in Codex") also clears guard and reports refusal.
    a.ui.inflight.renew.insert("session-s0".into());
    a.on_session_renew_done("session-s0".into(), 3, false, true, json!({"ok": 0, "error": "read_only"}));
    assert!(!a.ui.inflight.renew.contains("session-s0"));
    assert_eq!(a.ui.flash.as_deref(), Some("Not done: another program drives this conversation."));

    // Success path for cross-provider renew switches to the new session.
    a.ui.inflight.renew.insert("session-s0".into());
    a.on_session_renew_done("session-s0".into(), 3, false, true, json!({"ok": 1, "session": "session-new"}));
    assert!(!a.ui.inflight.renew.contains("session-s0"));
    assert_eq!(a.pending_show, Some(("session-new".into(), None)));
    assert_eq!(a.ui.flash.as_deref(), Some("The conversation goes on here, in a new session."));
}

#[test]
fn continue_in_and_transfer_send_guard_duplicates_and_clear_on_async_done() {
    let mut a = app(1.0, false);
    a.ui.rows = vec![
        Row { session: "session-s0".into(), name: "api".into(), provider: "claude".into(), state: "running".into(), generation: 1, ..Default::default() },
        Row { session: "session-s1".into(), name: "docs".into(), provider: "codex".into(), state: "running".into(), generation: 1, ..Default::default() },
    ];
    a.ui.numbered = vec!["session-s0".into(), "session-s1".into()];
    a.session = "session-s0".into();

    // Duplicate session.continue blocked cleanly when in flight.
    a.ui.inflight.cont.insert("session-s0".into());
    a.continue_ask();
    assert!(a.continue_touch(0));
    assert!(a.ui.panel.is_none());
    assert_eq!(a.ui.flash.as_deref(), Some("Continue in: already in progress."));
    a.on_continue_done("session-s0".into(), "agy", false, json!({"ok": 0, "error": "busy"}));
    assert!(!a.ui.inflight.cont.contains("session-s0"));
    assert!(a.ui.flash.as_deref().is_some_and(|f| f.contains("busy")));

    // Duplicate transfer.send blocked cleanly when in flight, and cleared on async done.
    a.ui.inflight.send.insert("session-s0".into());
    a.ed.put("hello");
    a.send_ask();
    a.send_key('2');
    a.send_go();
    assert!(a.ui.panel.as_ref().is_some_and(|p| p.notice.contains("already in progress")));
    a.on_transfer_send_done(0, "session-s0".into(), "session-s1".into(), Source::Draft, 5, json!({"ok": 1, "delivery": "inline", "size": 5, "receiver": "idle"}));
    assert!(!a.ui.inflight.send.contains("session-s0"));
    assert!(a.ui.panel.is_none());
    assert_eq!(a.ed.text(), "");
}
