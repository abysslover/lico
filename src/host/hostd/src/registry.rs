//! The session registry: which provider sessions exist, their account binding, provider session id and
//! last known state, in one owner-only file replaced atomically. After a restart it brings every session
//! back as `disconnected` with its history; a provider process is never assumed to have survived.
//! A registry that cannot be read, or that names something that cannot be right, stops the host.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::Write;
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::Arc;

use lico_util::shape::valid_provider_session;
use crate::core::Shared;

fn read(dir: &Path) -> Result<Vec<Value>, String> {
    match std::fs::read_to_string(dir.join("sessions.json")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("cannot read sessions.json: {e}")),
        Ok(text) => {
            let value = serde_json::from_str::<Value>(&text).map_err(|e| format!("sessions.json is not valid: {e}"))?;
            value["sessions"].as_array().cloned().ok_or_else(|| "sessions.json has no list of sessions".to_string())
        }
    }
}

/// The ids the registry names, read leniently (used before anything on disk is touched).
pub fn registered_ids(dir: &Path) -> Result<HashSet<String>, String> {
    Ok(read(dir)?.iter().filter_map(|e| e["session"].as_str().map(str::to_string)).collect())
}

/// Parse and check every entry; anything that cannot be right is an error, never silently dropped.
pub fn load(dir: &Path, accounts: &crate::accounts::Accounts) -> Result<Vec<crate::kept::Entry>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for value in read(dir)? {
        let session = value["session"].as_str().unwrap_or("").to_string();
        if !crate::wire::valid_session_id(&session) || !seen.insert(session.clone()) {
            return Err(format!("sessions.json names a session id that cannot be right: {session:?}"));
        }
        let provider = value["provider"].as_str().unwrap_or("").to_string();
        if provider != "codex" && provider != "claude" && lico_driver::get(&provider).is_none() {
            return Err(format!("sessions.json names an unknown provider for {session}"));
        }
        let generation = value["generation"].as_u64().filter(|g| *g >= 1).ok_or_else(|| format!("sessions.json has no valid generation for {session}"))?;
        let mut account = value["account"].as_str().map(str::to_string);
        let mut account_removed = false;
        if let Some(id) = &account {
            match accounts.get(id) {
                Some(a) if a.provider == provider => {}
                Some(_) => return Err(format!("sessions.json binds {session} to an account of another provider")),
                None => { // removed with its sessions detached: the session stays, unbound, and says so until it is rebound
                    account = None;
                    account_removed = true;
                }
            }
        }
        let provider_session = value["provider_session"].as_str().map(str::to_string);
        if provider_session.as_ref().map_or(false, |p| p.is_empty() || p.len() > 64) {
            return Err(format!("sessions.json has an invalid provider session id for {session}"));
        }
        let settings = crate::settings_record::settings_from_record(&value, &session)?;
        let auto_title = value["auto_title"]
            .as_str()
            .and_then(crate::wire::derive_auto_title);
        let tokens = match value.get("tokens") {
            None | Some(Value::Null) => None,
            Some(v) => Some((
                v.get("input").and_then(Value::as_u64).ok_or_else(|| format!("sessions.json has invalid tokens for {session}"))?,
                v.get("output").and_then(Value::as_u64).ok_or_else(|| format!("sessions.json has invalid tokens for {session}"))?,
            )),
        };
        let tab_closed = match value.get("tab_closed") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            _ => return Err(format!("sessions.json has invalid tab_closed for {session}")),
        };
        let text_of = |v: &Value| v.as_str().map(str::to_string);
        let waiting = value["waiting"].as_array().into_iter().flatten().filter_map(|w| Some((text_of(&w[0])?, text_of(&w[1])?))).collect();
        out.push(crate::kept::Entry {
            session, provider, generation, account, credential_generation: value["credential_generation"].as_u64().unwrap_or(0),
            provider_session, state_at: value["state_at"].as_u64().unwrap_or(0),
            last_active_at: value["last_active_at"].as_u64().unwrap_or(0),
            auto_title, account_removed, settings, tokens, tab_closed, waiting,
            keeps_waiting: value["keeps_waiting"] == true,
            made_by: text_of(&value["made_by"]),
            earlier: earlier_read(&value["earlier"]),
            contexts: crate::contexts::read(&value["contexts"]),
            hops: (value["hops"][0].as_u64().map_or(0, |n| n.min(1000) as u32), value["hops"][1].as_u64().unwrap_or(0)),
            mode: if value["mode"] == "default" { "default" } else { "auto" },
        });
    }
    Ok(out)
}

/// Write the registry of every live provider session (a purged session is not in it).
pub fn save(shared: &Shared) {
    static SAVING: std::sync::Mutex<()> = std::sync::Mutex::new(()); // one writer at a time: they share the temporary file
    let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    let _ = crate::flags::take_dirty();
    let sessions: Vec<_> = shared.sessions.read().unwrap().clone();
    let entries: Vec<Value> = sessions
        .iter()
        .filter_map(|s| {
            let s = s.lock().unwrap();
            if s.provider.is_empty() || s.purged {
                return None;
            }
            let mut record = crate::session::obj(json!({
                "session": s.id, "provider": s.provider, "generation": s.generation, "account": s.account,
                "credential_generation": s.credential_generation, "provider_session": s.kept_conversation(),
                "state_at": s.state_at, "last_active_at": s.last_active_at, "mode": s.mode,
            }));
            if let Some(title) = &s.auto_title {
                record.insert("auto_title".into(), json!(title));
            }
            if let Some((inp, out)) = crate::tokens::persisted_pair(&s.id) {
                record.insert("tokens".into(), json!({"input": inp, "output": out}));
            }
            if let Some(fill) = crate::tokens::fill_json(&s.id) {
                record.insert("context".into(), fill);
            }
            if s.tab_closed {
                record.insert("tab_closed".into(), json!(true));
            }
            if !s.waiting.is_empty() {
                record.insert("waiting".into(), json!(s.waiting));
                if s.keeps_waiting || s.gone_over || (s.going_on || s.renewing && s.state == crate::session::State::Running) && !s.closes {
                    record.insert("keeps_waiting".into(), json!(true)); // (also in the middle of a change: a host that starts again finds it so)
                }
            }
            if let Some(by) = &s.made_by {
                record.insert("made_by".into(), json!(by));
            }
            if !s.earlier.is_empty() {
                record.insert("earlier".into(), earlier_written(&s.earlier));
            }
            if !s.is_uncounted() {
                record.insert("contexts".into(), crate::contexts::written(&s.contexts()));
            }
            if s.incoming_hops > 0 {
                record.insert("hops".into(), json!([s.incoming_hops, s.hops_set_at]));
            }
            record.extend(crate::settings_record::settings_record_fields(&s.settings));
            Some(Value::Object(record))
        })
        .collect();
    let dir = &shared.cfg.registry_dir;
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
    let temporary = dir.join(format!(".sessions.{}.tmp", std::process::id()));
    let written = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary).and_then(|mut out| {
        out.write_all(json!({"sessions": entries}).to_string().as_bytes())?;
        out.sync_all()
    });
    if written.and_then(|_| std::fs::rename(&temporary, dir.join("sessions.json"))).is_err() {
        crate::flags::mark_dirty(); // try again at the next tick rather than forget a session
    }
}

/// Bring the registered sessions back after a restart, as `disconnected`.
pub fn recover(shared: &Arc<Shared>) -> Result<usize, String> {
    let entries = {
        let accounts = crate::accounts::of(shared).lock().unwrap();
        load(&shared.cfg.registry_dir, &accounts)?
    };
    for value in read(&shared.cfg.registry_dir)? {
        let said = |key: &str| value["context"][key].as_u64().unwrap_or(0);
        crate::tokens::observe_fill(value["session"].as_str().unwrap_or(""), said("used"), said("size"));
        crate::tokens::observe_compacts_at(value["session"].as_str().unwrap_or(""), value["context"]["compacts_at"].as_u64()); // how full each conversation was (M31-P07f); a record without it says nothing
    }
    let count = entries.len();
    for entry in entries {
        if let Some((inp, out)) = entry.tokens {
            crate::tokens::restore(&entry.session, inp, out);
        }
        let (mut session, report) = crate::session::Session::recovered(&entry, &shared.cfg.log_dir, shared.cfg.retain, shared.cfg.window);
        if entry.account_removed {
            session.account_issue = Some("account_removed".to_string());
        }
        crate::hooks::recovered(&mut session, report.torn_bytes == 0 && report.segments_set_aside == 0); // a conversation kept on another computer says where it is (M30-P01)
        if report.torn_bytes > 0 || report.segments_set_aside > 0 {
            session.append(format!("[log recovered: {} byte(s) of a damaged tail and {} segment(s) set aside]", report.torn_bytes, report.segments_set_aside).into_bytes());
        }
        shared.sessions.write().unwrap().push(Arc::new(std::sync::Mutex::new(session)));
    }
    Ok(count)
}

/// What the registry says of a session; an entry that cannot be right is left out (the session is right without it).
pub(crate) fn earlier_read(value: &Value) -> Vec<crate::kept::Earlier> {
    let one = |v: &Value| {
        let (provider, conversation) = (v["provider"].as_str()?, v["conversation"].as_str()?);
        (!provider.is_empty() && provider.len() <= 32 && valid_provider_session(conversation)).then(|| crate::kept::Earlier { provider: provider.into(), account: v["account"].as_str().map(str::to_string), conversation: conversation.into() })
    };
    value.as_array().into_iter().flatten().filter_map(one).take(crate::kept::MOST_EARLIER).collect()
}

fn earlier_written(all: &[crate::kept::Earlier]) -> Value {
    all.iter().map(|e| json!({"provider": e.provider, "account": e.account, "conversation": e.conversation})).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handoff::mode_of;

    /// A real start makes the folder at 0700 first (host.rs), so the save is the only maker of it here; this is what keeps its own `create` from being a wide folder if it is ever the first.
    #[test]
    fn the_registry_folder_and_file_are_private_when_the_save_makes_the_folder() {
        let world = crate::test_shared::world(&[]);
        let dir = world.shared.cfg.registry_dir.clone();
        assert!(!dir.exists());
        save(&world.shared);
        assert_eq!(mode_of(&dir), 0o700);
        assert_eq!(mode_of(&dir.join("sessions.json")), 0o600);
    }

    /// What waits is said to be kept while a program is changed and after a change with no program, and by nothing else: a host that ends in that moment and starts again has it for the next start (M36-P01).
    #[test]
    fn what_waits_for_a_change_of_the_program_is_kept_for_a_host_that_starts_again() {
        use crate::test_shared::{ONE, THREE, TWO};
        let world = crate::test_shared::world(&[ONE, TWO, THREE]);
        for id in [ONE, TWO, THREE] {
            world.with(id, |s| {
                (s.provider, s.codex_thread, s.going_on) = ("codex", Some(format!("conversation-{id}")), id != TWO);
                s.closes = id == THREE;
                s.wait("r1", "written meanwhile".into());
            });
        }
        save(&world.shared);
        let accounts = crate::accounts::Accounts::load(&world.shared.cfg.accounts_dir).unwrap();
        let found = load(&world.shared.cfg.registry_dir, &accounts).unwrap();
        let kept: Vec<(&str, bool, usize)> = found.iter().map(|e| (e.session.as_str(), e.keeps_waiting, e.waiting.len())).collect();
        assert_eq!(kept, [(ONE, true, 1), (TWO, false, 1), (THREE, false, 1)]);
        // and what went over to the program that runs, until it has taken it up (M36-P02)
        world.with(TWO, |s| s.gone_over = true);
        save(&world.shared);
        let found = load(&world.shared.cfg.registry_dir, &accounts).unwrap();
        assert!(found.iter().any(|e| e.session == TWO && e.keeps_waiting));
    }

    /// A new conversation that was not told its words is nothing to go on in: a host that ends then finds the session in the one before it, also when no number of a new one was there yet (M36-P01).
    #[test]
    fn a_host_that_ends_in_the_middle_of_a_change_finds_the_session_in_its_earlier_conversation() {
        use crate::test_shared::{ONE, THREE, TWO};
        let world = crate::test_shared::world(&[ONE, TWO, THREE]);
        for id in [ONE, TWO, THREE] {
            world.with(id, |s| {
                (s.provider, s.codex_thread, s.going_on) = ("codex", Some(format!("before-{id}")), true);
                let earlier = s.codex_thread.take();
                s.went_on(earlier);
                if id != ONE { s.codex_thread = Some(format!("new-{id}")); }
                if id != THREE { s.told = Some(("c-1".into(), "the hand-over".into())); }
            });
        }
        save(&world.shared);
        let accounts = crate::accounts::Accounts::load(&world.shared.cfg.accounts_dir).unwrap();
        let found: Vec<_> = load(&world.shared.cfg.registry_dir, &accounts).unwrap().iter().map(|entry| crate::session::Session::recovered(entry, &world.shared.cfg.log_dir, 100, 100).0).collect();
        let held: Vec<_> = found.iter().map(|s| (s.codex_thread.clone().unwrap(), s.earlier.len())).collect();
        assert_eq!(held, [(format!("before-{ONE}"), 0), (format!("before-{TWO}"), 0), (format!("new-{THREE}"), 1)], "the last one was told its words");
    }
}
