//! `@AgentName` mention parser, session resolver, and recent-context bundler (`M08-P01`).
//!
//! Supports:
//! - Leading mentions (`@Pri-Avatar 오늘 날씨 알려줘`, `@"Pri Avatar": ...`, `@s3f20f6 ...`) in
//!   human session prompts: immediately authorizes the pair (`owner_authorized = true`), attaches
//!   up to the last 8 user/assistant turns (`<= 16 KiB`) from the calling session + Call Room
//!   transcript, records a clickable Call Room jump card in the caller, and dispatches round 1.
//! - Inline mentions (`Pri-Lico야, @Pri-Avatar 에게 물어봐줘`): immediately connects & pre-authorizes
//!   the Call Room (`keep = true` both ways, zero approval modal) and informs the caller's LLM of
//!   the target session ID and active owner authorization.

use lico_text::{clip, sanitize};
use lico_core::core::{self, Shared};
use lico_text::leads;
use lico_core::session::State;
use crate::transfer;

#[derive(Clone, Debug)]
struct Candidate {
    id: String,
    name: Option<String>,
    auto_title: Option<String>,
    label: String,
    running: bool,
}

fn collect_candidates(shared: &Shared, exclude_id: Option<&str>) -> Vec<Candidate> {
    let list = shared.sessions.read().unwrap().clone();
    let mut out = Vec::new();
    for arc in list {
        let s = arc.lock().unwrap();
        if s.purged || exclude_id == Some(s.id.as_str()) {
            continue;
        }
        out.push(Candidate {
            id: s.id.clone(),
            name: s.settings.name.clone().filter(|n| !n.trim().is_empty()),
            auto_title: s.auto_title.clone().filter(|t| !t.trim().is_empty()),
            label: transfer::session_label(&s),
            running: s.stands() == State::Running,
        });
    }
    // Prefer running sessions first when resolving case-insensitive names.
    out.sort_by(|a, b| b.running.cmp(&a.running));
    out
}

fn created_base_matches(name: &str, lower_target: &str) -> bool {
    name.to_lowercase()
        .split_once(" - made by ")
        .is_some_and(|(base, _)| base.trim() == lower_target)
}

pub fn resolve_session_token(shared: &Shared, exclude_id: Option<&str>, raw_token: &str) -> Option<String> {
    let token = raw_token.trim();
    if token.is_empty() {
        return None;
    }
    let lower = token.to_lowercase();
    let cands = collect_candidates(shared, exclude_id);

    // 1. Exact case-insensitive match on explicit `settings.name` or `label`.
    if let Some(c) = cands.iter().find(|c| {
        c.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(token) || n.to_lowercase() == lower)
            || c.label.to_lowercase() == lower
    }) {
        return Some(c.id.clone());
    }
    // 1b. Unambiguous match on `<Name> - made by <Creator>` base name.
    let base_hits: Vec<&Candidate> = cands
        .iter()
        .filter(|c| c.name.as_deref().is_some_and(|n| created_base_matches(n, &lower)))
        .collect();
    if base_hits.len() == 1 {
        return Some(base_hits[0].id.clone());
    }
    // 2. Exact match or >= 5-char prefix on session id (`s...`).
    if token.starts_with('s') && token.len() >= 5 && token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        let id_matches: Vec<&Candidate> = cands.iter().filter(|c| c.id == token || c.id.starts_with(token)).collect();
        if id_matches.len() == 1 {
            return Some(id_matches[0].id.clone());
        }
    }
    // 3. Exact case-insensitive match on `auto_title`.
    if let Some(c) = cands.iter().find(|c| c.auto_title.as_deref().is_some_and(|t| t.to_lowercase() == lower)) {
        return Some(c.id.clone());
    }
    // 4. Unambiguous >= 3-char case-insensitive prefix on explicit `settings.name`.
    if token.chars().count() >= 3 {
        let pref: Vec<&Candidate> = cands
            .iter()
            .filter(|c| c.name.as_deref().is_some_and(|n| n.to_lowercase().starts_with(&lower)))
            .collect();
        if pref.len() == 1 {
            return Some(pref[0].id.clone());
        }
    }
    None
}

fn is_mention_boundary_prev(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => c.is_whitespace() || "([<{,:;\"'".contains(c),
    }
}

fn is_token_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// Consume one `@<token>` or `@"<quoted>"` at the start of `s`, returning `(token, rest_after_token)`.
pub fn consume_at_token(s: &str) -> Option<(&str, &str)> {
    let after_at = s.strip_prefix('@')?;
    if let Some(q) = after_at.chars().next().filter(|&c| c == '"' || c == '\'') {
        let inner = &after_at[q.len_utf8()..];
        let end = inner.find(q)?;
        let tok = &inner[..end];
        if tok.trim().is_empty() {
            return None;
        }
        return Some((tok, &inner[end + q.len_utf8()..]));
    }
    let end = after_at
        .char_indices()
        .find(|&(_, c)| !is_token_char(c))
        .map_or(after_at.len(), |(i, _)| i);
    if end == 0 {
        return None;
    }
    Some((&after_at[..end], &after_at[end..]))
}

/// Strip Korean postpositions commonly attached to `@AgentName` when no exact match exists
/// (e.g. `@Pri-Avatar에게`, `@Pri-Avatar한테`, `@Pri-Avatar야`, `@Pri-Avatar님`).
fn resolve_with_particles(shared: &Shared, exclude_id: Option<&str>, tok: &str) -> Option<String> {
    if let Some(id) = resolve_session_token(shared, exclude_id, tok) {
        return Some(id);
    }
    for suffix in ["에게서", "한테서", "에게", "한테", "으로", "로", "님", "야", "아", "은", "는", "이", "가", "을", "를"] {
        if let Some(stem) = tok.strip_suffix(suffix) {
            if !stem.is_empty() {
                if let Some(id) = resolve_session_token(shared, exclude_id, stem) {
                    return Some(id);
                }
            }
        }
    }
    None
}

/// Parse leading `@Target` mentions at the start of `text`, returning `(target_ids, cleaned_body)`.
pub fn parse_leading_mentions(shared: &Shared, exclude_id: Option<&str>, text: &str) -> Option<(Vec<String>, String)> {
    let mut cur = text.trim_start();
    let mut targets: Vec<String> = Vec::new();
    while let Some((tok, mut rest)) = consume_at_token(cur) {
        let Some(id) = resolve_with_particles(shared, exclude_id, tok) else {
            break;
        };
        if !targets.contains(&id) {
            targets.push(id);
        }
        rest = rest.trim_start_matches([':', ',']);
        cur = rest.trim_start();
    }
    if targets.is_empty() {
        return None;
    }
    let body = if cur.is_empty() { text.trim().to_string() } else { cur.to_string() };
    Some((targets, body))
}

/// Scan `text` for inline `@Target` mentions anywhere after the start.
pub fn find_inline_mentions(shared: &Shared, exclude_id: Option<&str>, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut prev: Option<char> = None;
    for (idx, ch) in text.char_indices() {
        if ch == '@' && is_mention_boundary_prev(prev) {
            if let Some((tok, _)) = consume_at_token(&text[idx..]) {
                if let Some(id) = resolve_with_particles(shared, exclude_id, tok) {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
        }
        prev = Some(ch);
    }
    out
}

/// Resolve which participant(s) `call.say` inside Call Room `(sa, sb)` addresses.
pub fn resolve_call_room_targets(
    shared: &Shared,
    sa: &str,
    la: &str,
    sb: &str,
    lb: &str,
    text: &str,
) -> Vec<String> {
    let trimmed = text.trim_start();
    if trimmed.starts_with("@all") || trimmed.starts_with("@both") || trimmed.starts_with("@모두") {
        return vec![sa.to_string(), sb.to_string()];
    }
    let mut matched = Vec::new();
    let mut prev = None;
    for (idx, ch) in text.char_indices() {
        if ch == '@' && is_mention_boundary_prev(prev) {
            if let Some((tok, _)) = consume_at_token(&text[idx..]) {
                let low = tok.to_lowercase();
                if la.to_lowercase() == low || sa.starts_with(tok) {
                    if !matched.contains(&sa.to_string()) {
                        matched.push(sa.to_string());
                    }
                } else if lb.to_lowercase() == low || sb.starts_with(tok) {
                    if !matched.contains(&sb.to_string()) {
                        matched.push(sb.to_string());
                    }
                } else if let Some(id) = resolve_with_particles(shared, None, tok) {
                    if (id == sa || id == sb) && !matched.contains(&id) {
                        matched.push(id);
                    }
                }
            }
        }
        prev = Some(ch);
    }
    if !matched.is_empty() {
        return matched;
    }
    // Default in Call Room `⇄ A / B`: route to `B` if running, else `A`.
    let b_running = core::find(shared, sb).is_some_and(|f| f.lock().unwrap().stands() == State::Running);
    if b_running {
        vec![sb.to_string()]
    } else {
        vec![sa.to_string()]
    }
}

/// Extract up to the last `max_turns` user+assistant turns (`2 * max_turns` role blocks, `<= max_bytes`)
/// from `session_id`'s durable `.seg` log, formatted cleanly and `leads::defuse`d for safe inclusion.
pub fn build_recent_context(shared: &Shared, session_id: &str, max_turns: usize, max_bytes: usize) -> String {
    let Some(found) = core::find(shared, session_id) else {
        return String::new();
    };
    let (view, text_mode) = {
        let s = found.lock().unwrap();
        if s.purged || !s.text_mode {
            return String::new();
        }
        (s.log_view(), s.text_mode)
    };
    if !text_mode {
        return String::new();
    }
    let mut blocks: Vec<(&'static str, String)> = Vec::new();
    let mut in_peer_turn = false;
    let mut in_host_notice = false;
    let _ = view.scan_each(|_, bytes| {
        let Ok(line) = std::str::from_utf8(bytes) else { return true };
        if !line.starts_with(leads::TAG) {
            if line == "[peer turn started]" {
                in_peer_turn = true;
                return true;
            }
            if line == "[person]" {
                (in_peer_turn, in_host_notice) = (false, false);
                return true;
            }
            if in_peer_turn {
                if line == "[turn completed]"
                    || line == "[turn interrupted]"
                    || line == "[turn stopped]"
                    || line == "[session closed]"
                    || line == "[provider disconnected]"
                    || line.starts_with("[turn failed")
                {
                    in_peer_turn = false;
                }
                return true;
            }
            if line == "[host notice]" || line == "[call summary]" {
                in_host_notice = true;
                return true;
            }
            if in_host_notice {
                if line == ">>" || line.starts_with(">> ") {
                    return true;
                }
                in_host_notice = false;
            }
            if line == "[peer reply]"
                || line.starts_with("[turn ")
                || line.starts_with("[exit ")
                || line.starts_with("[session ")
                || line.starts_with("[provider ")
                || line.starts_with("[tool")
                || line.starts_with("[patch]")
                || line.starts_with("[account ")
                || line.starts_with("[log recovered:")
                || line.starts_with("$ ")
                || line.starts_with("> ")
                || line.starts_with("<< ") // what it sent to another session is no part of what is said here
                || line == "$"
                || line == ">"
            {
                return true;
            }
            if let Some(u) = line.strip_prefix(">> ") {
                if u.starts_with("[from lico |") || u.starts_with("[\u{21c4} call ") {
                    return true;
                }
                let role = if u.starts_with("[peer reply from ") || u.starts_with("[from session ") {
                    "Peer"
                } else {
                    "User"
                };
                if let Some((last_role, buf)) = blocks.last_mut().filter(|(r, _)| *r == role) {
                    let _ = last_role;
                    if buf.len() < 3072 {
                        buf.push('\n');
                        buf.push_str(&clip(u, 3072 - buf.len()));
                    }
                } else {
                    blocks.push((role, clip(u, 3072)));
                }
                return true;
            }
            if line.starts_with('[') && line.ends_with("not shown]") {
                return true;
            }
        }
        let clean = line.strip_prefix(leads::TAG).unwrap_or(line);
        if clean.trim().is_empty() {
            return true;
        }
        if let Some((_, buf)) = blocks.last_mut().filter(|(r, _)| *r == "Assistant") {
            if buf.len() < 3072 {
                buf.push('\n');
                buf.push_str(&clip(clean, 3072 - buf.len()));
            }
        } else {
            blocks.push(("Assistant", clip(clean, 3072)));
        }
        true
    });

    let keep_blocks = max_turns.saturating_mul(2).max(2);
    let start_idx = blocks.len().saturating_sub(keep_blocks);
    let chosen = &blocks[start_idx..];
    let mut rendered: Vec<String> = Vec::new();
    let mut total = 0usize;
    for (role, text) in chosen.iter().rev() {
        let mut piece = String::new();
        for (i, ln) in text.lines().enumerate() {
            let formatted = if i == 0 {
                format!("  {role}: {}", sanitize(ln))
            } else {
                format!("    {}", sanitize(ln))
            };
            let safe = leads::defuse(&formatted);
            if !piece.is_empty() {
                piece.push('\n');
            }
            piece.push_str(&safe);
        }
        if total + piece.len() + 1 > max_bytes && !rendered.is_empty() {
            break;
        }
        total += piece.len() + 1;
        rendered.push(piece);
    }
    rendered.reverse();
    rendered.join("\n")
}

/// Parse `/rename` or `/rename <name>` (`--clear` clears the name).
/// Returns `Some(Ok(None))` for bare `/rename`, `Some(Ok(Some(name)))` for a valid single-line rename,
/// `Some(Err("bad_request"))` for malformed `/rename ...`, or `None` when not a `/rename` command.
pub fn parse_slash_rename(text: &str) -> Option<Result<Option<String>, &'static str>> {
    let trimmed = text.trim();
    if trimmed == "/rename" {
        return Some(Ok(None));
    }
    let rest = trimmed.strip_prefix("/rename")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    if rest.contains('\n') || rest.contains('\r') {
        return Some(Err("bad_request"));
    }
    let mut arg = rest.trim();
    if arg.len() >= 2
        && ((arg.starts_with('"') && arg.ends_with('"')) || (arg.starts_with('\'') && arg.ends_with('\'')))
    {
        arg = &arg[1..arg.len() - 1];
    }
    if arg == "--clear" {
        arg = "";
    }
    if !lico_core::wire::valid_name(arg) {
        return Some(Err("bad_request"));
    }
    Some(Ok(Some(arg.trim().to_string())))
}

/// Resolve `to` / `session` in agent MCP tools (`send`, `history`): accepts exact session IDs,
/// `@Name` / `@<id5+>` tokens (with Korean particle stripping), an exact explicit session name, or a session as the
/// headers of the host show it: the first part of its id (`id7`), alone or behind the name (M33-P22).
pub fn resolve_agent_target(shared: &Shared, caller: &str, raw_to: &str) -> Result<String, &'static str> {
    let tok = raw_to.trim();
    if tok.is_empty() {
        return Err("bad_request");
    }
    if tok == caller {
        return Ok(caller.to_string());
    }
    if core::find(shared, tok).is_some() {
        return Ok(tok.to_string());
    }
    if let Some(at_body) = tok.strip_prefix('@') {
        if resolve_with_particles(shared, None, at_body).as_deref() == Some(caller) {
            return Ok(caller.to_string());
        }
        return resolve_with_particles(shared, Some(caller), at_body).map_or_else(|| by_header(shared, tok), Ok);
    }
    let low = tok.to_lowercase();
    let list = shared.sessions.read().unwrap().clone();
    let mut running_hits = Vec::new();
    let mut all_hits = Vec::new();
    let mut base_running_hits = Vec::new();
    let mut base_all_hits = Vec::new();
    for arc in list {
        let s = arc.lock().unwrap();
        if s.purged {
            continue;
        }
        if s.settings.name.as_deref().is_some_and(|n| n.to_lowercase() == low) {
            if s.stands() == State::Running && s.id != caller {
                running_hits.push(s.id.clone());
            }
            all_hits.push(s.id.clone());
        } else if s.settings.name.as_deref().is_some_and(|n| created_base_matches(n, &low)) {
            if s.stands() == State::Running && s.id != caller {
                base_running_hits.push(s.id.clone());
            }
            base_all_hits.push(s.id.clone());
        }
    }
    if running_hits.len() == 1 {
        return Ok(running_hits.remove(0));
    }
    if all_hits.len() == 1 {
        return Ok(all_hits.remove(0));
    }
    if base_running_hits.len() == 1 {
        return Ok(base_running_hits.remove(0));
    }
    if base_all_hits.len() == 1 {
        return Ok(base_all_hits.remove(0));
    }
    if all_hits.len() > 1 {
        return Err("several_sessions"); // (the name stands for more than one: none is chosen for the caller)
    }
    by_header(shared, tok)
}

/// A session as a header of the host names it: `(s1234567)` behind a name, or that part of its id alone. An agent answers with what it was shown, so it has to do.
fn by_header(shared: &Shared, tok: &str) -> Result<String, &'static str> {
    let part = tok.strip_suffix(')').and_then(|t| t.rsplit_once('(')).map_or(tok, |(_, id)| id).trim();
    if part.len() < 7 || !part.starts_with('s') || !part.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("unknown_session");
    }
    let mut hits: Vec<(String, bool)> = Vec::new();
    let all = shared.sessions.read().unwrap().clone(); // (not in the `for`: the list would be held until its end)
    for found in all {
        let s = found.lock().unwrap();
        if !s.purged && s.id.starts_with(part) {
            hits.push((s.id.clone(), s.stands() == State::Running));
        }
    }
    if hits.len() > 1 {
        hits.retain(|h| h.1);
    }
    match hits.as_slice() {
        [] => Err("unknown_session"),
        [one] => Ok(one.0.clone()),
        _ => Err("several_sessions"),
    }
}

pub fn resolve_explicit_named_peer(shared: &Shared, caller: &str, raw_tok: &str) -> Option<(String, String)> {
    let candidates = {
        let list = shared.sessions.read().unwrap().clone();
        let mut out = Vec::new();
        for arc in list {
            let s = arc.lock().unwrap();
            if s.purged || s.id == caller || s.stands() != State::Running || !lico_host_guard::call_limits::takes_part(s.provider) {
                continue;
            }
            if let Some(name) = s.settings.name.clone().filter(|n| !n.trim().is_empty()) {
                out.push((s.id.clone(), name));
            }
        }
        out
    };
    let check = |stem: &str| -> Option<(String, String)> {
        let low = stem.to_lowercase();
        let mut hits: Vec<(String, String)> = candidates
            .iter()
            .filter(|(_, n)| n.to_lowercase() == low)
            .cloned()
            .collect();
        if hits.len() == 1 {
            return Some(hits.remove(0));
        }
        if hits.is_empty() {
            let mut base_hits: Vec<(String, String)> = candidates
                .iter()
                .filter(|(_, n)| created_base_matches(n, &low))
                .cloned()
                .collect();
            if base_hits.len() == 1 {
                return Some(base_hits.remove(0));
            }
        }
        None
    };
    if let Some(hit) = check(raw_tok) {
        return Some(hit);
    }
    for suffix in ["에게서", "한테서", "에게", "한테", "님", "야", "아"] {
        if let Some(stem) = raw_tok.strip_suffix(suffix).filter(|s| !s.is_empty()) {
            if let Some(hit) = check(stem) {
                return Some(hit);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{world, ONE, TWO};

    #[test]
    fn resolves_agent_mentions_case_insensitively_with_korean_particles_and_quotes() {
        let w = world(&[ONE, TWO]);
        w.with(ONE, |s| {
            s.provider = "claude";
            s.text_mode = true;
            s.settings.name = Some("Pri-Lico".into());
        });
        w.with(TWO, |s| {
            s.provider = "codex";
            s.text_mode = true;
            s.settings.name = Some("Pri-Avatar".into());
        });
        let (targets, body) = parse_leading_mentions(&w.shared, Some(ONE), "@pri-avatar 오늘 서울 날씨 알려줘").unwrap();
        assert_eq!(targets, vec![TWO.to_string()]);
        assert_eq!(body, "오늘 서울 날씨 알려줘");

        let inline = find_inline_mentions(&w.shared, Some(ONE), "Pri-Lico야 이 내용을 @Pri-Avatar에게 전달해줘");
        assert_eq!(inline, vec![TWO.to_string()]);
    }

    #[test]
    fn builds_recent_context_from_durable_log_skipping_peer_turns_and_tool_noise() {
        let w = world(&[ONE, TWO]);
        w.with(ONE, |s| {
            s.provider = "claude";
            s.text_mode = true;
            s.append(b"[session started] model=claude-sonnet".to_vec());
            s.append(b">> 8\xeb\x8b\xa8\xea\xb3\x84 \xea\xb2\x80\xc2\xa0\xea\xb2\xb0\xea\xb3\xbc \xec\xa0\x95\xeb\xa6\xac".to_vec());
            s.append(b"$ git status".to_vec());
            s.append(b"> clean".to_vec());
            s.append(b"[exit 0]".to_vec());
            s.append(b"BCN:1\xea\xb3\xbc SLM-EMR \xec\x8a\xb9\xec\x9d\xb8\xec\x9d\x84 \xeb\xb0\x98\xec\x98\x81\xed\x96\x88\xec\x8a\xb5\xeb\x8b\x88\xeb\x8b\xa4.".to_vec());
            s.append(b"[turn completed]".to_vec());
            s.append(b"[peer turn started]".to_vec());
            s.append(b">> secret hidden peer turn".to_vec());
            s.append(b"hidden peer answer".to_vec());
            s.append(b"[turn completed]".to_vec());
        });
        let ctx = build_recent_context(&w.shared, ONE, 8, 16 * 1024);
        assert!(ctx.contains("User: ") && ctx.contains("Assistant: BCN:1"), "{ctx}");
        assert!(!ctx.contains("git status") && !ctx.contains("secret hidden peer turn"), "{ctx}");
    }

    #[test]
    fn resolves_created_session_base_name_without_made_by_suffix() {
        let w = world(&[ONE, TWO]);
        w.with(ONE, |s| {
            s.provider = "claude";
            s.text_mode = true;
            s.settings.name = Some("Claude-Left".into());
        });
        w.with(TWO, |s| {
            s.provider = "claude";
            s.text_mode = true;
            s.settings.name = Some("Claude-Right - made by Claude-Left".into());
        });
        assert_eq!(resolve_session_token(&w.shared, Some(ONE), "Claude-Right").as_deref(), Some(TWO));
        assert_eq!(resolve_agent_target(&w.shared, ONE, "@Claude-Right").as_deref(), Ok(TWO));
        assert_eq!(resolve_agent_target(&w.shared, ONE, "Claude-Right").as_deref(), Ok(TWO));
        assert_eq!(resolve_explicit_named_peer(&w.shared, ONE, "Claude-Right").map(|(id, _)| id).as_deref(), Some(TWO));
    }

    #[test]
    fn a_session_is_found_by_what_a_header_of_the_host_shows_of_it() {
        let near = "s1111112222222222"; // (begins as TWO does, but for the last sign of what a header shows)
        let w = world(&[ONE, TWO, near]);
        w.with(TWO, |s| s.settings.name = Some("Bee".into()));
        let shown = crate::transfer::id7(TWO);
        let ask = |to: &str| resolve_agent_target(&w.shared, ONE, to);
        assert_eq!(ask(&TWO[..8]).as_deref(), Ok(TWO));
        assert_eq!(ask(shown), Err("several_sessions"), "two that run begin so: none is guessed");
        w.with(near, |s| s.state = State::Exited);
        for to in [shown.to_string(), format!("Bee ({shown})"), format!("@Bee ({shown})"), format!("old name ({shown})")] {
            assert_eq!(ask(&to).as_deref(), Ok(TWO), "{to}: the one that runs");
        }
        assert_eq!(ask(crate::transfer::id7(ONE)).as_deref(), Ok(ONE), "the caller itself: the send says so");
        w.with(near, |s| s.purged = true);
        assert_eq!(ask(&near[..8]), Err("unknown_session"), "a deleted session is nobody");
        for to in [&TWO[..6], "s999999", "1111111", "(s)", "()", ")", "s11111/"] {
            assert_eq!(ask(to), Err("unknown_session"), "{to}");
        }
    }

    #[test]
    fn a_name_that_two_sessions_have_names_neither_and_the_answer_says_so() {
        let w = world(&[ONE, TWO, "s2222222222222222"]);
        for id in [TWO, "s2222222222222222"] {
            w.with(id, |s| s.settings.name = Some("Bee".into()));
        }
        assert_eq!(resolve_agent_target(&w.shared, ONE, "Bee"), Err("several_sessions"));
    }
}
