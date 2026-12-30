//! Administrator account, session, and capability control operations (`M03-P01`, `M03-P04`):
//! - `account.rename`: rename an existing account's label atomically without touching credentials or homes.
//! - `session.mode`: switch a provider session's permission mode (`"auto"` <-> `"default"`) safely with
//!   generation checking. Codex applies `s.mode` per turn immediately; an idle running Claude session
//!   restarts cleanly with `--permission-mode` (and `--resume` when a conversation id exists) while busy
//!   or pending-approval turns refuse with `"busy"`.
//! - `capabilities`: canonical machine-readable inventory of protocol version, build identity, operations,
//!   socket-only operations, loopback HTTP routes, MCP agent tools, and host/window limits.

use lico_os::Bare as _;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::core::{check_generation, find, session_purge, start_provider, state_name, Reply, Shared};
use crate::host_settings::{update_settings, Patch};
use crate::session::{obj, Session, State};

/// Operations bound to a stateful Unix-socket subscriber or local file attachment slot; `POST /v1` over HTTP refuses them with `bad_request`.
pub const SOCKET_ONLY_OPS: &[&str] = &[
    "host.renew", // it names a program that the host becomes (M31-P12)
    "subscribe",
    "unsubscribe",
    "view.attach",
    "clipboard.write",
    "clipboard.done",
    "picture.slot",
    "files.place", // it reads files of the person and copies them to another computer (M29-P15)
    "account.keys", // it reads the names of the entries of the keyring (M33-P28)
    "account.keys.set",
    "account.keys.entries",
    "account.keys.verify",
    "address.open", // it brings a page up on the person's screen (M33-P27)
    "session.focus", // it switches the active session tab in a running window (socket-only)
    "transfer.broadcast", // requires Unix-socket SO_PEERCRED caller identity so agent sessions cannot bypass human approval (M33-P74)
    "fleet.pause", // user-approved fleet control requires Unix-socket SO_PEERCRED caller identity (M33-P75)
    "fleet.renew",
    "fleet.continue_stopped",
    "fleet.status",
    "fleet.cancel",
    // a terminal is a shell that runs as the person: the socket (owner-only) opens one, `POST /v1` does not (M23-P02)
    "terminal.open",
    "terminal.list",
    "terminal.close",
    "terminal.input",
    "terminal.resize",
    "terminal.watch",
    "terminal.text",
    // what a board holds is private to the person: the socket (owner-only) reads and writes it, `POST /v1` does not (M27-P01)
    "project.show",
    "project.move",
    "project.migrate",
    "session.move",
    "board.show",
    "board.cards",
    "board.card.get",
    "board.card.put",
    "board.card.withdraw",
    "board.note.get",
    "board.note.put",
    "board.search",
    "board.check",
    "board.aside",
    "board.purge",
    // the person's side of the decision cards (M27-P02)
    "decision.list",
    "decision.get",
    "decision.answer",
    "decision.change",
    "decision.auto",
    "reports.read",
    // generic owner-configured sandbox runner (M29-P03)
    "sandbox.profiles",
    "sandbox.list",
    "sandbox.new",
    "sandbox.put",
    "sandbox.run",
    "sandbox.inspect",
    "sandbox.pull",
    "sandbox.clean",
    "sandbox.tui_cmd",
    // on-demand user-space provider CLI installer (M34-P09)
    "provider.install",
    "provider.install.status",
    "provider.install.cancel",
];

/// Loopback HTTP routes served by `src/host/hostd/src/http.rs`.
pub const HTTP_ROUTES: &[&str] = &[
    "POST /v1",
    "GET /v1/capabilities",
    "GET /v1/status",
    "GET /v1/resources",
    "GET /v1/settings",
    "POST /v1/settings",
    "GET /v1/accounts",
    "POST /v1/accounts",
    "POST /v1/accounts/<id>/rename",
    "GET /v1/sessions",
    "POST /v1/sessions",
    "GET /v1/sessions/chats",
    "GET /v1/sessions/<id>",
    "GET /v1/sessions/<id>/snapshot",
    "GET /v1/sessions/<id>/events",
    "GET /v1/sessions/<id>/history",
    "POST /v1/sessions/<id>/input",
    "POST /v1/sessions/<id>/mode",
    "POST /v1/sessions/<id>/rebind",
    "GET /v1/search",
    "GET /v1/files",
    "GET /v1/files/read",
    "GET /v1/ssh/hosts",
    "POST /v1/ssh/check",
    "POST /v1/llm/discover",
    "POST /v1/approvals/<id>/response",
    "GET /v1/calls",
    "POST /v1/calls",
    "GET /v1/calls/<id>",
    "POST /v1/calls/<id>/say",
    "POST /v1/calls/<id>/hangup",
    "POST /v1/calls/<id>/close",
    "POST /v1/views",
    "DELETE /v1/views/<view>",
];

/// Validates workspace paths against the host's folder rules (`folders::remember_cwd`) before writing `settings.json`.
pub fn apply_settings(shared: &Shared, patch: Patch<'_>) -> Reply {
    if patch.agent_panes == Some(false) || patch.agent_panes_pause == Some(true) {
        crate::pane::of(shared).clear(); // the stop is the person's: what agents did before it is forgotten, and no cue comes back when the control is switched on again
    }
    if patch.last_session.is_some() {
        clear_focus_target(shared); // user/window changed active session; keep focus_seq monotonic without re-triggering old target
    }
    if let Some(raw) = patch.last_cwd {
        if !raw.is_empty() {
            let canon = crate::folders::remember_cwd(shared, raw)?;
            return update_settings(&shared.cfg.handoff_dir, Patch { last_cwd: Some(&canon), ..patch });
        }
    }
    update_settings(&shared.cfg.handoff_dir, patch)
}

/// Per-host live UI focus state (`seq` is monotonic across clears; keyed by `registry_dir` so parallel tests stay isolated).
static FOCUS: std::sync::OnceLock<Mutex<std::collections::HashMap<std::path::PathBuf, (u64, Option<String>)>>> = std::sync::OnceLock::new();

fn focus_map() -> &'static Mutex<std::collections::HashMap<std::path::PathBuf, (u64, Option<String>)>> {
    FOCUS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn clear_focus_target(shared: &Shared) {
    if let Some(entry) = focus_map().lock().unwrap().get_mut(&shared.cfg.registry_dir) {
        entry.1 = None;
    }
}

/// Socket-only live tab focus (`session.focus`): ensures the tab is open, updates `last_session`, and bumps `focus.seq` so running GUI windows switch to it.
pub fn session_focus(shared: &Arc<Shared>, session: &str) -> Reply {
    let found = find(shared, session).ok_or("unknown_session")?;
    let (id, was_closed) = {
        let s = found.lock().unwrap();
        if s.purged {
            return Err("unknown_session");
        }
        (s.id.clone(), s.tab_closed)
    };
    if was_closed {
        crate::core::open_tab(shared, &found);
    }
    let _ = update_settings(&shared.cfg.handoff_dir, Patch { last_view: Some("session"), last_session: Some(&id), ..Patch::default() });
    let seq = {
        let mut map = focus_map().lock().unwrap();
        let entry = map.entry(shared.cfg.registry_dir.clone()).or_insert((0, None));
        entry.0 += 1;
        entry.1 = Some(id.clone());
        entry.0
    };
    Ok(obj(json!({"session": id, "seq": seq})))
}

/// Latest live focus target for `status` replies (omitted when none is active or the target was deleted).
pub fn current_focus(shared: &Shared) -> Option<Value> {
    let (seq, session) = {
        let map = focus_map().lock().unwrap();
        let (seq, target) = map.get(&shared.cfg.registry_dir)?;
        (*seq, target.clone()?)
    };
    let alive = find(shared, &session).is_some_and(|f| !f.lock().unwrap().purged);
    if !alive {
        return None;
    }
    Some(json!({"seq": seq, "session": session}))
}

pub fn capabilities(shared: &Shared) -> Reply {
    let mcp_tools: Vec<&'static str> = crate::mcp::TOOLS.iter().map(|t| t.name).collect();
    Ok(obj(json!({
        "protocol": 1,
        "version": env!("CARGO_PKG_VERSION"),
        "commit": env!("LICO_BUILT_COMMIT"),
        "build": crate::core::build_id(),
        "ops": crate::core::OPS,
        "socket_only_ops": SOCKET_ONLY_OPS,
        "http_routes": HTTP_ROUTES,
        "mcp_tools": mcp_tools,
        "limits": {
            "max_request": crate::core::MAX_REQUEST,
            "max_input_text": crate::wire::MAX_INPUT_TEXT,
            "max_sessions": shared.cfg.max_sessions,
            "retain": shared.cfg.retain,
            "font_px_min": crate::host_settings::MIN_FONT_PX,
            "font_px_max": crate::host_settings::MAX_FONT_PX,
        },
    })))
}

pub fn account_create_with(shared: &Shared, provider: &str, label: &str, ssh_host: Option<&str>) -> Reply {
    let account = crate::accounts::of(shared).lock().unwrap().create_with(provider, label, ssh_host)?;
    if account.provider == "agy" && account.ssh_host.is_none() {
        crate::account_keys::sync_agy_chrome_all(shared);
    }
    Ok(obj(json!({
        "account": account.id,
        "provider": account.provider,
        "label": account.label,
        "ssh_host": account.ssh_host,
    })))
}

pub fn account_rename(shared: &Shared, account: &str, label: &str) -> Reply {
    if !crate::wire::valid_label(&json!(label)) {
        return Err("bad_request");
    }
    let updated = crate::accounts::of(shared).lock().unwrap().rename(account, label)?;
    Ok(obj(json!({"account": updated.id, "provider": updated.provider, "label": updated.label, "ssh_host": updated.ssh_host})))
}

pub fn session_mode(shared: &Arc<Shared>, session: &str, generation: i64, mode: &str) -> Reply {
    let next_mode: &'static str = match mode {
        "auto" => "auto",
        "default" => "default",
        _ => return Err("bad_request"),
    };
    let found = find(shared, session).ok_or("unknown_session")?;
    let (id, provider, was_running, prev_mode, changed) = {
        let mut s = found.lock().unwrap();
        check_generation(&s, Some(generation))?;
        if s.provider.is_empty() {
            return Err("bad_request");
        }
        if s.state == State::Exited {
            return Err("session_exited");
        }
        if s.going_on || s.renewing {
            return Err("busy"); // the new program was started with the mode of before, and the person would believe another one (M36-P01)
        }
        crate::held::refuse_if_held(s.provider, s.codex_thread.as_deref())?; // another process drives this conversation (M25-P30)
        if s.state == State::Running && (s.busy || !s.approvals.is_empty()) {
            return Err("busy");
        }
        if s.mode == next_mode {
            return Ok(obj(json!({"session": s.id, "generation": s.generation, "mode": s.mode})));
        }
        let prev_mode = s.mode;
        let was_running = s.state == State::Running;
        if s.provider == "claude" && was_running {
            s.stop_process();
            crate::hooks::program_ended(&s.id);
            s.set_state(State::Disconnected);
            s.set_busy(false);
            s.input_tx = None;
            s.claude = None;
            s.drop_program_approvals();
            s.mode = next_mode;
            s.generation += 1;
        } else {
            s.mode = next_mode;
            let note = format!("[permission mode: {next_mode}]");
            crate::program::of_kind(s.provider).note(&mut s, &note);
        }
        (s.id.clone(), s.provider, was_running, prev_mode, true)
    };
    if changed && provider == "claude" && was_running {
        if let Err(code) = crate::program::of_kind("claude").restart_after_change(&crate::program::handle(shared), &found) {
            let mut s = found.lock().unwrap();
            s.generation -= 1;
            s.mode = prev_mode;
            s.set_state(State::Disconnected);
            return Err(code);
        }
        let mut s = found.lock().unwrap();
        crate::program::of_kind("claude").note(&mut s, &format!("[permission mode: {next_mode}]"));
    }
    crate::registry::save(shared);
    let out_gen = found.lock().unwrap().generation;
    Ok(obj(json!({"session": id, "generation": out_gen, "mode": next_mode})))
}

// ---------------------------------------------------------------- accounts and rebinding (moved out of `core` by M28-P07e: the kernel names no account)

pub fn account_list(shared: &Arc<Shared>) -> Reply {
    let mut entries = crate::accounts::of(shared).lock().unwrap().entries();
    let sessions: Vec<Arc<Mutex<Session>>> = shared.sessions.read().unwrap().clone();
    for entry in entries.iter_mut() {
        let id = entry["account"].as_str().unwrap_or("").to_string();
        let mut affected: Vec<(String, String)> = Vec::new();
        for session in &sessions {
            let s = session.lock().unwrap();
            if s.account.as_deref() == Some(id.as_str()) {
                if let Some(issue) = &s.account_issue {
                    affected.push((s.id.clone(), issue.clone()));
                }
            }
        }
        if let Some((_, issue)) = affected.first() {
            entry["issue"] = json!(issue);
            entry["issue_sessions"] = json!(affected.iter().map(|(s, _)| s.clone()).collect::<Vec<_>>());
        }
        entry["usage"] = crate::quota::usage_json(&id); // null until provider rate-limit telemetry is observed
        crate::hooks::account_entry(shared, &id, entry);
    }
    let mut reply = obj(json!({"accounts": entries}));
    crate::hooks::account_reply(shared, &mut reply);
    Ok(reply)
}

fn sessions_of(shared: &Shared, account: &str) -> Vec<Arc<Mutex<Session>>> {
    let all: Vec<Arc<Mutex<Session>>> = shared.sessions.read().unwrap().clone();
    all.into_iter().filter(|s| s.lock().unwrap().account.as_deref() == Some(account)).collect()
}

/// The sessions bound to an account, named before anything is removed.
pub fn account_affected(shared: &Shared, account: &str) -> Reply {
    crate::accounts::of(shared).lock().unwrap().get(account).ok_or("unknown_account")?;
    let entries: Vec<Value> = sessions_of(shared, account).iter().map(|s| {
        let s = s.lock().unwrap();
        json!({"session": s.id, "state": state_name(&s)})
    }).collect();
    Ok(obj(json!({"account": account, "sessions": entries})))
}

/// Remove an account. `detach` leaves its sessions running (their histories and work stay, and the account's
/// home is kept for them); `end` purges them first. Removing the local record and the key is one outcome;
/// revoking the login at the provider is another and is not performed here.
pub fn account_remove(shared: &Arc<Shared>, account: &str, sessions: &str) -> Reply {
    let (reference, home_exists) = {
        let accounts = crate::accounts::of(shared).lock().unwrap();
        accounts.get(account).ok_or("unknown_account")?;
        (accounts.credential_ref(account), accounts.homes(account).is_some())
    };
    // nothing is removed if the credential store cannot be reached: its state is checked before anything changes
    if reference.is_some() && !credential_command(shared, &["status"]) {
        return Err("credential_store_unavailable");
    }
    let _ = crate::login::cancel(shared, account); // a sign-in in progress ends with the account
    let affected: Vec<(String, u64)> = sessions_of(shared, account).iter().map(|s| {
        let s = s.lock().unwrap();
        (s.id.clone(), s.generation)
    }).collect();
    if sessions == "end" {
        for (id, generation) in &affected {
            let _ = session_purge(shared, id, *generation as i64);
        }
        // a session that resumed, or was created, meanwhile is still bound: the account stays rather than lose its home under it
        if !sessions_of(shared, account).is_empty() {
            return Err("busy");
        }
    }
    let mut credential = "none";
    if let Some(reference) = &reference {
        if !credential_command(shared, &["remove", "--ref", reference]) {
            return Err("credential_store_unavailable");
        }
        credential = "removed";
    }
    let keep_home = sessions == "detach" && !sessions_of(shared, account).is_empty();
    crate::accounts::of(shared).lock().unwrap().remove(account, keep_home)?;
    crate::account_keys::changed(shared, account); // its door to the keyring closes with it
    Ok(obj(json!({
        "account": account, "metadata_removed": true, "credential": credential, "remote_revocation": "not_performed",
        "home": if !home_exists { "none" } else if keep_home { "kept" } else { "removed" },
        "affected": affected.iter().map(|(s, _)| s.clone()).collect::<Vec<_>>(),
    })))
}

/// Run the credential command (the keyring's bus is passed on); true when it succeeded.
fn credential_command(shared: &Shared, args: &[&str]) -> bool {
    let mut command = Command::new(&shared.cfg.cred_bin);
    command.args(&shared.cfg.cred_args).arg("--data-dir").arg(&shared.cfg.cred_dir).args(args).env_bare().stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    for key in ["PATH", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.status().map_or(false, |status| status.success())
}

/// Attach a credential of the store to an account: it must exist, belong to this account and its provider.
pub fn account_credential(shared: &Shared, account: &str, reference: &str) -> Reply {
    let provider = crate::accounts::of(shared).lock().unwrap().get(account).ok_or("unknown_account")?.provider.clone();
    let known = crate::creds::find(&shared.cfg.cred_dir, reference).ok().flatten();
    match known {
        Some(entry) if entry["account"] == account && entry["provider"] == provider => {}
        _ => return Err("bad_request"),
    }
    let old = crate::accounts::of(shared).lock().unwrap().credential_ref(account);
    crate::accounts::of(shared).lock().unwrap().set_credential(account, reference)?;
    // a replaced key is not left behind in the keyring
    if let Some(old) = old.filter(|old| old != reference) {
        credential_command(shared, &["remove", "--ref", &old]);
    }
    Ok(obj(json!({"account": account})))
}

pub fn account_default(shared: &Shared, account: &str) -> Reply {
    crate::accounts::of(shared).lock().unwrap().set_default(account)?;
    Ok(obj(json!({"account": account})))
}

/// Move a session whose provider is gone to another account: a new thread and with it a new context (M33-P59), a new generation. A
/// session that is running (in a turn or idle) is never rebound: its provider holds its account's login.
pub fn session_rebind(shared: &Arc<Shared>, session: &str, generation: i64, account: &str) -> Reply {
    let found = find(shared, session).ok_or("unknown_session")?;
    let bound = {
        let accounts = crate::accounts::of(shared).lock().unwrap();
        let wanted = accounts.get(account).ok_or("unknown_account")?;
        (wanted.id.clone(), wanted.credential_generation, wanted.provider.clone())
    };
    let previous = {
        let mut s = found.lock().unwrap();
        check_generation(&s, Some(generation))?;
        if s.state != State::Disconnected || s.codex_thread.is_none() || s.going_on || s.renewing {
            return Err("busy");
        }
        if bound.2 != s.provider || !matches!(s.provider, "claude" | "codex") {
            return Err("unknown_account"); // an account of another provider, or a program (`agy`) whose session keeps the account it started with
        }
        let (earlier, held) = (s.earlier.clone(), s.codex_thread.take());
        s.went_on(held.clone()); // (it is remembered with the account it was held with)
        let previous = (s.account.clone(), s.credential_generation, held, earlier);
        s.account = Some(bound.0.clone());
        s.credential_generation = bound.1;
        s.account_issue = None; // a failure of the old account is not shown against the new one
        s.generation += 1; // every target of the old execution is stale from now on
        previous
    };
    if let Err(code) = start_provider(shared, &found) {
        let mut s = found.lock().unwrap();
        s.generation -= 1;
        s.account = previous.0;
        s.credential_generation = previous.1;
        (s.codex_thread, s.earlier) = (previous.2, previous.3);
        s.set_state(State::Disconnected);
        return Err(code);
    }
    crate::core::open_tab(shared, &found);
    let mut s = found.lock().unwrap();
    crate::program::of_kind(s.provider).note(&mut s, "[account changed]");
    if !s.begins_anew { s.begins_context(crate::contexts::Begins::OtherAccount(previous.0)); } // (one that stood at the beginning of a context already begins the same one)
    let done = obj(json!({"session": s.id, "generation": s.generation}));
    drop(s);
    crate::input::started(shared, session); // what a change of the program left for the next start (M36-P01)
    Ok(done)
}

#[cfg(test)]
mod tests {
    use crate::accounts::Accounts;
    use crate::handoff::{mode_of, Scratch};

    /// The new program was started with the mode of before the change: a mode that was chosen meanwhile would be shown and not be in force.
    #[test]
    fn the_mode_is_not_changed_while_the_program_of_the_session_is_changed() {
        use crate::test_shared::{world, ONE};
        let w = world(&[ONE]);
        for (renewing, going_on, code) in [(true, false, Some("busy")), (false, true, Some("busy")), (false, false, None)] {
            let generation = w.with(ONE, |s| { (s.provider, s.mode, s.renewing, s.going_on) = ("codex", "auto", renewing, going_on); s.generation as i64 });
            assert_eq!(super::session_mode(&w.shared, ONE, generation, "default").err(), code);
            w.with(ONE, |s| assert_eq!(s.mode, if code.is_some() { "auto" } else { "default" }));
        }
    }

    #[test]
    fn renaming_an_account_preserves_id_provider_default_and_private_permissions() {
        let scratch = Scratch::new("account_rename");
        let dir = scratch.0.join("accounts");
        let mut accounts = Accounts::load(&dir).unwrap();
        let created = accounts.create("claude", "Initial").unwrap();
        let renamed = accounts.rename(&created.id, "Team Admin").unwrap();
        assert_eq!(renamed.id, created.id);
        assert_eq!(renamed.provider, "claude");
        assert_eq!(renamed.label, "Team Admin");
        assert_eq!(mode_of(&dir.join("accounts.json")), 0o600);

        let reloaded = Accounts::load(&dir).unwrap();
        assert_eq!(reloaded.get(&created.id).unwrap().label, "Team Admin");
        assert_eq!(reloaded.default_for("claude").unwrap().id, created.id);
        assert_eq!(accounts.rename("a000000", "Ghost").err(), Some("unknown_account"));
    }

    /// The folder a person was last in goes through the host's folder rules before it is written (M28-P10-S4: the function came here from the settings file, which is a leaf now).
    #[test]
    fn the_last_folder_of_a_setting_is_written_as_the_rules_of_the_folders_give_it_and_a_refused_one_writes_nothing() {
        let scratch = Scratch::new("admin_last_cwd");
        let shared = crate::test_shared::shared(&scratch.0);
        let settings = crate::host_settings::settings_path(&shared.cfg.handoff_dir);
        let last = || crate::host_settings::status_json(&shared.cfg.handoff_dir).get("last_cwd").cloned();
        let real = scratch.0.join("proj");
        std::fs::create_dir_all(real.join("sub")).unwrap();
        lico_os::unix::fs::symlink(&real, scratch.0.join("link")).unwrap();
        let canon = lico_os::real_path(&real).unwrap().to_string_lossy().into_owned();
        let by_link = format!("{}/link/sub/..", scratch.0.display());
        let patch = |cwd| crate::host_settings::Patch { last_cwd: Some(cwd), last_view: Some("files"), ..Default::default() };

        let rep = super::apply_settings(&shared, patch(&by_link)).unwrap();
        assert_eq!(rep["settings"]["last_cwd"], serde_json::json!(canon), "a link and dots are resolved before the folder is written");
        assert_eq!(rep["settings"]["last_view"], serde_json::json!("files"), "the rest of the patch is written with it");
        let in_file: serde_json::Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
        assert_eq!(in_file["last_cwd"], serde_json::json!(canon), "the file holds the resolved path, not the word that was given (the status would resolve either)");
        assert_eq!(crate::folders::stored(&shared).0.first(), Some(&canon), "and the folder is the first of the recent ones");

        let before = std::fs::read(&settings).unwrap();
        let missing = format!("{}/missing", scratch.0.display());
        let inside = shared.cfg.log_dir.to_string_lossy().into_owned();
        for (cwd, said) in [(missing.as_str(), "folder_missing"), ("relative/dir", "folder_not_absolute"), (inside.as_str(), "folder_protected")] {
            assert_eq!(super::apply_settings(&shared, patch(cwd)).err(), Some(said), "{cwd}");
            assert_eq!(std::fs::read(&settings).unwrap(), before, "a refused folder writes nothing: {cwd}");
        }

        super::apply_settings(&shared, patch("")).unwrap();
        assert_eq!(last(), None, "an empty folder forgets the last one and asks the rules nothing");
    }

    #[test]
    fn socket_only_ops_are_a_strict_subset_of_protocol_ops() {
        for op in super::SOCKET_ONLY_OPS {
            assert!(crate::core::OPS.contains(op), "missing in core::OPS: {op}");
        }
        assert!(crate::core::OPS.contains(&"capabilities"));
        assert!(!super::SOCKET_ONLY_OPS.contains(&"capabilities"));
        assert!(super::HTTP_ROUTES.contains(&"POST /v1"));
        assert!(super::HTTP_ROUTES.contains(&"GET /v1/capabilities"));
    }

    #[test]
    fn session_focus_opens_closed_tab_bumps_monotonic_seq_and_clears_target_on_settings_change() {
        use crate::test_shared::{world, ONE, TWO};
        let w = world(&[ONE, TWO]);
        w.with(ONE, |s| s.tab_closed = true);
        assert_eq!(super::session_focus(&w.shared, "s0000000000000000").unwrap_err(), "unknown_session");
        let first = super::session_focus(&w.shared, ONE).unwrap();
        assert_eq!(first["session"], ONE);
        assert_eq!(first["seq"], 1);
        assert!(!w.with(ONE, |s| s.tab_closed), "focus reopens a dismissed tab");
        assert_eq!(super::current_focus(&w.shared), Some(serde_json::json!({"seq": 1, "session": ONE})));
        let stored = crate::host_settings::status_json(&w.shared.cfg.handoff_dir);
        assert_eq!(stored["last_session"], ONE);
        // settings update clears pending focus target while preserving monotonic seq
        super::apply_settings(&w.shared, crate::host_settings::Patch { last_session: Some(TWO), ..Default::default() }).unwrap();
        assert_eq!(super::current_focus(&w.shared), None);
        let second = super::session_focus(&w.shared, TWO).unwrap();
        assert_eq!(second["seq"], 2);
        assert_eq!(super::current_focus(&w.shared), Some(serde_json::json!({"seq": 2, "session": TWO})));
        // purged session is rejected and omitted from current_focus
        w.with(TWO, |s| s.purged = true);
        assert_eq!(super::current_focus(&w.shared), None);
        assert_eq!(super::session_focus(&w.shared, TWO).unwrap_err(), "unknown_session");
    }
}
