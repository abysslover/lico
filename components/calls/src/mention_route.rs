//! Routing of human `Origin::Person` inputs (`/rename`, leading `@Target`, inline `@Target`), split out of `mention` so `mention` stays a pure resolver below `call_room` and `folders`.

use serde_json::json;

use lico_core::core::{self, check_generation, Shared};
use lico_core::hooks::{PersonInput, PersonRoute};
use crate::mention::{build_recent_context, find_inline_mentions, parse_leading_mentions, parse_slash_rename};
use lico_core::session::{now_secs, obj, InputState, Origin, State};

/// Inspect a human `Origin::Person` input to `session`:
/// - `/rename <name>` (`--clear`): renames `session` directly without sending `/rename` to the provider.
/// - Leading `@Target <msg>`: records the prompt in `session`, bundles recent context before this prompt,
///   dispatches the `OWNER-AUTHORIZED` Call Room turn to `Target`, and returns `PersonRoute::Handled`.
/// - Inline `@Target`: connects & pre-authorizes the Call Room (`keep = true` both ways) and appends a
///   concise `[host verification: ...]` hint for `session`'s LLM (`PersonRoute::Augmented`).
pub fn route_person_input(shared: &Shared, input: &PersonInput<'_>) -> PersonRoute {
    let (session, generation, request_id, text) = (input.session, input.generation, input.request_id, input.text);
    if let Some(slash) = parse_slash_rename(text) {
        let Ok(Some(new_name)) = slash else {
            return PersonRoute::Handled(Err("bad_request"));
        };
        let Some(found) = core::find(shared, session) else {
            return PersonRoute::Handled(Err("unknown_session"));
        };
        {
            let mut s = found.lock().unwrap();
            if let Err(code) = check_generation(&s, generation) {
                return PersonRoute::Handled(Err(code));
            }
            if let Some(state) = s.input_state(request_id) {
                return PersonRoute::Handled(Ok(obj(json!({
                    "session": s.id,
                    "request_id": request_id,
                    "state": state.name(),
                    "duplicate": true,
                }))));
            }
            if s.purged {
                return PersonRoute::Handled(Err("unknown_session"));
            }
            s.record_input(request_id, text, Origin::Host, now_secs());
            let _ = s.peer_turn.turn_fifo.pop_back();
            s.advance_input(request_id, InputState::Observed);
        }
        return match crate::port::host().rename_session(shared, session, &new_name) {
            Ok(_) => PersonRoute::Handled(Ok(obj(json!({
                "session": session,
                "request_id": request_id,
                "state": "observed",
                "duplicate": false,
            })))),
            Err(code) => PersonRoute::Handled(Err(code)),
        };
    }
    if !text.contains('@') {
        return PersonRoute::Plain;
    }
    if let Some((targets, clean_body)) = parse_leading_mentions(shared, Some(session), text) {
        let Some(found) = core::find(shared, session) else {
            return PersonRoute::Handled(Err("unknown_session"));
        };
        {
            let s = found.lock().unwrap();
            if let Err(code) = check_generation(&s, generation) {
                return PersonRoute::Handled(Err(code));
            }
            if let Some(state) = s.input_state(request_id) {
                return PersonRoute::Handled(Ok(obj(json!({
                    "session": s.id,
                    "request_id": request_id,
                    "state": state.name(),
                    "duplicate": true,
                }))));
            }
            if s.state == State::Disconnected {
                return PersonRoute::Handled(Err("session_disconnected"));
            }
            if s.state == State::Exited {
                return PersonRoute::Handled(Err("session_exited"));
            }
        }
        // Read recent context BEFORE recording this `@mention` prompt so it is not duplicated in context.
        let context_bundle = build_recent_context(shared, session, 8, 16 * 1024);
        {
            let mut s = found.lock().unwrap();
            if let Err(code) = check_generation(&s, generation) {
                return PersonRoute::Handled(Err(code));
            }
            if let Some(state) = s.input_state(request_id) {
                return PersonRoute::Handled(Ok(obj(json!({
                    "session": s.id,
                    "request_id": request_id,
                    "state": state.name(),
                    "duplicate": true,
                }))));
            }
            s.record_input(request_id, text, Origin::Person, now_secs());
            let _ = s.peer_turn.turn_fifo.pop_back();
            s.advance_input(request_id, InputState::Observed);
        }
        lico_core::core::open_tab(shared, &found); // the person wrote into a tab that was dismissed: it is a tab again, the last one (M29-P20)
        match crate::call_room::dispatch_leading_mentions(shared, session, &targets, &clean_body, &context_bundle) {
            Ok(_calls) => {
                return PersonRoute::Handled(Ok(obj(json!({
                    "session": session,
                    "request_id": request_id,
                    "state": "observed",
                    "duplicate": false,
                }))));
            }
            Err(code) => return PersonRoute::Handled(Err(code)),
        }
    }

    let inline = find_inline_mentions(shared, Some(session), text);
    if inline.is_empty() {
        return PersonRoute::Plain;
    }
    let mut notes = Vec::new();
    for tid in &inline {
        if let Some((cid, title, tlabel)) = crate::call_room::connect_inline_mention(shared, session, tid, text) {
            notes.push(lico_host_guard::call_limits::mention_hint(core::find(shared, session).map_or("", |f| f.lock().unwrap().provider), &tlabel, tid, &title, &crate::call_room::call_id7(&cid)));
        }
    }
    if notes.is_empty() {
        PersonRoute::Plain
    } else {
        PersonRoute::Augmented(format!("{text}\n\n{}", notes.join("\n")))
    }
}
