//! The host's side of the session kind `agy`: the mapping held to the files the reference is held to (the component maps; the files are read by the reference and by
//! the drift check, so they stay in `tests/fixtures/agy_acp/`), and the glue that applies what the conversation decides to a session of the host, with a host built by hand and no real program
//! except a shell script in the one round that goes through the component. The protocol, the mapping, the queue and the environment are proved in `lico-agy`; these tests prove what only the
//! host does: the folder, the account home, the key of the tool, the process that becomes the session's, and every effect on the real log, state and approvals of a session.

use super::*;
use crate::kept::Settings;
use crate::session::Origin;
use lico_agy::testing::{answer, loose, map_stream, Mapped};
use lico_agy::{Approval, Opt};
use std::time::{Duration, Instant};

fn texts(mapped: &Mapped) -> Vec<String> {
    mapped.records.iter().map(|r| r.text().to_string()).collect()
}

const FIXTURES: [(&str, &str); 3] = [
    ("turn_with_permission", include_str!("../../../../fixtures/agy_acp/turn_with_permission.json")),
    ("turn_signed_out", include_str!("../../../../fixtures/agy_acp/turn_signed_out.json")),
    ("resume_with_replay", include_str!("../../../../fixtures/agy_acp/resume_with_replay.json")),
];

#[test]
fn each_fixture_maps_to_the_records_approvals_answers_and_ignored_counts_the_reference_gives() {
    for (name, text) in FIXTURES {
        let data: Value = serde_json::from_str(text).unwrap();
        let stream = data["stream"].as_array().unwrap();
        let mapped = map_stream(stream, true);
        let want: Vec<String> = data["records"].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_string()).collect();
        assert_eq!(texts(&mapped), want, "{name}: records");
        let seen: Vec<Value> = mapped
            .approvals
            .iter()
            .map(|a| json!({"request_id": a.request_id, "prompt": a.prompt, "options": a.options.iter().map(|o| json!({"optionId": o.option_id, "kind": o.kind, "name": o.name})).collect::<Vec<_>>()}))
            .collect();
        assert_eq!(Value::Array(seen), data["approvals"], "{name}: approvals");
        let ignored: Value = mapped.ignored.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<serde_json::Map<_, _>>().into();
        assert_eq!(ignored, data["ignored"], "{name}: ignored");
        for (choice, allow) in [("allow", true), ("deny", false)] {
            if let Some(expected) = data["answers"].get(choice) {
                assert_eq!(&answer(&mapped.approvals[0], allow), expected, "{name}: the answer for {choice}");
            }
        }
        assert!(mapped.responses.is_empty(), "{name}: nothing is sent back on the adapter's own");
    }
}


// ---------------------------------------------------------------- a host built by hand

fn world(name: &str) -> Arc<Shared> {
    crate::test_shared::shared(&std::env::temp_dir().join(format!("lico_agy_host_{name}_{}", lico_util::random::random_hex(6))))
}

/// A session of `agy` that is running, with `pid` as the process that is the session's.
fn session_of(shared: &Arc<Shared>, id: &str, pid: u32) -> Arc<Mutex<Session>> {
    let mut s = Session::new(id.to_string(), false, &shared.cfg.log_dir, 500, 20);
    s.provider = "agy";
    s.state = State::Running;
    s.agent_pid = pid;
    let session = Arc::new(Mutex::new(s));
    shared.sessions.write().unwrap().push(session.clone());
    session
}

fn surface(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>) -> HostSurface {
    HostSurface { shared: shared.clone(), session: session.clone(), agy: Arc::new(Agy::new("/bin/false".into(), Vec::new())), tool: Mutex::new(None) }
}

fn lines(session: &Arc<Mutex<Session>>) -> Vec<String> {
    session.lock().unwrap().window_after(-1).iter().map(|(_, bytes)| String::from_utf8_lossy(bytes).trim_end().to_string()).collect()
}

fn asking(request_id: Value) -> Effect {
    asking_for(request_id, "write_file", None)
}

fn asking_for(request_id: Value, tool: &str, command: Option<&str>) -> Effect {
    let options = vec![Opt { option_id: "a".into(), kind: "allow_once".into(), name: "Allow".into() }];
    Effect::Approval(Approval { request_id, prompt: "run ls".into(), options, tool: tool.into(), command: command.map(str::to_string), cut: false })
}

#[test]
fn a_start_asks_the_scratch_folder_the_stored_conversation_the_version_of_the_program_and_no_account_home_or_tool_for_a_plain_session() {
    let shared = world("begin");
    let session = session_of(&shared, "s1a1a1a1", 0);
    let host = surface(&shared, &session);
    let begin = host.begin().unwrap();
    assert_eq!(begin.workspace, shared.cfg.workspace_root.join("s1a1a1a1"));
    assert!(begin.workspace.is_dir(), "the scratch workspace is made");
    assert!(begin.tmp_dir.as_ref().is_some_and(|d| d.is_dir()), "the isolated per-session tmp dir is made");
    assert_eq!((begin.stored, begin.home, begin.servers.len(), begin.client_version), (None, None, 0, env!("CARGO_PKG_VERSION")), "the version of the program, not of the component");
    session.lock().unwrap().codex_thread = Some("conv-9".into());
    assert_eq!(surface(&shared, &session).begin().unwrap().stored.as_deref(), Some("conv-9"), "the conversation the registry kept is brought back");
    assert!(host.tool.lock().unwrap().is_none(), "no key of a tool was made");
    assert_eq!(host.note(), None, "a session without a folder has no dashboard note");
    crate::session_tmp::remove_session(&shared, "s1a1a1a1");
}

#[test]
fn the_port_is_of_its_kind_takes_a_folder_and_takes_no_model_of_the_hosts() {
    let port = Port::new(PathBuf::from("agy"), Vec::new());
    let target = lico_driver::Target::simple("127.0.0.1:1".parse().unwrap(), lico_driver::Api::OpenAi, "m");
    assert_eq!((port.kind(), port.takes_folder(), port.accepts(None), port.accepts(Some(&target))), ("agy", true, Ok(()), Err("option_unavailable")), "the model is the program's own");
}

#[test]
fn a_deleted_session_gets_no_workspace_and_an_account_removed_under_a_session_is_not_started_in_another_home() {
    let shared = world("refused");
    let purged = session_of(&shared, "s2a2a2a2", 0);
    purged.lock().unwrap().purged = true;
    assert_eq!(surface(&shared, &purged).begin().err(), Some("busy"));
    assert!(!shared.cfg.workspace_root.join("s2a2a2a2").exists(), "a deleted session gets no workspace");

    let bound = session_of(&shared, "s3a3a3a3", 0);
    bound.lock().unwrap().account = Some("a-removed".into());
    assert_eq!(surface(&shared, &bound).begin().err(), Some("unknown_account"));
}

#[test]
fn a_session_bound_to_an_account_is_started_in_the_home_of_that_account() {
    let shared = world("account");
    let account = crate::accounts::of(&shared).lock().unwrap().create("agy", "work").unwrap();
    let home = crate::accounts::of(&shared).lock().unwrap().homes(&account.id).unwrap().home;
    let session = session_of(&shared, "s4a4a4a4", 0);
    session.lock().unwrap().account = Some(account.id.clone());
    let begin = surface(&shared, &session).begin().unwrap();
    assert_eq!((begin.home, begin.bus, begin.gh_config), (Some(home), None, None));
    assert!(begin.tmp_dir.as_ref().is_some_and(|d| d.is_dir()));
    crate::session_tmp::remove_session(&shared, "s4a4a4a4");
}

#[test]
fn every_session_is_given_the_tool_server_with_a_key_that_ends_with_the_surface_and_the_note_names_decision_in_a_folder_only() {
    let _alone = crate::test_shared::alone_with_the_tools();
    let mut shared = world("tool");
    let state = shared.cfg.registry_dir.parent().unwrap().to_path_buf();
    Arc::get_mut(&mut shared).unwrap().cfg.job_bin = std::env::current_exe().unwrap();
    crate::tools::reset(state.join("tools")).unwrap();
    let session = session_of(&shared, "s5a5a5a5a", 0);
    let host = surface(&shared, &session);
    let begin = host.begin().unwrap();
    assert_eq!(begin.servers.len(), 1);
    let server = &begin.servers[0];
    assert_eq!((server["name"].as_str(), server["command"].as_str(), server["args"][0].as_str()), (Some(SERVER), std::env::current_exe().unwrap().to_str(), Some("mcp-stdio")), "{server}");
    let file = PathBuf::from(server["args"][1].as_str().unwrap());
    assert!(file.is_file(), "the file of the key is there while the surface is");
    assert_eq!(host.note(), None, "a session without a folder has no decision note");
    drop(host);
    assert!(!file.exists(), "the key ends with the surface: the start ended, wherever it ended");

    let folder = std::env::temp_dir().join(format!("lico_agy_folder_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&folder).unwrap();
    let plain = session_of(&shared, "s6a6a6a6", 0);
    plain.lock().unwrap().settings.cwd = Some(folder.to_string_lossy().into_owned());
    let host = surface(&shared, &plain);
    assert_eq!(host.begin().unwrap().servers.len(), 1, "a session in a folder has the tools of talk and decision");
    let note = host.note().unwrap();
    assert!(note.starts_with(AGY_NOTE_HEAD) && note.contains("mcp_lico_decision") && note.contains("대시보드") && !note.contains('\n'), "it is told where the person decides (M31-P15): {note}");
    crate::session_tmp::remove_session(&shared, "s5a5a5a5a");
    crate::session_tmp::remove_session(&shared, "s6a6a6a6");
}

#[test]
fn the_process_becomes_the_sessions_unless_the_session_was_deleted_while_it_started() {
    let shared = world("attach");
    let session = session_of(&shared, "s7a7a7a7", 0);
    let host = surface(&shared, &session);
    assert!(host.attach(4242));
    {
        let s = session.lock().unwrap();
        assert_eq!((s.agent_pid, s.process_group, s.provider), (4242, true, "agy"));
    }
    session.lock().unwrap().purged = true;
    assert!(!host.attach(4343), "a deleted session takes no process");
    assert_eq!(session.lock().unwrap().agent_pid, 4242, "and nothing of it is changed");
}

#[test]
fn what_the_conversation_decided_goes_to_the_log_the_wire_and_the_state_in_order_and_only_for_the_process_that_is_the_sessions() {
    let shared = world("apply");
    let session = session_of(&shared, "s8a8a8a8", 100);
    let host = surface(&shared, &session);
    let wire = loose(0);
    let offer = lico_offered::Offered { ready: true, models: vec![lico_offered::Model { id: "neon".into(), name: "Neon".into(), efforts: Vec::new() }], model: Some("neon".into()), effort: None, ..Default::default() };
    let batch = || vec![
        Effect::Send(json!({"id": 1, "method": "initialize"})),
        Effect::Rec(Rec::Note("[session started] model=neon".into())),
        Effect::Rec(Rec::Agent { raw: "hello".into(), text: "hello".into() }),
        Effect::Session("conv-1".into()),
        Effect::Model("neon-high".into()),
        Effect::Offer(offer.clone()),
    ];
    // a process that is not the session's (a close, a purge, a resume after it) changes nothing and sends nothing
    session.lock().unwrap().last_event_at = 0;
    assert_eq!(host.apply(&wire.wire, 200, true, batch()), Applied::default());
    assert!(lines(&session).is_empty() && wire.sent.try_recv().is_err());
    assert_eq!(session.lock().unwrap().last_event_at, 0);
    // the session's own process
    assert_eq!(host.apply(&wire.wire, 100, false, batch()), Applied::default());
    assert_eq!(wire.sent.try_recv().unwrap(), r#"{"id":1,"method":"initialize"}"#, "a message for the program goes on the wire");
    assert_eq!(lines(&session), ["[session started] model=neon", "hello"], "in order");
    {
        let s = session.lock().unwrap();
        assert_eq!((s.codex_thread.as_deref(), s.model.as_deref(), s.offered.clone(), s.last_event_at), (Some("conv-1"), Some("neon-high"), offer.clone(), 0), "what the program did not say is not heard");
    }
    host.apply(&wire.wire, 100, true, vec![Effect::Rec(Rec::Note("x".into()))]);
    assert!(session.lock().unwrap().last_event_at > 0, "what the program said is heard");
    // the program says it fails: the connection is over, and says so to the component
    assert!(host.apply(&wire.wire, 100, false, vec![Effect::Fatal]).fatal);
}

#[test]
fn a_switch_answered_by_the_program_changes_what_it_runs_on_and_reaches_the_call_that_waits() {
    let shared = world("chosen");
    let session = session_of(&shared, "s9a9a9a9", 100);
    let host = surface(&shared, &session);
    let wire = loose(0);
    session.lock().unwrap().offered = lico_agy_offered_with_levels();
    let (token, rx) = lico_offered::waiter();
    let answered = json!({"configOptions": [{"id": "model", "currentValue": "neon"}, {"id": "thought_level", "currentValue": "xhigh"}]});
    host.apply(&wire.wire, 100, false, vec![Effect::Chosen { token: token.clone(), what: "effort".into(), value: "xhigh".into(), result: Ok(answered.clone()) }]);
    assert_eq!(lico_offered::wait(&token, &rx), Ok(answered), "the call that waits gets the answer");
    assert_eq!(session.lock().unwrap().model.as_deref(), Some("neon-xhigh"), "the header says what the program runs on, as the program says it");
    let (refused, rx) = lico_offered::waiter();
    host.apply(&wire.wire, 100, false, vec![Effect::Chosen { token: refused.clone(), what: "effort".into(), value: "max".into(), result: Err("not offered".into()) }]);
    assert_eq!(lico_offered::wait(&refused, &rx), Err("not offered".into()));
    assert_eq!(session.lock().unwrap().model.as_deref(), Some("neon-xhigh"), "a refusal changes nothing");
}

fn lico_agy_offered_with_levels() -> lico_offered::Offered {
    lico_offered::from_agy(&json!({
        "models": {"currentModelId": "neon-high", "availableModels": [{"modelId": "neon-high"}, {"modelId": "neon-xhigh"}]},
        "configOptions": [
            {"id": "model", "currentValue": "neon", "options": [{"value": "neon", "name": "Neon"}]},
            {"id": "thought_level", "currentValue": "high", "options": [{"value": "high"}, {"value": "xhigh"}]}]
    }))
}

#[test]
fn a_turn_ends_one_input_less_not_busy_when_none_follows_and_what_was_asked_is_over_with_it() {
    let shared = world("turn");
    let session = session_of(&shared, "saaaaaaa", 100);
    let host = surface(&shared, &session);
    let wire = loose(3);
    {
        let mut s = session.lock().unwrap();
        s.set_busy(true);
        s.append(b"said".to_vec());
        s.add_approval(7, "ls".into());
    }
    wire.asked.lock().unwrap().insert(7, json!(5));
    host.apply(&wire.wire, 100, false, vec![Effect::Usage { input: 100, again: 60, output: 10 }, Effect::Usage { input: 250, again: 200, output: 40 }]);
    let tokens = || crate::tokens::persisted_pair(&session.lock().unwrap().id);
    assert_eq!(tokens(), Some((250, 40)), "the program counts a turn from its start: the later count takes the place of the earlier one");
    host.apply(&wire.wire, 100, false, vec![Effect::Turn { ok: true, more: true }]);
    host.apply(&wire.wire, 100, false, vec![Effect::Usage { input: 30, again: 0, output: 5 }]);
    assert_eq!(tokens(), Some((280, 45)), "the next turn counts from nothing and is added to what the turns before used");
    {
        let s = session.lock().unwrap();
        assert!(s.busy, "another input is already going out");
        assert!(s.approvals.is_empty(), "a request the turn left unanswered is over with it");
        assert!(s.finished_seq >= 0, "the turn is marked finished at the line it ended at");
    }
    assert_eq!((wire.pending.load(std::sync::atomic::Ordering::SeqCst), wire.asked.lock().unwrap().len()), (2, 0));
    host.apply(&wire.wire, 100, false, vec![Effect::Turn { ok: false, more: false }]);
    assert!(!session.lock().unwrap().busy);
    assert_eq!(wire.pending.load(std::sync::atomic::Ordering::SeqCst), 1);
    let mut day = lico_usage::Used::default();
    lico_usage::turns(shared.cfg.registry_dir.parent().unwrap()).into_values().for_each(|programs| day.add(programs["agy"]));
    assert_eq!(day, lico_usage::Used { fresh: 80, again: 200, out: 45, cache_write: 0 }, "each turn that ended is in the sums of the days (M33-P21)");
}

#[test]
fn words_that_joined_the_turn_are_one_input_less_and_the_turn_goes_on_with_its_tokens_kept() {
    let shared = world("joined");
    let session = session_of(&shared, "sjjjjjjj", 100);
    let host = surface(&shared, &session);
    let wire = loose(2);
    let before = {
        let mut s = session.lock().unwrap();
        s.set_busy(true);
        s.peer_turn.turns.extend([crate::peer_turn::Turn::default(), crate::peer_turn::Turn::default()]);
        s.finished_seq
    };
    host.apply(&wire.wire, 100, false, vec![Effect::Usage { input: 100, again: 0, output: 10 }, Effect::Joined, Effect::Usage { input: 30, again: 0, output: 5 }]);
    let s = session.lock().unwrap();
    assert_eq!((s.busy, s.finished_seq, s.peer_turn.turns.len()), (true, before, 1), "no end of a turn: nothing says that the session is done");
    assert_eq!(wire.pending.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(crate::tokens::persisted_pair(&s.id), Some((130, 15)));
}

#[test]
fn an_approval_is_answered_at_once_and_said_in_the_mode_auto_and_put_to_the_person_with_a_number_in_the_mode_default() {
    let shared = world("approval");
    let auto = session_of(&shared, "sbbbbbbb", 100);
    auto.lock().unwrap().mode = "auto";
    let wire = loose(0);
    let done = surface(&shared, &auto).apply(&wire.wire, 100, false, vec![asking(json!(5))]);
    assert_eq!(done.answers, [(json!(5), true)], "the one-shot yes of that one request");
    assert_eq!(lines(&auto), ["[auto-allowed] run ls"], "what was allowed is said");
    assert!(auto.lock().unwrap().approvals.is_empty() && wire.asked.lock().unwrap().is_empty());

    let ask = session_of(&shared, "scccccccc", 100);
    ask.lock().unwrap().mode = "default";
    let done = surface(&shared, &ask).apply(&wire.wire, 100, false, vec![asking(json!(5)), asking(json!("r-6"))]);
    assert!(done.answers.is_empty(), "nobody decides for the person");
    assert_eq!(ask.lock().unwrap().approvals, [(1, "run ls".to_string()), (2, "run ls".to_string())], "the numbers the session lists");
    assert_eq!(*wire.asked.lock().unwrap(), [(1, json!(5)), (2, json!("r-6"))].into_iter().collect(), "the request each number stands for");

    let full = session_of(&shared, "sdddddddd", 100);
    full.lock().unwrap().mode = "default";
    for n in 0..MAX_APPROVALS as i64 {
        full.lock().unwrap().add_approval(n, "x".into());
    }
    let wire = loose(0);
    let done = surface(&shared, &full).apply(&wire.wire, 100, false, vec![asking(json!(9))]);
    assert_eq!((done.answers, full.lock().unwrap().approvals.len(), wire.asked.lock().unwrap().len()), (vec![(json!(9), false)], MAX_APPROVALS, 0), "too many are waiting: this one is denied once");
}

#[test]
fn oversized_cut_approval_is_auto_allowed_in_auto_mode_and_refused_with_clear_note_in_default_mode() {
    static SPAWNER: std::sync::Once = std::sync::Once::new();
    SPAWNER.call_once(lico_procs::init_spawner);

    let shared = world("cut_approval");
    let cut_req = |request_id: Value, tool: &str, command: Option<&str>| {
        let options = vec![
            Opt { option_id: "a".into(), kind: "allow_once".into(), name: "Allow".into() },
            Opt { option_id: "r".into(), kind: "reject_once".into(), name: "Reject".into() },
        ];
        Effect::Approval(Approval { request_id, prompt: "write big file".into(), options, tool: tool.into(), command: command.map(str::to_string), cut: true })
    };

    // Unit level: auto mode allows cut approval; default mode refuses even if truncated prefix looks read-only
    let auto = session_of(&shared, "scutauto1", 100);
    auto.lock().unwrap().mode = "auto";
    let wire = loose(0);
    let done = surface(&shared, &auto).apply(&wire.wire, 100, false, vec![cut_req(json!(9), "write_file", None)]);
    assert_eq!(done.answers, [(json!(9), true)], "auto mode must allow oversized cut approval");
    assert_eq!(lines(&auto), ["[auto-allowed] write big file"]);
    assert!(auto.lock().unwrap().approvals.is_empty());

    let manual = session_of(&shared, "scutman11", 100);
    manual.lock().unwrap().mode = "default";
    let wire_m = loose(0);
    let done_m = surface(&shared, &manual).apply(&wire_m.wire, 100, false, vec![cut_req(json!(10), "run_command", Some("ls"))]);
    assert_eq!(done_m.answers, [(json!(10), false)], "default mode must refuse cut approval even if truncated prefix looks read-only");
    assert_eq!(lines(&manual), ["[permission refused: request exceeded line limit]"]);
    assert!(manual.lock().unwrap().approvals.is_empty() && wire_m.asked.lock().unwrap().is_empty());

    // End-to-end through Agy + Port with real > 1 MiB JSON-RPC session/request_permission line
    let big_req = json!({
        "jsonrpc": "2.0", "id": 77, "method": "session/request_permission",
        "params": {
            "sessionId": "sess-1",
            "toolCall": {"toolCallId": "c1", "title": "Write large file", "name": "write_file", "kind": "edit", "rawInput": {"Content": "x".repeat(1200 * 1024)}},
            "options": [{"optionId": "a", "name": "Allow", "kind": "allow_once"}, {"optionId": "r", "name": "Reject", "kind": "reject_once"}]
        }
    });
    let big_path = shared.cfg.log_dir.join("big_perm.json");
    std::fs::write(&big_path, format!("{big_req}\n")).unwrap();
    let say = |v: Value| format!("printf '%s\\n' '{}'", v.to_string().replace('\'', "'\\''"));
    let init = json!({"jsonrpc": "2.0", "id": 1, "result": {"protocolVersion": 1, "agentCapabilities": {}}});
    let opened = json!({"jsonrpc": "2.0", "id": 2, "result": {"sessionId": "sess-1"}});
    let end = json!({"jsonrpc": "2.0", "id": 3, "result": {"stopReason": "end_turn"}});
    let script_text = format!(
        "#!/bin/sh\nn=0\nwhile IFS= read -r line; do\n  n=$((n+1))\n  case $n in\n  1) {} ;;\n  2) {} ;;\n  3) cat '{}' ;;\n  4) printf '%s\\n' \"$line\" > perm_ans.json; {} ;;\n  esac\ndone\n",
        say(init), say(opened), big_path.display(), say(end)
    );
    let script = shared.cfg.log_dir.join("fake_agy_big_perm.sh");
    lico_testkit::stand_in(&script, &script_text);

    for (mode, want_opt, want_line) in [
        ("auto", "a", "[auto-allowed] Write large file"),
        ("default", "r", "[permission refused: request exceeded line limit]"),
    ] {
        let kind: &'static str = Box::leak(format!("agy-big-{mode}-{}", lico_util::random::random_hex(4)).into_boxed_str());
        lico_driver::register(Arc::new(Port::with_kind(script.clone(), Vec::new(), kind)));
        let reply = crate::new_session::session_create(&shared, kind, 0, 0, 4096, None, mode, Settings::default()).unwrap();
        let (id, generation) = (reply["session"].as_str().unwrap().to_string(), reply["generation"].as_i64().unwrap());
        let found = crate::core::find(&shared, &id).unwrap();
        let wait = |what: &str, ready: &dyn Fn() -> bool| {
            let until = Instant::now() + Duration::from_secs(10);
            while !ready() {
                assert!(Instant::now() < until, "{mode}: waited 10 s for {what}: {:?}", lines(&found));
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait("open", &|| lines(&found).iter().any(|l| l.starts_with("[session started]")));
        crate::input::send(&shared, &id, Some(generation), "r1", "write", Origin::Person, None).unwrap();
        wait("turn end", &|| lines(&found).iter().any(|l| l == "[turn completed]"));
        let ans: Value = serde_json::from_str(&std::fs::read_to_string(shared.cfg.workspace_root.join(&id).join("perm_ans.json")).unwrap()).unwrap();
        assert_eq!(ans["result"]["outcome"], json!({"outcome": "selected", "optionId": want_opt}), "{mode}: {ans}");
        assert!(lines(&found).iter().any(|l| l == want_line), "{mode}: expected {want_line:?} in {:?}", lines(&found));
        found.lock().unwrap().driver.as_mut().unwrap().stop();
        wait("disconnect", &|| lines(&found).last().is_some_and(|l| l == "[provider disconnected]"));
    }
}

#[test]
fn a_tool_of_lico_and_a_command_that_only_reads_the_folder_are_answered_at_once_in_the_mode_default_and_the_rest_is_put_to_the_person() {
    let shared = world("nothing_to_ask");
    let session = session_of(&shared, "seeeeeee", 100);
    session.lock().unwrap().mode = "default";
    let wire = loose(0);
    let own = shared.cfg.workspace_root.join("seeeeeee").join("a.md");
    let looks = format!("git status -sb && cat {}", own.display());
    let at_once = vec![asking_for(json!(1), "mcp_lico_history", None), asking_for(json!(2), "mcp_lico_sessions", None), asking_for(json!(3), "mcp_lico_decision", None), asking_for(json!(4), "run_command", Some(&looks))];
    let done = surface(&shared, &session).apply(&wire.wire, 100, false, at_once);
    assert_eq!(done.answers, [(json!(1), true), (json!(2), true), (json!(3), true), (json!(4), true)]);
    assert!(session.lock().unwrap().approvals.is_empty());

    let put = [("mcp_lico_other", None), ("mcp_other_history", None), ("read_file", None), ("write_file", None), ("run_command", Some("rm a.md")), ("run_command", Some("cat /etc/hostname")), ("run_command", None), ("run_workflow", Some("ls"))];
    let asked = put.iter().enumerate().map(|(n, (tool, command))| asking_for(json!(n + 10), tool, *command)).collect();
    let done = surface(&shared, &session).apply(&wire.wire, 100, false, asked);
    assert!(done.answers.is_empty(), "{:?}", done.answers);
    assert_eq!(session.lock().unwrap().approvals.len(), put.len());

    session.lock().unwrap().settings.cwd = Some("/work/one".into());
    let of_the_folder = |line| surface(&shared, &session).apply(&wire.wire, 100, false, vec![asking_for(json!(30), "run_command", Some(line))]).answers.len();
    assert_eq!((of_the_folder("cat /work/one/a.md"), of_the_folder("cat /work/two/a.md")), (1, 0), "the folder is the one the session runs in");
}

#[test]
fn the_end_of_the_process_disconnects_the_session_only_when_it_is_the_sessions_own_and_still_running() {
    let shared = world("ended");
    let session = session_of(&shared, "seeeeeee", 100);
    session.lock().unwrap().set_busy(true);
    let host = surface(&shared, &session);
    host.ended(200);
    {
        let s = session.lock().unwrap();
        assert_eq!((s.agent_pid, s.state == State::Running, s.busy), (100, true, true), "another process's end changes nothing");
    }
    host.ended(100);
    {
        let s = session.lock().unwrap();
        assert_eq!((s.agent_pid, s.busy, s.driver.is_some()), (0, false, false));
        assert!(s.state == State::Disconnected);
    }
    assert_eq!(lines(&session), ["[provider disconnected]"]);
    let gone = session_of(&shared, "sfffffff", 300);
    gone.lock().unwrap().state = State::Exited;
    surface(&shared, &gone).ended(300);
    let pid = gone.lock().unwrap().agent_pid;
    assert_eq!((pid, lines(&gone)), (0, Vec::<String>::new()), "a session that ended already is told nothing");
}

/// A shell script that answers `initialize` (line 1) and `session/new` (line 2) and the first prompt (line 3) with one line of words and the end of the turn, and keeps what it was told first.
fn program(dir: &std::path::Path) -> PathBuf {
    let say = |m: Value| format!("printf '%s\\n' '{m}'");
    let init = json!({"jsonrpc": "2.0", "id": 1, "result": {"protocolVersion": 1, "agentCapabilities": {"loadSession": false, "promptCapabilities": {"embeddedContext": true}, "sessionCapabilities": {"resume": {}}}, "agentInfo": {"name": "x", "version": "1"}}});
    let opened = json!({"jsonrpc": "2.0", "id": 2, "result": {"sessionId": "sess-1", "models": {"currentModelId": "gemini-4-neon-high", "availableModels": []}, "modes": {}}});
    let chunk = json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "hello from agy\n"}}}});
    let end = json!({"jsonrpc": "2.0", "id": 3, "result": {"stopReason": "end_turn"}});
    let text = format!("#!/bin/sh\nn=0\nwhile IFS= read -r line; do\n  n=$((n+1))\n  case $n in\n  1) printf '%s\\n' \"$line\" > init.log; {} ;;\n  2) {} ;;\n  3) {}; {} ;;\n  esac\ndone\n", say(init), say(opened), say(chunk), say(end));
    let path = dir.join("fake_agy.sh");
    lico_testkit::stand_in(&path, &text);
    path
}

#[test]
fn a_session_runs_a_turn_through_the_component_and_the_driver_port_and_the_host_tells_the_program_its_own_version() {
    static SPAWNER: std::sync::Once = std::sync::Once::new();
    SPAWNER.call_once(lico_procs::init_spawner);
    let shared = world("round");
    let script = program(&shared.cfg.log_dir);
    let kind: &'static str = Box::leak(format!("agy-round-{}", lico_util::random::random_hex(4)).into_boxed_str());
    lico_driver::register(Arc::new(Port::with_kind(script, Vec::new(), kind)));
    let reply = crate::new_session::session_create(&shared, kind, 0, 0, 4096, None, "auto", Settings::default()).unwrap();
    let (id, generation) = (reply["session"].as_str().unwrap().to_string(), reply["generation"].as_i64().unwrap());
    let found = crate::core::find(&shared, &id).unwrap();
    let wait = |what: &str, ready: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(10);
        while !ready() {
            assert!(Instant::now() < end, "waited 10 s for {what}: {:?}", lines(&found));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait("the conversation to be open", &|| lines(&found).iter().any(|l| l.starts_with("[session started]")));
    crate::input::send(&shared, &id, Some(generation), "r1", "hi", Origin::Person, None).unwrap();
    wait("the end of the turn", &|| lines(&found).iter().any(|l| l == "[turn completed]"));
    assert!(lines(&found).iter().any(|l| l.contains("hello from agy")), "{:?}", lines(&found));
    {
        let s = found.lock().unwrap();
        assert_eq!((s.provider, s.state == State::Running, s.busy, s.codex_thread.as_deref(), s.model.as_deref()), ("agy", true, false, Some("sess-1"), Some("gemini-4-neon-high")));
    }
    let told: Value = serde_json::from_str(&std::fs::read_to_string(shared.cfg.workspace_root.join(&id).join("init.log")).unwrap()).unwrap();
    assert_eq!(told["params"]["clientInfo"], json!({"name": "lico", "version": env!("CARGO_PKG_VERSION")}));
    found.lock().unwrap().driver.as_mut().unwrap().stop();
    wait("the end of the program", &|| lines(&found).last().is_some_and(|l| l == "[provider disconnected]"));
}

/// A program that writes down what it is given; it refuses what comes while `full`.
#[derive(Clone, Default)]
struct Given {
    texts: Arc<Mutex<Vec<String>>>,
    full: Arc<std::sync::atomic::AtomicBool>,
}

impl lico_driver::Link for Given {
    fn send_input(&mut self, request_id: &str, text: &str) -> Result<(), &'static str> {
        if self.full.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("busy");
        }
        self.texts.lock().unwrap().push(format!("{request_id} {}", text.lines().next().unwrap_or("")));
        Ok(())
    }
    fn stop(&mut self) {}
    fn purge(&mut self) {}
}

/// 2026-12-28: thirteen messages stood for three hours and a half, because at every end of a turn the next question of a third session was already with the program.
#[test]
fn a_reply_that_was_held_back_goes_to_the_program_at_the_end_of_the_turn_also_when_another_input_is_already_there() {
    let shared = world("held");
    let session = session_of(&shared, "shhhhhhh", 100);
    let host = surface(&shared, &session);
    let wire = loose(3);
    let program = Given::default();
    let given = || program.texts.lock().unwrap().clone();
    {
        let mut s = session.lock().unwrap();
        s.driver = Some(Box::new(program.clone()));
        s.set_busy(true);
        for (id, text) in [("p1", "the first"), ("p2", "the second")] {
            assert!(crate::calls::try_defer_peer_reply(&mut s, id, text, text, Origin::PeerReply));
        }
    }
    assert!(given().is_empty(), "nothing is given while the turn runs");
    program.full.store(true, std::sync::atomic::Ordering::SeqCst);
    host.apply(&wire.wire, 100, false, vec![Effect::Turn { ok: true, more: true }]);
    assert_eq!(session.lock().unwrap().peer_turn.deferred_replies.len(), 2, "a program that takes no more loses nothing: the replies wait for the next end of a turn");
    program.full.store(false, std::sync::atomic::Ordering::SeqCst);
    host.apply(&wire.wire, 100, false, vec![Effect::Turn { ok: true, more: true }]);
    assert_eq!(given(), ["p1 the first", "p2 the second"], "in the order they came");
    let said = lines(&session);
    assert_eq!(said.iter().filter(|l| *l == "[peer reply]").count(), 2, "{said:?}");
    let mut s = session.lock().unwrap();
    assert!(s.busy && s.peer_turn.deferred_replies.is_empty());
    assert_eq!(s.waiting.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["p1", "p2"], "kept until the program takes them up, as every input that waits");
    s.set_state(State::Disconnected);
}

#[test]
fn a_reply_that_was_held_back_is_not_lost_with_the_program() {
    let shared = world("kept");
    let session = session_of(&shared, "skkkkkkk", 100);
    {
        let mut s = session.lock().unwrap();
        s.driver = Some(Box::new(Given::default()));
        s.set_busy(true);
        assert!(crate::calls::try_defer_peer_reply(&mut s, "p1", "what the program is given", "what is shown", Origin::PeerReply));
    }
    surface(&shared, &session).ended(100);
    assert_eq!(session.lock().unwrap().waiting, [("p1".to_string(), "what the program is given".to_string())], "it waits for the next program");
    let said = lines(&session);
    assert!(said.contains(&"[peer reply]".to_string()) && said.contains(&">> what is shown".to_string()), "and the record shows it: {said:?}");
}

/// A program that records whether each input used `join_input` or `send_input`.
#[derive(Clone, Default)]
struct JoinRecorder(Arc<Mutex<Vec<String>>>);

impl lico_driver::Link for JoinRecorder {
    fn send_input(&mut self, request_id: &str, _text: &str) -> Result<(), &'static str> {
        self.0.lock().unwrap().push(format!("send:{request_id}"));
        Ok(())
    }
    fn join_input(&mut self, request_id: &str, _text: &str) -> Result<(), &'static str> {
        self.0.lock().unwrap().push(format!("join:{request_id}"));
        Ok(())
    }
    fn stop(&mut self) {}
    fn purge(&mut self) {}
}

#[test]
fn swarm_rests_sets_resting_without_background_finishes_peer_turn_and_flushes_deferred_with_join() {
    let shared = world("swarm_rest");
    let session = session_of(&shared, "s9999999", 100);
    let asker = session_of(&shared, "s8888888", 101);
    let host = surface(&shared, &session);
    let wire = loose(2);
    let recorder = JoinRecorder::default();
    let seen = || recorder.0.lock().unwrap().clone();
    {
        let mut s = session.lock().unwrap();
        s.driver = Some(Box::new(recorder.clone()));
        s.set_busy(true);
        s.peer_turn.begin_call(&asker.lock().unwrap().id, None, 1);
        s.peer_turn.on_record_question();
        assert!(s.peer_turn.answers_a_session());
        for (id, text) in [("p1", "first"), ("p2", "second"), ("p3", "third")] {
            assert!(crate::calls::try_defer_peer_reply(&mut s, id, text, text, Origin::PeerReply));
        }
    }
    host.apply(&wire.wire, 100, false, vec![Effect::SwarmRests(true)]);
    {
        let s = session.lock().unwrap();
        assert!(s.resting && s.background == 0, "SwarmRests(true) sets resting with background == 0");
        assert!(s.peer_turn.deferred_replies.is_empty(), "deferred replies must be flushed");
        assert!(!s.peer_turn.answers_a_session(), "peer_turn.rests() must release the waiting peer turn");
    }
    assert_eq!(seen(), ["join:p1", "join:p2", "join:p3"], "all deferred replies flushed on SwarmRests(true) must use join_input");
    host.apply(&wire.wire, 100, false, vec![Effect::SwarmRests(false)]);
    assert!(!session.lock().unwrap().resting, "SwarmRests(false) clears resting when background == 0");
}

#[test]
fn swarm_rests_sends_dashboard_reminder_once_for_person_question() {
    let shared = world("swarm_rest_dash");
    let project = shared.cfg.workspace_root.join("proj");
    std::fs::create_dir_all(&project).unwrap();
    let session = session_of(&shared, "s7777777", 102);
    let host = surface(&shared, &session);
    let wire = loose(2);
    let recorder = JoinRecorder::default();
    let seen = || recorder.0.lock().unwrap().clone();
    {
        let mut s = session.lock().unwrap();
        s.driver = Some(Box::new(recorder.clone()));
        s.settings.cwd = Some(project.to_string_lossy().into_owned());
        s.set_busy(true);
        s.peer_turn.on_record_input(true);
    }
    host.apply(
        &wire.wire,
        102,
        false,
        vec![
            Effect::Rec(Rec::Agent {
                raw: "원하시면 바로 v0.0.2 품질 고도화에 착수해 마무리하겠습니다. 어떻게 진행할까요?".into(),
                text: "원하시면 바로 v0.0.2 품질 고도화에 착수해 마무리하겠습니다. 어떻게 진행할까요?".into(),
            }),
            Effect::SwarmRests(true),
        ],
    );
    crate::ipc::dashboard_words::turn_over_with(&shared, "s7777777", true);
    {
        let s = session.lock().unwrap();
        assert!(s.busy && s.resting, "swarm resting turn stays busy while resting");
        assert!(s.peer_turn.told_of_dashboard, "resting swarm question must trigger the dashboard reminder once");
    }
    assert_eq!(seen().len(), 1, "one dashboard reminder sent via join_input: {:?}", seen());
    assert!(seen()[0].starts_with("join:n-"), "reminder delivered immediately via join_input: {:?}", seen());

    host.apply(
        &wire.wire,
        102,
        false,
        vec![
            Effect::Rec(Rec::Agent { raw: "다시 물을까요?".into(), text: "다시 물을까요?".into() }),
            Effect::SwarmRests(true),
        ],
    );
    crate::ipc::dashboard_words::turn_over_with(&shared, "s7777777", true);
    assert_eq!(seen().len(), 1, "dashboard reminder is at-most-once until person writes or card is created");
}
