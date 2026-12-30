//! An account of agy: a private home. The program signs in there itself, its sessions run there and nowhere else, and its roles and limits are those of that home.

use lico_stage::accounts::{account, accounts, home_of, login_args, that_hold};
use lico_stage::agy::{a_conversation, agy_host_with, idle, knows, methods, starts};
use lico_stage::{lines, new_session, protocol, registered, wait_for, wait_until, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// The stand-in marks the home it was given; the host itself has a home of its own and a variable of the XDG kind.
fn marking_host(folder: &Folder) -> Host {
    agy_host_with(folder, &["--mark-home"], Start::default().args(login_args(&["login-agy", "code"])).env("XDG_CONFIG_HOME", folder.join("xdg")))
}

/// How many times the program was started in a home.
fn marks(home: &Path) -> usize {
    std::fs::read_to_string(home.join(".gemini/antigravity-cli/started")).map_or(0, |text| text.split_whitespace().count())
}

fn within(names: &Value, allowed: &[&str]) -> bool {
    names.as_array().unwrap().iter().all(|name| allowed.contains(&name.as_str().unwrap()))
}

fn mode_of(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn login(conn: &mut Conn, what: &str, who: &str) -> Value {
    conn.call(json!({"op": format!("account.login.{what}"), "account": who}))
}

#[test]
fn an_account_is_a_private_home_on_this_computer_and_the_program_signs_in_there_itself_and_nothing_of_it_is_kept() {
    let folder = Folder::new();
    let host = marking_host(&folder);
    let mut conn = host.conn();
    let who = account(&mut conn, "agy", "Google");
    let listed = accounts(&mut conn).remove(&who).unwrap();
    assert!(listed["provider"] == "agy" && listed["ssh_host"].is_null() && listed["default"] == true, "the first is the default: {listed}");
    let home = home_of(&folder, &who).join("home");
    assert_eq!(mode_of(&home), 0o700);
    let refused = |conn: &mut Conn, provider: &str, far: Value| conn.refused(json!({"op": "account.create", "provider": provider, "label": "No", "ssh_host": far}));
    assert_eq!(refused(&mut conn, "agy", json!("gpu-box")), "bad_request", "the program is on this computer, as its sessions are");
    assert_eq!(conn.refused(json!({"op": "account.create", "provider": "other", "label": "No"})), "bad_request");
    assert_eq!(conn.refused(json!({"op": "account.login.start", "account": who, "method": "device"})), "bad_request", "one way only");

    assert_eq!(login(&mut conn, "start", &who)["ok"], 1);
    let shown = wait_for(|| Some(login(&mut conn, "status", &who)).filter(|s| s["needs_code"] == true));
    let address = "https://accounts.example.invalid/o/oauth2/auth?state=CANARYURLSTATE7";
    assert!(shown["url"] == address && shown["state"] == "code", "a prompt with no newline after it asks for a code: {shown}");
    conn.ok(json!({"op": "account.login.input", "account": who, "code": "CANARYCODE9"}));
    wait_until(|| login(&mut conn, "status", &who)["state"] == "succeeded");
    let seen: Value = serde_json::from_slice(&std::fs::read(home.join("seen.json")).unwrap()).unwrap();
    assert!(seen["words"] == json!(["acp", "--login", "--disable-telemetry"]) && seen["cwd"] == home.to_str().unwrap(), "{seen}");
    // no display, no bus, no variable of another provider, none of the host; `RUSTUP_HOME` names programs only (M33-P49)
    assert!(within(&seen["env"], &["HOME", "RUSTUP_HOME", "NO_COLOR", "BROWSER", "PATH", "LANG", "PWD", "SHLVL", "_", "LC_CTYPE", "AGY_CLI_FORCE_FILE_TOKEN_STORAGE"]), "{seen}");
    assert!(seen["env"].as_array().unwrap().contains(&json!("AGY_CLI_FORCE_FILE_TOKEN_STORAGE")), "agy login stores tokens strictly in the account home: {seen}");
    assert!(home.join(".gemini/antigravity-cli/signed_in").exists() && !folder.join("home/.gemini").exists(), "what the program keeps is in the home of the account");
    for secret in ["CANARYCODE9", "CANARYURLSTATE7"] {
        assert!(that_hold(secret, &[&host.log, &folder.join("registry")]).is_empty() && !host.errors().contains(secret), "{secret}");
    }
    assert!(!String::from_utf8_lossy(&std::fs::read(format!("/proc/{}/cmdline", host.pid)).unwrap()).contains("CANARY"));
    assert_eq!(conn.refused(json!({"op": "account.login.input", "account": who, "code": "late"})), "no_code_expected");

    conn.ok(json!({"op": "account.remove", "account": who, "sessions": "end"}));
    assert!(!home.exists(), "with what the program kept in it");
}

#[test]
fn a_session_runs_in_the_home_of_its_account_else_of_the_default_one_else_of_the_person_and_comes_back_there() {
    let folder = Folder::new();
    let work = folder.folder("work");
    let own = folder.join("home");
    let conversation = a_conversation();
    knows(&folder, &[&conversation]);
    let mut first = marking_host(&folder);
    let mut conn = first.conn();
    let homes = |who: &str| home_of(&folder, who).join("home");
    let here = |more: Value| {
        let mut all = json!({"op": "session.create", "kind": "agy", "cwd": work});
        more.as_object().unwrap().iter().for_each(|(name, value)| all[name] = value.clone());
        all
    };
    // no account of agy at all: the home and the environment of the person
    let (alone, _) = new_session(&mut conn, "agy", json!({"cwd": work}));
    let started = wait_for(|| starts(&folder).into_iter().next());
    let kept = ["PATH", "LANG", "HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "LICO_SESSION", "LC_CTYPE", "TMPDIR"];
    assert!(
        within(&started["env"], &kept)
            && started["env"].as_array().unwrap().contains(&json!("XDG_CONFIG_HOME"))
            && !started["env"].as_array().unwrap().contains(&json!("AGY_CLI_FORCE_FILE_TOKEN_STORAGE")),
        "{started}"
    );
    wait_until(|| marks(&own) == 1);
    assert!(conn.session(&alone).get("account").is_none());

    let (one, two) = (account(&mut conn, "agy", "One"), account(&mut conn, "agy", "Two"));
    std::fs::write(own.join(".gemini/GEMINI.md"), "Write it in Rust.\n").unwrap();
    let rules = |who: &str| std::fs::read_to_string(homes(who).join(".gemini/GEMINI.md")).unwrap_or_default();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": work}));
    assert!(rules(&one).ends_with("\nWrite it in Rust.\n"), "a session of an account reads the global rules of the person (M33-P49): {}", rules(&one));
    assert_eq!(conn.session(&sid)["account"], one, "the first account is the default");
    wait_until(|| marks(&homes(&one)) == 1);
    let env = starts(&folder)[1]["env"].take();
    assert!(
        within(&env, &["PATH", "LANG", "HOME", "RUSTUP_HOME", "LC_CTYPE", "LICO_SESSION", "TMPDIR", "AGY_CLI_FORCE_FILE_TOKEN_STORAGE"])
            && env.as_array().unwrap().contains(&json!("AGY_CLI_FORCE_FILE_TOKEN_STORAGE")),
        "no folder of the person's but the Rust programs, plus file-based token storage: {env}"
    );
    assert_eq!(marks(&own), 1);
    let (other, _) = new_session(&mut conn, "agy", json!({"cwd": work, "account": two}));
    assert_eq!(conn.session(&other)["account"], two);
    wait_until(|| marks(&homes(&two)) == 1);
    let claude = account(&mut conn, "claude", "Not agy");
    for wrong in [claude.as_str(), "someone"] {
        assert_eq!(conn.refused(here(json!({"account": wrong}))), "unknown_account", "{wrong}");
    }
    // a conversation of the person's own is brought back in their home, whatever the default is
    let back = conn.ok(here(json!({"resume_id": conversation})));
    assert!(conn.session(back["session"].as_str().unwrap()).get("account").is_none(), "{back}");
    wait_until(|| marks(&own) == 2);

    conn.ok(json!({"op": "account.default", "account": two}));
    assert!(!rules(&two).is_empty());
    conn.ok(json!({"op": "settings.set", "global_rules": false}));
    let (third, _) = new_session(&mut conn, "agy", json!({"cwd": work}));
    assert_eq!(rules(&two), "", "until the person says no");
    assert_eq!(conn.session(&third)["account"], two);
    conn.ok(json!({"op": "account.remove", "account": two, "sessions": "end"}));
    assert_eq!(conn.refused(here(json!({}))), "unknown_account", "there are accounts and none is the default: never the home of the person instead");
    wait_until(|| registered(&folder, &sid).is_some_and(|kept| kept["provider_session"].is_string()));
    let before = marks(&homes(&one));
    first.stop();

    let host = marking_host(&folder);
    let mut conn = host.conn();
    let entry = conn.session(&sid);
    assert!(entry["state"] == "disconnected" && entry["account"] == one, "{entry}");
    assert_eq!(conn.refused(json!({"op": "session.rebind", "session": sid, "generation": generation, "account": one})), "unknown_account", "a session of agy keeps its account");
    let entry = conn.session(&sid);
    assert!(entry["generation"] == generation && entry["state"] == "disconnected", "{entry}");
    assert_eq!(conn.ok(json!({"op": "session.resume", "session": sid, "generation": generation}))["generation"], generation + 1);
    wait_until(|| marks(&homes(&one)) == before + 1);
    assert_eq!(marks(&own), 2, "not in the home of the person");
    wait_until(|| methods(&folder).iter().any(|method| method == "session/resume"));
}

#[test]
fn the_planner_and_the_executor_are_read_from_and_written_to_the_settings_of_the_home_the_session_runs_in() {
    let folder = Folder::new();
    let host = marking_host(&folder);
    let mut conn = host.conn();
    let who = account(&mut conn, "agy", "One");
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    wait_until(|| conn.call(json!({"op": "session.choices", "session": sid}))["ready"] == true);
    let settings = home_of(&folder, &who).join("home/.gemini/antigravity-cli/settings.json");
    let kept = json!({"model": "Orchestrator (Neon)", "theme": {"name": "dark"}});
    let with = |roles: Value| {
        let mut all = kept.clone();
        all["orchestrator"] = roles;
        all
    };
    let written = || serde_json::from_slice::<Value>(&std::fs::read(&settings).unwrap()).unwrap();
    let choose = |more: Value| {
        let mut all = json!({"op": "session.choose", "session": sid, "generation": generation});
        more.as_object().unwrap().iter().for_each(|(name, value)| all[name] = value.clone());
        all
    };
    std::fs::write(&settings, with(json!({"planner": "Gemini Neon (High)"})).to_string()).unwrap();
    let said = conn.ok(json!({"op": "session.choices", "session": sid}));
    assert_eq!(protocol::reply("session.choices", &said), [""; 0]);
    let (neon, carbon) = ("gemini-4-neon", "gemini-4-carbon");
    let mut values: Vec<String> = ["low", "medium", "high", "xhigh"].iter().map(|level| format!("{neon}-{level}")).collect();
    values.extend(["low", "medium", "high"].iter().map(|level| format!("{carbon}-{level}")));
    values.push("gpt-sim-fixed".into());
    assert_eq!(said["roles"], json!({"planner": "Gemini Neon (High)", "executor": null, "values": values}), "as the program wrote it; a role it does not name is its own default");

    let chosen = conn.ok(choose(json!({"executor": "gemini-4-carbon-low"})));
    assert_eq!(chosen["roles"]["executor"], "gemini-4-carbon-low");
    let both = with(json!({"planner": "Gemini Neon (High)", "executor": "gemini-4-carbon-low"}));
    assert_eq!(written(), both, "every other key stays");
    assert_eq!(mode_of(&settings), 0o600);
    let beside: Vec<_> = std::fs::read_dir(settings.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).filter(|name| name.to_string_lossy().contains("lico")).collect();
    assert!(beside.is_empty(), "no part is left: {beside:?}");
    assert_eq!(lines(&host.log, &sid).iter().filter(|l| *l == "[executor: gemini-4-carbon-low]").count(), 1);

    assert_eq!(conn.refused(choose(json!({"planner": "gemini-4-carbon-xhigh"}))), "option_unavailable");
    assert_eq!(conn.refused(choose(json!({"planner": "gemini-4-neon-low", "model": "gemini-4-carbon"}))), "bad_request", "a role and a model are two questions");
    assert_eq!(written(), both);
    // `default` gives a role back to the program, and the entry goes with its last role
    let done = host.cli(&["session", "choose", &sid, "--planner", "default", "--executor", "default"]);
    assert!(done.status.success(), "{done:?}");
    assert!(serde_json::from_slice::<Value>(&done.stdout).unwrap()["roles"]["planner"].is_null());
    assert_eq!(written(), kept);

    std::fs::write(&settings, "[not settings").unwrap();
    assert_eq!(conn.refused(choose(json!({"planner": "gemini-4-neon-low"}))), "option_unavailable");
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), "[not settings", "a file that is something else is not written over");
    assert!(!folder.join("home/.gemini/antigravity-cli/settings.json").exists(), "the home of the person is not the home of this session");
    assert!(!methods(&folder).iter().any(|method| method == "session/set_config_option"), "the program has no option for a role");
}

#[test]
fn the_limits_are_asked_of_the_programs_own_command_and_the_last_ones_are_there_after_a_restart() {
    let folder = Folder::new();
    let mut first = marking_host(&folder);
    let mut conn = first.conn();
    let who = account(&mut conn, "agy", "One");
    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    let told = |conn: &mut Conn| {
        let said = conn.ok(json!({"op": "status"}));
        assert_eq!(protocol::reply("status", &said), [""; 0]);
        let limits = said["limits"].as_array().cloned().unwrap_or_default();
        limits.into_iter().find(|l| l["account"] == who.as_str() && !l["usage"].is_null())
    };
    let said = wait_for(|| told(&mut conn));
    let usage = &said["usage"];
    assert!(said["provider"] == "agy" && usage["weekly_remaining_pct"] == 86 && usage["short_remaining_pct"] == 98, "{said}");
    let [week, short] = ["weekly_resets_at", "short_resets_at"].map(|name| usage[name].as_f64().unwrap());
    assert!(week > short && short > 0.0, "{said}");
    let find = || lico_stage::accounts::files_under(folder.path()).into_iter().map(|(path, _)| path).find(|path| path.ends_with("limits.json"));
    assert_eq!(mode_of(&wait_for(find)), 0o600);
    idle(&mut conn, &sid);
    first.stop();

    let host = marking_host(&folder);
    assert_eq!(wait_for(|| told(&mut host.conn()))["usage"]["weekly_remaining_pct"], 86);
}
