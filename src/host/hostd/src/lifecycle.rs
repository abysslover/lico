//! Closing a session: its provider process ends and the session stays, disconnected, with its log, its folder and its provider
//! session, so that `session.resume` brings it back. (Deleting is `session.purge`.)

use std::sync::Arc;

use serde_json::json;

use crate::core::{check_generation, find, Reply, Shared};
use crate::session::{obj, State};

/// The steps the provider reader takes when the process ends by itself, here taken first and by the host (a close, a move into another folder): the process, its tool connection (dead at once, not when its
/// reader notices), its screen and its link end, the session is disconnected and its approvals and unanswered requests are stale. The session, its log, its folder and its conversation stay.
pub(crate) fn end_program(s: &mut crate::session::Session) {
    s.stop_process();
    crate::hooks::program_ended(&s.id);
    crate::vdisplay::stop(&s.id);
    crate::computer::real::revoke(&s.id);
    s.set_state(State::Disconnected);
    s.set_busy(false);
    s.input_tx = None;
    s.claude = None;
    s.codex = None;
    if let Some(mut link) = s.driver.take() {
        link.stop();
    }
    s.drop_program_approvals();
}

/// End the process of a session that is running. A session that is already disconnected is closed (the answer is the same, so a
/// second click or a second command does no harm); a session that cannot be resumed (its program has not
/// told its own session id yet) is refused as `no_conversation_yet`, as closing it would be deleting it.
/// In the middle of a change of its program (`session.renew`, M36-P01) it is closed too: the change sees it, starts nothing more and leaves the session closed on its earlier conversation.
pub fn session_close_opts(
    shared: &Arc<Shared>,
    session: &str,
    generation: i64,
    worktree: Option<&str>,
    force_dirty: bool,
    hide_tab: bool,
) -> Reply {
    let found = find(shared, session).ok_or("unknown_session")?;
    let (id, out_gen, repo, remove_wt) = {
        let mut s = found.lock().unwrap();
        let changes = s.going_on && !s.purged;
        if !(changes && s.went_on_from > 0 && s.went_on_from as i64 == generation) {
            check_generation(&s, Some(generation))?; // (a window that has not heard of the change means this session all the same)
        }
        if changes {
            if worktree == Some("remove") {
                return Err("busy"); // a program may be starting in that folder
            }
            s.closes = true;
            s.tab_closed |= hide_tab;
            if s.state == State::Running {
                end_program(&mut s);
            }
            crate::program::of_kind(s.provider).note(&mut s, "[session closed]");
            crate::flags::mark_dirty();
            return Ok(obj(json!({"session": s.id, "generation": s.generation})));
        }
        if (s.codex_thread.is_none() && s.driver.is_none() && lico_driver::get(s.provider).is_none()) || (hide_tab && !s.has_conversation()) {
            return Err("no_conversation_yet"); // the program has not told its session id (or a blank 0-turn tab was dismissed): a close now would be a delete
        }
        if s.state == State::Exited {
            return Err("session_exited");
        }
        if s.renewing && worktree == Some("remove") {
            return Err("busy"); // the program that is to go on is starting in that folder
        }
        let remove_wt = crate::hooks::check_removal(shared, &s, worktree, force_dirty)?;
        s.closes = s.renewing; // (a change that was asked for begins no work in a session that the person closed)
        if hide_tab && !s.tab_closed {
            s.tab_closed = true;
            crate::flags::mark_dirty();
        }
        if s.state == State::Running {
            end_program(&mut s);
            crate::program::of_kind(s.provider).note(&mut s, "[session closed]");
        }
        (s.id.clone(), s.generation, s.settings.worktree_repo.clone(), remove_wt)
    };
    if remove_wt {
        crate::hooks::remove_checked(shared, repo.as_deref(), &id);
    }
    Ok(obj(json!({"session": id, "generation": out_gen})))
}

/// After each `status` reply: what the memory guard decided (the memory guard's module is a leaf; the hub calls are made here). Closes the red idle sessions that qualify (when the owner switched the
/// auto-close on), resumes one guard-closed session when its turn has come, and warns the main agent.
pub fn guard_tick(shared: &Arc<Shared>, reply: &serde_json::Map<String, serde_json::Value>) {
    let Some(entries) = reply.get("sessions").and_then(serde_json::Value::as_array) else { return };
    let Some(state_dir) = shared.cfg.registry_dir.parent() else { return };
    let seen = lico_bots::bots::unpinned(state_dir, entries); // a pinned Bot always lives: the guard does not see it (M25-P28a)
    let step = crate::guard::step(state_dir, &seen);
    if let Some((main, text, key)) = step.warn {
        if crate::input::send(shared, &main, None, &format!("guard-{}", step.now), &text, crate::session::Origin::Host, None).is_err() {
            crate::guard::warn_failed(&key); // the episode stays open: tried again a little later
        }
    }
    for (id, generation, keep_worktree) in step.close {
        if find(shared, &id).is_some_and(|found| { let s = found.lock().unwrap(); s.going_on || s.renewing }) {
            continue; // its program is being changed for a small one: that is no session to close
        }
        if session_close_opts(shared, &id, generation, keep_worktree.then_some("keep"), false, false).is_ok() {
            let kb = entries.iter().find(|e| e["session"] == id.as_str()).map_or(0, |e| e["memory"]["rss_kb"].as_u64().or(e["memory"]["max_rss_kb"].as_u64()).unwrap_or(0));
            crate::guard::closed_ok(&id, step.now, kb / 1024);
        }
    }
    if let Some(id) = step.resume {
        // only a session the guard closed is queued; one the person took up meanwhile runs already and the host refuses
        if crate::guard::closed_by(&id) == Some("guard") {
            if let Some(found) = find(shared, &id) {
                let (generation, prov_sid) = {
                    let s = found.lock().unwrap();
                    (s.generation as i64, s.codex_thread.clone())
                };
                let res = crate::core::session_resume(shared, &id, generation);
                log_resume("session.resume", &id, prov_sid.as_deref(), false, false, Some("host:guard"), &res);
                if res.is_ok() {
                    crate::input::started(shared, &id);
                    if let Some(mb) = crate::guard::take_note(&id) {
                        let mut s = found.lock().unwrap();
                        let line = crate::guard::auto_note(mb);
                        crate::program::note_provider(&mut s, &line);
                    }
                    crate::guard::clear(&id);
                } else {
                    crate::guard::resume_failed(&id); // it stays closed and marked as closed by the guard: the person resumes it by hand
                }
            } else {
                crate::guard::clear(&id); // gone
            }
        }
    }
}

/// Formats one concise, secret-free audit line for `host.log` whenever `session.resume` or
/// `session.create` (with `resume_id`/`resume_latest`) runs. Never includes conversation text.
pub(crate) fn format_resume_audit(
    ts: u64,
    op: &str,
    session: &str,
    resume_id: Option<&str>,
    resume_latest: bool,
    via_http: bool,
    via: Option<&str>,
    result: &Reply,
) -> String {
    let (caller, trigger) = match via {
        Some(v) => match v.split_once(':') {
            Some((c, t)) => (c, t),
            None => (v, "-"),
        },
        None if via_http => ("http", "-"),
        None => ("ipc", "-"),
    };
    let outcome = match result {
        Ok(_) => "ok",
        Err(code) => code,
    };
    let out_session = result
        .as_ref()
        .ok()
        .and_then(|m| m.get("session"))
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(if session.is_empty() { "-" } else { session });
    let rid = resume_id.filter(|s| !s.is_empty()).unwrap_or("-");
    format!("lico-host: resume_audit ts={ts} op={op} session={out_session} resume_id={rid} latest={resume_latest} caller={caller} via={trigger} result={outcome}")
}

/// Writes one concise resume audit line to `host.log` (stderr).
pub(crate) fn log_resume(
    op: &str,
    session: &str,
    resume_id: Option<&str>,
    resume_latest: bool,
    via_http: bool,
    via: Option<&str>,
    result: &Reply,
) {
    eprintln!(
        "{}",
        format_resume_audit(crate::session::now_secs(), op, session, resume_id, resume_latest, via_http, via, result)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A close while the change that was asked for still opens the other program is an ordinary close, and the change is told of it; without a change nothing is left to be told.
    #[test]
    fn a_close_while_a_change_was_asked_for_is_told_to_the_change() {
        use crate::test_shared::{world, ONE, TWO};
        let w = world(&[ONE, TWO]);
        for (id, renewing) in [(ONE, true), (TWO, false)] {
            let generation = w.with(id, |s| { (s.provider, s.codex_thread, s.renewing) = ("codex", Some("c".into()), renewing); s.generation as i64 });
            if renewing {
                assert_eq!(session_close_opts(&w.shared, id, generation, Some("remove"), false, false).unwrap_err(), "busy", "a program is starting in that folder");
                assert_eq!(crate::core::session_resume(&w.shared, id, generation).unwrap_err(), "busy");
            }
            session_close_opts(&w.shared, id, generation, None, false, false).unwrap();
            w.with(id, |s| assert!(s.state == State::Disconnected && s.closes == renewing));
        }
    }

    #[test]
    fn resume_audit_line_identifies_caller_trigger_and_ids_without_secrets() {
        let ok = Ok(obj(json!({"session": "s0123456789abcdef", "generation": 2})));
        let line = format_resume_audit(1_760_000_000, "session.resume", "s0123456789abcdef", Some("c-uuid-1"), false, false, Some("gui:card"), &ok);
        assert_eq!(line, "lico-host: resume_audit ts=1760000000 op=session.resume session=s0123456789abcdef resume_id=c-uuid-1 latest=false caller=gui via=card result=ok");
        let http_line = format_resume_audit(1_760_000_001, "session.create", "", Some("c-uuid-2"), false, true, None, &Err("archived"));
        assert_eq!(http_line, "lico-host: resume_audit ts=1760000001 op=session.create session=- resume_id=c-uuid-2 latest=false caller=http via=- result=archived");
        let cli_line = format_resume_audit(1_760_000_002, "session.create", "", None, true, false, Some("cli"), &ok);
        assert_eq!(cli_line, "lico-host: resume_audit ts=1760000002 op=session.create session=s0123456789abcdef resume_id=- latest=true caller=cli via=- result=ok");
        let guard_line = format_resume_audit(1_760_000_003, "session.resume", "s1", None, false, false, Some("host:guard"), &ok);
        assert_eq!(guard_line, "lico-host: resume_audit ts=1760000003 op=session.resume session=s0123456789abcdef resume_id=- latest=false caller=host via=guard result=ok");
    }
}

