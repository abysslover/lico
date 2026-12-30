//! Host protocol operations (`call.list`, `call.get`, `call.start`, `call.say`, `call.hangup`,
//! `call.close`) and unit tests for persistent Call Rooms (`M08-P01`).

use serde_json::{json, Map, Value};

use lico_core::core::{self, Reply, Shared};
use lico_core::session::{obj, Origin, State};
use crate::transfer;

use super::{
    append_call_summary_card, ensure_loaded_and_sync, ensure_pair_room, format_call_envelope,
    format_transcript_snippet, grant_bidirectional_keep, save_inner, session_meta, settle_call_idle,
    CallRoom,
};

pub fn status_json(shared: &Shared) -> Value {
    let mut guard = crate::call_room::of(shared).inner.lock().unwrap();
    ensure_loaded_and_sync(shared, &mut guard);
    let mut list: Vec<&CallRoom> = guard.rooms.iter().filter(|r| !r.closed).collect();
    list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Value::Array(list.into_iter().map(CallRoom::summary_json).collect())
}

pub fn op_list(shared: &Shared, include_closed: bool) -> Reply {
    let mut guard = crate::call_room::of(shared).inner.lock().unwrap();
    ensure_loaded_and_sync(shared, &mut guard);
    let mut list: Vec<&CallRoom> = guard.rooms.iter().filter(|r| include_closed || !r.closed).collect();
    list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(obj(json!({"calls": list.into_iter().map(CallRoom::summary_json).collect::<Vec<_>>()})))
}

pub fn op_get(shared: &Shared, call_id: &str) -> Reply {
    let mut guard = crate::call_room::of(shared).inner.lock().unwrap();
    ensure_loaded_and_sync(shared, &mut guard);
    let room = guard
        .rooms
        .iter()
        .find(|r| r.call_id == call_id || (call_id.len() >= 5 && r.call_id.starts_with(call_id)))
        .ok_or("unknown_call")?;
    Ok(obj(json!({"call": room.detail_json()})))
}

pub fn op_start(shared: &Shared, from: &str, to: &str, text_opt: Option<&str>) -> Reply {
    if from == to {
        return Err("bad_request");
    }
    let (from_label, _, _, _) = session_meta(shared, from).ok_or("unknown_session")?;
    let (to_label, _, to_state, _) = session_meta(shared, to).ok_or("unknown_session")?;
    if let Some(t) = text_opt {
        if t.trim().is_empty() || lico_core::wire::shows_nothing(t) {
            return Err("bad_request");
        }
        match to_state {
            State::Disconnected => return Err("session_disconnected"),
            State::Exited => return Err("session_exited"),
            State::Running => {}
        }
    }
    grant_bidirectional_keep(shared, from, to);
    let context_bundle = if text_opt.is_some() {
        crate::mention::build_recent_context(shared, from, 8, 16 * 1024)
    } else {
        String::new()
    };
    let (call_id, title, snippet, detail_without_text) = {
        let mut guard = crate::call_room::of(shared).inner.lock().unwrap();
        let idx = ensure_pair_room(shared, &mut guard, from, to, true)?;
        let room = &mut guard.rooms[idx];
        room.owner_authorized = true;
        room.paused = false;
        room.closed = false;
        if let Some(msg) = text_opt {
            room.active = true;
            room.round = 1;
            room.push_entry("owner", &format!("Owner (via {from_label})"), "owner", "owner", 1, msg);
        }
        let snip = format_transcript_snippet(&room.entries, usize::from(text_opt.is_some()));
        let cid = room.call_id.clone();
        let ttl = room.title();
        let det = room.detail_json();
        let snapshot = guard.rooms.clone();
        drop(guard);
        save_inner(&shared.cfg.registry_dir, &snapshot);
        (cid, ttl, snip, det)
    };
    if let Some(msg) = text_opt {
        let envelope = format_call_envelope(&title, &call_id, &from_label, from, 1, &context_bundle, &snippet, msg);
        if let Some(found_to) = core::find(shared, to) {
            found_to.lock().unwrap().peer_turn.begin_call(from, Some(call_id.clone()), 1);
        }
        let req_id = format!("cs-{}", lico_util::random::random_hex(8));
        if let Err(code) = crate::input::send(shared, to, None, &req_id, &envelope, Origin::Session(1), None) {
            if let Some(found_to) = core::find(shared, to) {
                found_to.lock().unwrap().peer_turn.rollback_failed_send(from);
            }
            settle_call_idle(shared, &call_id);
            return Err(code);
        }
        append_call_summary_card(
            shared,
            from,
            &title,
            &call_id,
            &format!("-> '{to_label}' ({}) | round 1", transfer::id7(to)),
        );
        return op_get(shared, &call_id);
    }
    Ok(obj(json!({"call": detail_without_text})))
}

pub fn op_say(shared: &Shared, call_id: &str, text: &str, explicit_to: Option<&str>) -> Reply {
    if text.trim().is_empty() || lico_core::wire::shows_nothing(text) {
        return Err("bad_request");
    }
    let (resolved_cid, sa, la, sb, lb) = {
        let mut guard = crate::call_room::of(shared).inner.lock().unwrap();
        ensure_loaded_and_sync(shared, &mut guard);
        let room = guard
            .rooms
            .iter()
            .find(|r| r.call_id == call_id || (call_id.len() >= 5 && r.call_id.starts_with(call_id)))
            .ok_or("unknown_call")?;
        (
            room.call_id.clone(),
            room.session_a.clone(),
            room.label_a.clone(),
            room.session_b.clone(),
            room.label_b.clone(),
        )
    };
    let targets: Vec<String> = if let Some(to) = explicit_to {
        if to != sa && to != sb {
            return Err("bad_request");
        }
        vec![to.to_string()]
    } else {
        crate::mention::resolve_call_room_targets(shared, &sa, &la, &sb, &lb, text)
    };
    for t in &targets {
        let (_, _, st, _) = session_meta(shared, t).ok_or("unknown_session")?;
        match st {
            State::Disconnected => return Err("session_disconnected"),
            State::Exited => return Err("session_exited"),
            State::Running => {}
        }
    }
    grant_bidirectional_keep(shared, &sa, &sb);
    let (title, snippet) = {
        let mut guard = crate::call_room::of(shared).inner.lock().unwrap();
        let room = guard.rooms.iter_mut().find(|r| r.call_id == resolved_cid).ok_or("unknown_call")?;
        room.owner_authorized = true;
        room.closed = false;
        room.paused = false;
        room.active = true;
        room.round = 1;
        room.push_entry("owner", "Owner", "owner", "owner", 1, text);
        let snip = format_transcript_snippet(&room.entries, 1);
        let ttl = room.title();
        let snapshot = guard.rooms.clone();
        drop(guard);
        save_inner(&shared.cfg.registry_dir, &snapshot);
        (ttl, snip)
    };
    for target in &targets {
        let partner = if target == &sa { &sb } else { &sa };
        let partner_running = session_meta(shared, partner).is_some_and(|m| m.2 == State::Running);
        let reply_caller = if targets.len() == 1 && partner_running { partner.as_str() } else { "owner" };
        let ctx = if reply_caller != "owner" {
            crate::mention::build_recent_context(shared, partner, 4, 8 * 1024)
        } else {
            String::new()
        };
        let envelope = format_call_envelope(
            &title,
            &resolved_cid,
            "Owner",
            &resolved_cid,
            1,
            &ctx,
            &snippet,
            text,
        );
        if let Some(found_t) = core::find(shared, target) {
            found_t.lock().unwrap().peer_turn.begin_call(reply_caller, Some(resolved_cid.clone()), 1);
        }
        let req_id = format!("cy-{}", lico_util::random::random_hex(8));
        if let Err(code) = crate::input::send(shared, target, None, &req_id, &envelope, Origin::Session(1), None) {
            if let Some(found_t) = core::find(shared, target) {
                found_t.lock().unwrap().peer_turn.rollback_failed_send(reply_caller);
            }
            settle_call_idle(shared, &resolved_cid);
            return Err(code);
        }
    }
    let detail = op_get(shared, &resolved_cid)?;
    Ok(obj(json!({"call": detail["call"], "dispatched": targets})))
}

pub fn op_hangup(shared: &Shared, call_id: &str) -> Reply {
    let summary = {
        let mut guard = crate::call_room::of(shared).inner.lock().unwrap();
        ensure_loaded_and_sync(shared, &mut guard);
        let room = guard
            .rooms
            .iter_mut()
            .find(|r| r.call_id == call_id || (call_id.len() >= 5 && r.call_id.starts_with(call_id)))
            .ok_or("unknown_call")?;
        room.paused = true;
        room.active = false;
        room.push_entry("host", "Lico", "host", "system", room.round, "[call hung up / paused by owner]");
        let (call, pair, out) = (room.call_id.clone(), [room.session_a.clone(), room.session_b.clone()], room.summary_json());
        // while the rooms are held, so that no message is written between the two halves of a hang-up
        for found in pair.iter().filter_map(|sid| core::find(shared, sid)) {
            found.lock().unwrap().peer_turn.hang_up(&call);
        }
        let snapshot = guard.rooms.clone();
        drop(guard);
        save_inner(&shared.cfg.registry_dir, &snapshot);
        out
    };
    Ok(obj(json!({"call": summary})))
}

pub fn op_close(shared: &Shared, call_id: &str) -> Reply {
    let (resolved_cid, sa, sb) = {
        let mut guard = crate::call_room::of(shared).inner.lock().unwrap();
        ensure_loaded_and_sync(shared, &mut guard);
        let room = guard
            .rooms
            .iter_mut()
            .find(|r| r.call_id == call_id || (call_id.len() >= 5 && r.call_id.starts_with(call_id)))
            .ok_or("unknown_call")?;
        room.paused = true;
        room.active = false;
        room.closed = true;
        let out = (room.call_id.clone(), room.session_a.clone(), room.session_b.clone());
        let snapshot = guard.rooms.clone();
        drop(guard);
        save_inner(&shared.cfg.registry_dir, &snapshot);
        out
    };
    for sid in [&sa, &sb] {
        if let Some(found) = core::find(shared, sid) {
            found.lock().unwrap().peer_turn.hang_up(&resolved_cid);
        }
    }
    Ok(obj(json!({"call_id": resolved_cid, "closed": true})))
}

pub fn strip_call_done(text: &str) -> (String, bool) {
    const MARKER: &str = "[call done]";
    let mut found = false;
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + MARKER.len() <= bytes.len()
            && bytes[i..i + MARKER.len()].eq_ignore_ascii_case(MARKER.as_bytes())
        {
            found = true;
            i += MARKER.len();
            continue;
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    let trimmed_end = out.trim_end_matches([' ', '\t']);
    for plen in (6..MARKER.len()).rev() {
        let prefix = &MARKER.as_bytes()[..plen];
        if trimmed_end.len() >= plen
            && trimmed_end.as_bytes()[trimmed_end.len() - plen..].eq_ignore_ascii_case(prefix)
        {
            found = true;
            out.truncate(trimmed_end.len() - plen);
            break;
        }
    }
    if !found {
        return (text.to_string(), false);
    }
    let mut lines: Vec<&str> = out.split('\n').map(|l| l.trim_end_matches([' ', '\t'])).collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    (lines.join("\n"), true)
}

pub fn strip_call_done_display_line(line: &str) -> Option<String> {
    if let Some(rest) = line.strip_prefix(">> ") {
        let (cleaned, found) = strip_call_done(rest);
        if !found {
            return Some(line.to_string());
        }
        return if cleaned.trim().is_empty() { None } else { Some(format!(">> {cleaned}")) };
    }
    let (cleaned, found) = strip_call_done(line);
    if !found {
        return Some(line.to_string());
    }
    if cleaned.trim().is_empty() { None } else { Some(cleaned) }
}

pub fn dispatch_op(shared: &Shared, op: &str, request: &Map<String, Value>) -> Reply {
    match op {
        "call.list" => op_list(shared, request.get("include_closed").and_then(Value::as_bool).unwrap_or(false)),
        "call.get" => op_get(shared, lico_core::wire::text(request, "call")),
        "call.start" => op_start(
            shared,
            lico_core::wire::text(request, "from"),
            lico_core::wire::text(request, "to"),
            request.get("text").and_then(Value::as_str),
        ),
        "call.say" => op_say(
            shared,
            lico_core::wire::text(request, "call"),
            lico_core::wire::text(request, "text"),
            request.get("to").and_then(Value::as_str),
        ),
        "call.hangup" => op_hangup(shared, lico_core::wire::text(request, "call")),
        "call.close" => op_close(shared, lico_core::wire::text(request, "call")),
        _ => Err("unknown_op"),
    }
}

#[cfg(test)]
#[path = "../../../../tests/components/calls/unit/call_room/ops__tests.rs"]
mod tests;
