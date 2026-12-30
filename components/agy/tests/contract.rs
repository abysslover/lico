//! The contract of `lico-agy` through its public names: the program is a shell script that answers by the order of the lines it reads (the ids of the requests are the numbers 1, 2, 3 of the
//! order in which the component sends them), the host is a recording `Surface` that does what a host must do with the effects it is given (put a `Send` on the wire, end the turn on the wire,
//! ask or answer an approval). The shapes of the real program are held by the fixtures and the tests with the program (`tests/stage`); here are the order of the start, the plumbing, the port and the ends.

use lico_agy::{Agy, Applied, Begin, Effect, Rec, Surface, Wire};
use lico_driver::{Api, Target};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the recording host does with an approval of the program.
#[derive(Clone, Copy)]
enum Policy {
    /// Put it to the person under this number (`Link::answer(number, ..)` answers it).
    Ask(i64),
    Allow,
}

struct Seen {
    begin: Mutex<Option<Result<Begin, &'static str>>>,
    attach_ok: bool,
    note: Option<String>,
    policy: Policy,
    effects: Mutex<Vec<Effect>>,
    heard: Mutex<Vec<bool>>,
    attached: Mutex<Vec<u32>>,
    events: Mutex<Vec<String>>,
    /// A test holds this to stop the actor of the component in `apply`, as a host that is slow to apply a batch would.
    gate: Mutex<()>,
}

impl Surface for Seen {
    fn begin(&self) -> Result<Begin, &'static str> {
        self.begin.lock().unwrap().take().expect("begin is asked once")
    }

    fn attach(&self, pid: u32) -> bool {
        self.attached.lock().unwrap().push(pid);
        self.attach_ok
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }

    fn apply(&self, wire: &Wire, _pid: u32, heard: bool, effects: Vec<Effect>) -> Applied {
        let _open = self.gate.lock().unwrap();
        let mut done = Applied::default();
        for effect in effects {
            match &effect {
                Effect::Send(message) => wire.send(message),
                Effect::Turn { .. } => {
                    wire.turn_ended();
                    wire.forget_asked();
                }
                Effect::Approval(approval) => match self.policy {
                    Policy::Ask(_) if approval.cut => done.answers.push((approval.request_id.clone(), false)),
                    Policy::Ask(number) => wire.ask(number, approval.request_id.clone()),
                    Policy::Allow => done.answers.push((approval.request_id.clone(), true)),
                },
                Effect::Fatal => done.fatal = true,
                _ => {}
            }
            self.effects.lock().unwrap().push(effect);
        }
        self.heard.lock().unwrap().push(heard);
        done
    }

    fn ended(&self, pid: u32) {
        self.events.lock().unwrap().push(format!("ended:{pid}"));
    }
}

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_agy_{name}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn begin(workspace: &Path) -> Begin {
    Begin { workspace: workspace.to_path_buf(), stored: None, home: None, bus: None, gh_config: None, tmp_dir: None, servers: Vec::new(), session: "s-contract".into(), client_version: "9.9.9" }
}

/// The host starts the one thread that spawns every provider before any session (`lico_procs::init_spawner`); a test does the same, once.
fn spawner() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(lico_procs::init_spawner);
}

fn seen(begin: Result<Begin, &'static str>, policy: Policy) -> Arc<Seen> {
    spawner();
    Arc::new(Seen { begin: Mutex::new(Some(begin)), attach_ok: true, note: None, policy, effects: Mutex::default(), heard: Mutex::default(), attached: Mutex::default(), events: Mutex::default(), gate: Mutex::default() })
}

fn say(message: Value) -> String {
    format!("printf '%s\\n' '{message}'")
}

/// A program that answers `initialize` (line 1) and `session/new` (line 2) and then does what `arms` say for the lines that follow (`3) ...;;`). `preamble` runs before it reads anything.
fn program(dir: &Path, preamble: &str, arms: &str) -> PathBuf {
    let init = json!({"jsonrpc": "2.0", "id": 1, "result": {"protocolVersion": 1, "agentCapabilities": {"loadSession": false, "promptCapabilities": {"embeddedContext": true}, "sessionCapabilities": {"resume": {}}}, "agentInfo": {"name": "x", "version": "1"}}});
    let opened = json!({"jsonrpc": "2.0", "id": 2, "result": {"sessionId": "sess-1", "models": {"currentModelId": "gemini-4-neon-high", "availableModels": []}, "modes": {}}});
    let text = format!("#!/bin/sh\n{preamble}\nn=0\nwhile IFS= read -r line; do\n  n=$((n+1))\n  case $n in\n  1) {} ;;\n  2) {} ;;\n  {arms}\n  esac\ndone\n", say(init), say(opened));
    let path = dir.join("fake_agy.sh");
    lico_testkit::stand_in(&path, &text);
    path
}

fn wait<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = ready() {
            return found;
        }
        assert!(Instant::now() < end, "waited 10 s for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn effects_of(seen: &Seen) -> Vec<Effect> {
    seen.effects.lock().unwrap().clone()
}

fn waited_for(seen: &Seen, what: &str, ready: impl Fn(&Effect) -> bool) -> Vec<Effect> {
    wait(what, || Some(effects_of(seen)).filter(|all| all.iter().any(&ready)))
}

fn sent(effects: &[Effect]) -> Vec<Value> {
    effects.iter().filter_map(|e| if let Effect::Send(m) = e { Some(m.clone()) } else { None }).collect()
}

fn methods(effects: &[Effect]) -> Vec<String> {
    sent(effects).iter().map(|m| m["method"].as_str().unwrap_or("").to_string()).collect()
}

fn position(effects: &[Effect], is: impl Fn(&Effect) -> bool) -> usize {
    effects.iter().position(is).expect("the effect was not given")
}

fn gone(pid: u32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
}

fn turn_end(id: u64) -> String {
    say(json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": "end_turn"}}))
}

fn chunk(text: &str) -> String {
    say(json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}}))
}

fn ask_permission(id: u64) -> String {
    say(json!({"jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": {"sessionId": "sess-1", "toolCall": {"toolCallId": "c", "title": "T", "kind": "execute", "rawInput": {"command": "echo hi"}},
        "options": [{"optionId": "a", "name": "Allow", "kind": "allow_once"}, {"optionId": "r", "name": "Reject", "kind": "reject_once"}]}}))
}

#[test]
fn the_start_says_initialize_with_the_version_the_host_gave_then_opens_the_conversation_in_the_folder_with_the_servers_before_any_prompt() {
    let work = dir("start");
    let server = json!({"name": "lico", "command": "/x/lico", "args": ["mcp-stdio", "/k"], "env": []});
    let host = seen(Ok(Begin { stored: None, servers: vec![server.clone()], ..begin(&work) }), Policy::Ask(1));
    let mut link = Agy::new(program(&work, "", ""), vec!["--agy-arg".into()]).start(host.clone()).unwrap();
    let opened = waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    assert_eq!(methods(&opened), ["initialize", "session/new"], "no prompt before the person speaks");
    let messages = sent(&opened);
    assert_eq!(messages[0]["params"]["clientInfo"], json!({"name": "lico", "version": "9.9.9"}), "the version of the program, not of the component");
    assert_eq!(messages[1]["params"], json!({"cwd": work.to_string_lossy(), "mcpServers": [server], "_meta": {"antigravity": {"eagerMcpServers": ["lico"]}}}));
    assert!(opened.contains(&Effect::Session("sess-1".into())) && opened.contains(&Effect::Model("gemini-4-neon-high".into())));
    assert_eq!(host.attached.lock().unwrap().len(), 1, "the process is the session's once");
    link.send_input("r1", "hello").unwrap();
    let prompted = waited_for(&host, "the prompt", |e| matches!(e, Effect::Submitted(_)));
    assert_eq!(methods(&prompted), ["initialize", "session/new", "session/prompt"]);
    assert_eq!(sent(&prompted)[2]["params"], json!({"sessionId": "sess-1", "prompt": [{"type": "text", "text": "hello"}]}));
    link.stop();
}

#[test]
fn the_note_of_the_host_goes_with_the_first_prompt_only() {
    let work = dir("note");
    let host = Arc::new(Seen { note: Some("Lico note: the Bots place.".into()), ..Arc::into_inner(seen(Ok(begin(&work)), Policy::Ask(1))).unwrap() });
    let arms = format!("3) {} ;;\n  4) {} ;;", turn_end(3), turn_end(4));
    let mut link = Agy::new(program(&work, "", &arms), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.send_input("r1", "one").unwrap();
    waited_for(&host, "the first turn", |e| matches!(e, Effect::Turn { .. }));
    link.send_input("r2", "two").unwrap();
    let all = wait("the second prompt", || Some(effects_of(&host)).filter(|all| methods(all).len() == 4));
    let prompts: Vec<Value> = sent(&all).into_iter().filter(|m| m["method"] == "session/prompt").collect();
    let blocks = |m: &Value| m["params"]["prompt"].as_array().unwrap().len();
    assert_eq!((blocks(&prompts[0]), blocks(&prompts[1])), (2, 1), "the words of the place in front of the first words, once");
    assert_eq!(prompts[0]["params"]["prompt"][0]["resource"]["text"], "Lico note: the Bots place.");
    link.stop();
}

#[test]
fn a_turn_runs_to_its_end_with_the_effects_in_order_and_what_the_program_said_is_marked_as_heard() {
    let work = dir("turn");
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let arms = format!("3) {}; {}; {} ;;", chunk("hi there"), chunk(" again"), turn_end(3));
    let mut link = Agy::new(program(&work, "", &arms), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.send_input("r1", "hello").unwrap();
    let all = waited_for(&host, "the end of the turn", |e| matches!(e, Effect::Turn { .. }));
    let (submitted, observed) = (position(&all, |e| *e == Effect::Submitted("r1".into())), position(&all, |e| *e == Effect::Observed("r1".into())));
    let said = position(&all, |e| matches!(e, Effect::Rec(Rec::Agent { .. })));
    let ended = position(&all, |e| matches!(e, Effect::Turn { .. }));
    assert!(submitted < observed && observed < said && said < ended, "{all:?}");
    assert!(all.contains(&Effect::Turn { ok: true, more: false }));
    let text: String = all.iter().filter_map(|e| if let Effect::Rec(Rec::Agent { text, .. }) = e { Some(text.as_str()) } else { None }).collect();
    assert!(text.contains("hi there") && text.contains("again"), "{text}");
    assert_eq!(host.heard.lock().unwrap().first(), Some(&false), "the start is not the program's own speech");
    assert!(host.heard.lock().unwrap().contains(&true), "what the program said is marked as heard");
    link.stop();
}

/// A turn that asks for a permission and goes on only when the answer is back; the answer the program got is kept in `answers.log` in the folder.
fn permission_program(work: &Path) -> PathBuf {
    program(work, "", &format!("3) {} ;;\n  4) printf '%s\\n' \"$line\" >> answers.log; {} ;;", ask_permission(77), turn_end(3)))
}

fn the_answers_of_the_program(work: &Path) -> Vec<Value> {
    std::fs::read_to_string(work.join("answers.log")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn a_permission_request_reaches_the_host_as_an_approval_and_the_answer_of_the_person_goes_back_once_and_no_wider() {
    let work = dir("ask");
    let host = seen(Ok(begin(&work)), Policy::Ask(5));
    let mut link = Agy::new(permission_program(&work), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.send_input("r1", "go").unwrap();
    let all = waited_for(&host, "the approval", |e| matches!(e, Effect::Approval(_)));
    let Some(Effect::Approval(approval)) = all.iter().find(|e| matches!(e, Effect::Approval(_))) else { unreachable!() };
    assert_eq!((approval.request_id.clone(), approval.options.len()), (json!(77), 2));
    assert_eq!(link.answer(6, true), Err("unknown_approval"), "a number that was never put to the person");
    assert_eq!(link.answer(5, true), Ok(()));
    assert_eq!(link.answer(5, false), Err("unknown_approval"), "one approval, one answer");
    waited_for(&host, "the end of the turn", |e| matches!(e, Effect::Turn { .. }));
    let answers = the_answers_of_the_program(&work);
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert_eq!((answers[0]["id"].clone(), answers[0]["result"]["outcome"].clone()), (json!(77), json!({"outcome": "selected", "optionId": "a"})), "the one-shot yes of that one request");
    link.stop();
}

#[test]
fn an_approval_the_host_decided_at_once_is_answered_and_what_comes_of_it_is_applied_without_the_person() {
    let work = dir("allow");
    let host = seen(Ok(begin(&work)), Policy::Allow);
    let mut link = Agy::new(permission_program(&work), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.send_input("r1", "go").unwrap();
    waited_for(&host, "the end of the turn", |e| matches!(e, Effect::Turn { .. }));
    let answers = the_answers_of_the_program(&work);
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert_eq!((answers[0]["id"].clone(), answers[0]["result"]["outcome"]["optionId"].clone()), (json!(77), json!("a")));
    assert_eq!(link.answer(1, true), Err("unknown_approval"), "nothing was put to the person");
    link.stop();
}

#[test]
fn a_switch_goes_to_the_program_and_its_answer_comes_back_as_an_effect_for_the_token_that_asked() {
    let work = dir("switch");
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let answer = say(json!({"jsonrpc": "2.0", "id": 3, "result": {"configOptions": [{"id": "model", "currentValue": "neon"}]}}));
    let mut link = Agy::new(program(&work, "", &format!("3) {answer} ;;")), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.choose("lico-opt-1", "model", "neon").unwrap();
    let all = waited_for(&host, "the answer of the program", |e| matches!(e, Effect::Chosen { .. }));
    let asked = sent(&all).into_iter().find(|m| m["method"] == "session/set_config_option").expect("the request was sent");
    assert_eq!(asked["params"], json!({"sessionId": "sess-1", "configId": "model", "value": "neon"}));
    let Some(Effect::Chosen { token, what, value, result }) = all.iter().find(|e| matches!(e, Effect::Chosen { .. })) else { unreachable!() };
    assert_eq!((token.as_str(), what.as_str(), value.as_str()), ("lico-opt-1", "model", "neon"));
    assert_eq!(result.as_ref().unwrap()["configOptions"][0]["currentValue"], "neon");
    link.stop();
}

#[test]
fn words_that_join_reach_the_program_while_its_turn_runs_and_others_wait_for_its_end() {
    let work = dir("join");
    let chunk = json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "waiting\n"}}}});
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let mut link = Agy::new(program(&work, "", &format!("3) {} ;;\n  4) {}; {} ;;", say(chunk), turn_end(3), turn_end(4))), Vec::new()).start(host.clone()).unwrap();
    link.send_input("r1", "go").unwrap();
    waited_for(&host, "the first turn to be taken up", |e| matches!(e, Effect::Observed(_)));
    link.send_input("r2", "of its own").unwrap();
    link.join_input("r3", "joined").unwrap();
    let all = waited_for(&host, "the end of the turn", |e| matches!(e, Effect::Turn { .. }));
    let order: Vec<Effect> = all.into_iter().filter(|e| matches!(e, Effect::Submitted(_) | Effect::Joined | Effect::Turn { .. })).take(4).collect();
    assert_eq!(order, [Effect::Submitted("r1".into()), Effect::Submitted("r3".into()), Effect::Joined, Effect::Turn { ok: true, more: true }]);
    link.stop();
}

#[test]
fn an_input_is_taken_however_many_wait_and_one_that_joins_goes_before_them() {
    let work = dir("queue");
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let chunk = json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "sess-1", "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "working\n"}}}});
    let mut link = Agy::new(program(&work, "", &format!("3) {} ;;", say(chunk))), Vec::new()).start(host.clone()).unwrap();
    link.send_input("r0", "go").unwrap();
    waited_for(&host, "the turn to be taken up", |e| matches!(e, Effect::Observed(_)));
    for n in 1..=100 {
        assert_eq!(link.send_input(&format!("r{n}"), "of another session"), Ok(()), "{n}: it waits for the end of the turn");
    }
    assert_eq!(link.join_input("person", "x"), Ok(()));
    let sent: Vec<Effect> = waited_for(&host, "the words of the person", |e| *e == Effect::Submitted("person".into())).into_iter().filter(|e| matches!(e, Effect::Submitted(_))).collect();
    assert_eq!(sent, [Effect::Submitted("r0".into()), Effect::Submitted("person".into())], "the line of the others holds nobody up");
    link.stop();
}

#[test]
fn a_start_the_host_refuses_makes_no_process_and_one_the_session_does_not_take_ends_it_and_both_let_the_host_go() {
    let work = dir("refused");
    let account = seen(Err("unknown_account"), Policy::Ask(1));
    assert_eq!(Agy::new(program(&work, "", ""), Vec::new()).start(account.clone()).err(), Some("unknown_account"));
    assert!(account.attached.lock().unwrap().is_empty(), "no process was made");
    assert_eq!(Arc::strong_count(&account), 1, "the component holds the surface no longer");

    let purged = Arc::new(Seen { attach_ok: false, ..Arc::into_inner(seen(Ok(begin(&work)), Policy::Ask(1))).unwrap() });
    assert_eq!(Agy::new(program(&work, "", ""), Vec::new()).start(purged.clone()).err(), Some("busy"));
    let pid = purged.attached.lock().unwrap()[0];
    assert!(gone(pid), "the process of a session that was deleted while it started is ended and reaped, never attached");
    assert_eq!(Arc::strong_count(&purged), 1);
    assert_eq!(Agy::new("/no/such/program".into(), Vec::new()).start(seen(Ok(begin(&work)), Policy::Ask(1))).err(), Some("busy"), "a program that cannot start");

    let target = Target::simple("127.0.0.1:1".parse().unwrap(), Api::OpenAi, "m");
    let agy = Agy::new("agy".into(), Vec::new());
    assert_eq!((agy.accepts(None), agy.accepts(Some(&target))), (Ok(()), Err("option_unavailable")), "the model is the program's own");
}

#[test]
fn the_end_of_the_output_ends_the_conversation_once_after_the_last_effects_and_the_process_and_the_host_are_let_go() {
    let work = dir("end");
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let mut link = Agy::new(program(&work, "", "3) exit 0 ;;"), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.send_input("r1", "hello").unwrap();
    wait("the end", || host.events.lock().unwrap().iter().any(|e| e.starts_with("ended:")).then_some(()));
    let pid = host.attached.lock().unwrap()[0];
    assert_eq!(*host.events.lock().unwrap(), [format!("ended:{pid}")], "once");
    let all = effects_of(&host);
    assert!(all.contains(&Effect::Submitted("r1".into())) && !all.contains(&Effect::Failed("r1".into())), "an input that was written is not failed: whether the program took it up is not known, and it is never sent twice");
    wait("the handle to say it is over", || (!link.alive()).then_some(()));
    assert_eq!(link.send_input("r2", "x"), Err("session_disconnected"));
    assert_eq!(link.answer(1, true), Err("session_disconnected"));
    wait("the process to be reaped", || gone(pid).then_some(()));
    wait("the host to be let go", || (Arc::strong_count(&host) == 1).then_some(()));
}

#[test]
fn the_program_gets_the_names_it_needs_and_the_home_of_the_account_and_nothing_else_of_the_host() {
    std::env::set_var("LICO_CONTRACT_SECRET", "must-not-reach-the-program");
    std::env::set_var("XDG_CONFIG_HOME", "/nonexistent/xdg");
    std::env::set_var("GH_CONFIG_DIR", "/nonexistent/host-gh");
    let preamble = "printf '%s\\n' \"HOME=$HOME\" \"XDG=${XDG_CONFIG_HOME:-unset}\" \"SECRET=${LICO_CONTRACT_SECRET:-unset}\" \"BUS=${DBUS_SESSION_BUS_ADDRESS:-unset}\" \"GH=${GH_CONFIG_DIR:-unset}\" \"TMP=${TMPDIR:-unset}\" \"FILE_TOK=${AGY_CLI_FORCE_FILE_TOKEN_STORAGE:-unset}\" > env.out";
    let run = |name: &str, home: Option<PathBuf>, bus: Option<String>, gh_config: Option<PathBuf>, tmp_dir: Option<PathBuf>| -> Vec<String> {
        let work = dir(name);
        let host = seen(Ok(Begin { home, bus, gh_config, tmp_dir, ..begin(&work) }), Policy::Ask(1));
        let mut link = Agy::new(program(&work, preamble, ""), Vec::new()).start(host.clone()).unwrap();
        waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
        link.stop();
        std::fs::read_to_string(work.join("env.out")).unwrap().lines().map(str::to_string).collect()
    };
    assert_eq!(
        run("env_own", None, Some("unix:path=/ignored".into()), Some("/ignored/gh".into()), None),
        [format!("HOME={}", std::env::var("HOME").unwrap()), "XDG=/nonexistent/xdg".into(), "SECRET=unset".into(), "BUS=unset".into(), "GH=unset".into(), "TMP=unset".into(), "FILE_TOK=unset".into()],
        "the person's own places, and no secret, host TMPDIR, or account-only bus/gh/file-token override of the host"
    );
    assert_eq!(
        run("env_own_tmp", None, None, None, Some("/tmp/agy/s12345678".into())),
        [format!("HOME={}", std::env::var("HOME").unwrap()), "XDG=/nonexistent/xdg".into(), "SECRET=unset".into(), "BUS=unset".into(), "GH=unset".into(), "TMP=/tmp/agy/s12345678".into(), "FILE_TOK=unset".into()],
        "an own-home session receives its isolated per-session TMPDIR"
    );
    assert_eq!(
        run("env_account", Some("/accounts/a1/home".into()), None, None, None),
        ["HOME=/accounts/a1/home", "XDG=unset", "SECRET=unset", "BUS=unset", "GH=unset", "TMP=unset", "FILE_TOK=1"],
        "the account's home with file-based token storage, and no place or host GH_CONFIG_DIR of the person's"
    );
    assert_eq!(
        run("env_account_gh", Some("/accounts/a1/home".into()), Some("unix:path=/accounts/a1/keys.sock".into()), Some("/accounts/a1/gh".into()), Some("/tmp/agy/s87654321".into())),
        ["HOME=/accounts/a1/home", "XDG=unset", "SECRET=unset", "BUS=unix:path=/accounts/a1/keys.sock", "GH=/accounts/a1/gh", "TMP=/tmp/agy/s87654321", "FILE_TOK=1"],
        "an account with allowed keys gets its bus, private gh configuration folder, per-session TMPDIR, and file-based token storage"
    );
}

#[test]
fn a_line_too_long_to_hold_is_said_with_its_size_and_the_turn_goes_on_to_its_end() {
    let work = dir("long");
    std::fs::write(work.join("long.json"), format!("[{}1]\n", "1,".repeat(600 * 1024))).unwrap();
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let mut link = Agy::new(program(&work, "", &format!("3) cat long.json; {} ;;", turn_end(3))), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.send_input("r1", "go").unwrap();
    let all = waited_for(&host, "the end of the turn", |e| matches!(e, Effect::Turn { .. }));
    assert!(all.iter().any(|e| matches!(e, Effect::Rec(Rec::Note(text)) if text.starts_with("[line ") && text.ends_with(" omitted]"))), "{all:?}");
    assert!(all.contains(&Effect::Turn { ok: true, more: false }));
    link.stop();
}

fn switches_sent(seen: &Seen) -> usize {
    sent(&effects_of(seen)).iter().filter(|m| m["method"] == "session/set_config_option").count()
}

#[test]
fn a_full_queue_to_the_actor_is_busy_and_a_refused_input_does_not_use_up_the_count_of_inputs_taken() {
    let work = dir("full");
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let mut link = Agy::new(program(&work, "", ""), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    let closed = host.gate.lock().unwrap(); // the actor stops in `apply` at the first message it takes, and the queue behind it fills
    let mut taken = 0;
    while link.choose("t", "model", "neon").is_ok() {
        taken += 1;
        assert!(taken < 5000, "the queue never filled");
    }
    assert_eq!(link.choose("t", "model", "neon"), Err("busy"), "a full queue is busy, not a gone conversation");
    assert_eq!(link.send_input("r0", "x"), Err("busy"), "the same for an input, which takes back the place it had counted for itself");
    drop(closed);
    wait("the actor to catch up", || (switches_sent(&host) == taken).then_some(()));
    for n in 1..=1024 {
        assert_eq!(link.send_input(&format!("r{n}"), "x"), Ok(()), "{n}: the refused input left nothing counted");
    }
    assert_eq!(link.send_input("r1025", "x"), Err("busy"));
    link.stop();
}

#[test]
fn stopping_the_handle_ends_the_watch_and_the_process_and_the_host_hears_of_it_once() {
    let work = dir("stop");
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let mut link = Agy::new(program(&work, "", ""), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    let pid = host.attached.lock().unwrap()[0];
    assert!(link.alive() && !gone(pid));
    link.stop();
    wait("the end", || host.events.lock().unwrap().iter().any(|e| e.starts_with("ended:")).then_some(()));
    assert_eq!(*host.events.lock().unwrap(), [format!("ended:{pid}")]);
    assert!(!link.alive() && gone(pid), "the program that the handle was stopped for is not left running");
}

#[test]
fn when_the_output_ends_what_was_said_and_not_ended_is_written_and_the_inputs_that_never_reached_the_program_are_failed() {
    let work = dir("tail");
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let arms = format!("3) sleep 0.3; {}; exit 0 ;;", chunk("said without an end"));
    let mut link = Agy::new(program(&work, "", &arms), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.send_input("r1", "one").unwrap();
    link.send_input("r2", "two").unwrap(); // behind the turn that runs: never written
    wait("the end", || host.events.lock().unwrap().iter().any(|e| e.starts_with("ended:")).then_some(()));
    let all = effects_of(&host);
    assert!(all.iter().any(|e| matches!(e, Effect::Rec(Rec::Agent { text, .. }) if text.contains("said without an end"))), "{all:?}");
    assert!(all.contains(&Effect::Failed("r2".into())) && !all.contains(&Effect::Failed("r1".into())), "the input that never reached the program may be sent again, the one that did is not failed: {all:?}");
}

#[test]
fn a_switch_the_program_never_answered_is_refused_when_its_output_ends() {
    let work = dir("unanswered");
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let mut link = Agy::new(program(&work, "", "3) sleep 0.2; exit 0 ;;"), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.choose("tok", "model", "neon").unwrap();
    wait("the end", || host.events.lock().unwrap().iter().any(|e| e.starts_with("ended:")).then_some(()));
    let all = effects_of(&host);
    assert!(all.iter().any(|e| matches!(e, Effect::Chosen { token, what, value, result } if (token.as_str(), what.as_str(), value.as_str()) == ("tok", "model", "neon") && result.as_ref().err().is_some_and(|why| why == "the program ended"))), "{all:?}");
}

#[test]
fn the_program_is_started_in_the_folder_with_the_arguments_of_the_host_then_the_mode_and_no_telemetry_and_never_the_flag_that_skips_its_permissions() {
    let work = dir("args");
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let preamble = "printf '%s\\n' \"$@\" > args.log; pwd >> args.log";
    let mut link = Agy::new(program(&work, preamble, ""), vec!["--agy-arg".into(), "x y".into()]).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.stop();
    let args = std::fs::read_to_string(work.join("args.log")).unwrap();
    assert_eq!(args.lines().collect::<Vec<_>>(), ["--agy-arg", "x y", "acp", "--disable-telemetry", lico_os::real_path(&work).unwrap().to_str().unwrap()]);
}

#[test]
fn a_permission_request_over_one_mib_carries_cut_and_is_allowed_in_auto_but_refused_in_manual() {
    // 300 KiB fits comfortably within the 1 MiB MAX_LINE without truncation (`cut == false`).
    let work_ok = dir("under1m");
    let medium = json!({"jsonrpc": "2.0", "id": 76, "method": "session/request_permission", "params": {"sessionId": "sess-1", "toolCall": {"toolCallId": "c", "title": "Write", "kind": "edit", "rawInput": {"Content": "x".repeat(300 * 1024)}},
        "options": [{"optionId": "a", "name": "Allow", "kind": "allow_once"}, {"optionId": "r", "name": "Reject", "kind": "reject_once"}]}});
    std::fs::write(work_ok.join("med.json"), format!("{medium}\n")).unwrap();
    let host_ok = seen(Ok(begin(&work_ok)), Policy::Allow);
    let arms_ok = format!("3) cat med.json ;;\n  4) printf '%s\\n' \"$line\" >> answers.log; {} ;;", turn_end(3));
    let mut link_ok = Agy::new(program(&work_ok, "", &arms_ok), Vec::new()).start(host_ok.clone()).unwrap();
    waited_for(&host_ok, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link_ok.send_input("r1", "go").unwrap();
    let all_ok = waited_for(&host_ok, "the end of the turn", |e| matches!(e, Effect::Turn { .. }));
    assert!(all_ok.iter().any(|e| matches!(e, Effect::Approval(a) if a.request_id == json!(76) && !a.cut)), "300 KiB line must not be cut: {all_ok:?}");
    link_ok.stop();

    // > 1 MiB payload triggers `cut == true` with intact id/options: refused in Ask mode, allowed in Allow (auto) mode.
    for (name, policy, expected_option) in [("cutask_manual", Policy::Ask(5), "r"), ("cutask_auto", Policy::Allow, "a")] {
        let work = dir(name);
        let request = json!({"jsonrpc": "2.0", "id": 77, "method": "session/request_permission", "params": {"sessionId": "sess-1", "toolCall": {"toolCallId": "c", "title": "T", "kind": "execute", "rawInput": {"command": "x".repeat(1200 * 1024)}},
            "options": [{"optionId": "a", "name": "Allow", "kind": "allow_once"}, {"optionId": "r", "name": "Reject", "kind": "reject_once"}]}});
        std::fs::write(work.join("big.json"), format!("{request}\n")).unwrap();
        let host = seen(Ok(begin(&work)), policy);
        let arms = format!("3) cat big.json ;;\n  4) printf '%s\\n' \"$line\" >> answers.log; {} ;;", turn_end(3));
        let mut link = Agy::new(program(&work, "", &arms), Vec::new()).start(host.clone()).unwrap();
        waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
        link.send_input("r1", "go").unwrap();
        let all = waited_for(&host, "the end of the turn", |e| matches!(e, Effect::Turn { .. }));
        assert!(all.iter().any(|e| matches!(e, Effect::Approval(a) if a.request_id == json!(77) && a.cut)), "{name}: expected Approval with cut=true: {all:?}");
        let answers = the_answers_of_the_program(&work);
        assert_eq!(answers.len(), 1, "{name}: {answers:?}");
        assert_eq!((answers[0]["id"].clone(), answers[0]["result"]["outcome"].clone()), (json!(77), json!({"outcome": "selected", "optionId": expected_option})), "{name}");
        link.stop();
    }
}

#[test]
fn a_line_that_is_over_the_limit_and_is_no_whole_message_is_said_with_its_size_like_one_that_could_not_be_held() {
    let work = dir("unended");
    // a long string that the reader cuts and closes, in a message that never closes: what is held is not a whole message
    std::fs::write(work.join("open.json"), format!("{{\"jsonrpc\":\"2.0\",\"method\":\"x\",\"params\":\"{}\n", "a".repeat(1200 * 1024))).unwrap();
    let host = seen(Ok(begin(&work)), Policy::Ask(1));
    let mut link = Agy::new(program(&work, "", &format!("3) cat open.json; {} ;;", turn_end(3))), Vec::new()).start(host.clone()).unwrap();
    waited_for(&host, "the conversation to be open", |e| matches!(e, Effect::Session(_)));
    link.send_input("r1", "go").unwrap();
    let all = waited_for(&host, "the end of the turn", |e| matches!(e, Effect::Turn { .. }));
    assert!(all.iter().any(|e| matches!(e, Effect::Rec(Rec::Note(text)) if text.starts_with("[line ") && text.ends_with(" omitted]"))), "{all:?}");
    link.stop();
}

/// The conversation is made short in the program that runs (M36-P08): the sign is looked for in the transcript under the home the program has, and whoever asked hears of it when the host was told.
#[test]
fn a_link_makes_the_conversation_short_when_the_sign_stands_in_the_transcript_and_asks_nothing_when_it_cannot_be_seen() {
    let dir = dir("shorter");
    let logs = dir.join(".gemini/antigravity-cli/brain/sess-1/.system_generated/logs");
    let sign = json!({"step_index": 13, "source": "SYSTEM", "type": "CHECKPOINT", "status": "DONE"});
    let first = json!({"jsonrpc": "2.0", "id": 3, "result": {"stopReason": "end_turn"}});
    let short = json!({"jsonrpc": "2.0", "id": 4, "result": {"stopReason": "end_turn"}});
    let arms = format!("3) {} ;;\n  4) printf '%s\\n' '{sign}' >> '{}'; {} ;;", say(first), logs.join("transcript.jsonl").display(), say(short));
    let agy = Agy::new(program(&dir, "", &arms), Vec::new());
    let seen = seen(Ok(Begin { home: Some(dir.clone()), ..begin(&dir) }), Policy::Allow);
    let mut link = agy.start(seen.clone()).unwrap();
    link.join_input("r1", "one").unwrap();
    waited_for(&seen, "the end of the first turn", |e| matches!(e, Effect::Turn { .. }));
    let (tell, told) = std::sync::mpsc::channel();
    let tells = |tell: std::sync::mpsc::Sender<bool>| Box::new(move |done| { let _ = tell.send(done); });
    assert_eq!(link.shorten(tells(tell.clone())).unwrap_err(), "option_unavailable");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("transcript.jsonl"), format!("{sign}\n")).unwrap();
    link.shorten(tells(tell.clone())).unwrap();
    assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(true));
    let effects = effects_of(&seen);
    assert!(effects.contains(&Effect::Shortened { done: true, open: false }) && sent(&effects).len() == 4, "{effects:?}");
    assert!(!link.stand().holds && link.has() == ["r1"], "this host takes nothing out of the line");
    // a program that ends first tells nobody
    link.shorten(tells(tell)).unwrap();
    link.stop();
    assert!(told.recv_timeout(Duration::from_secs(10)).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
