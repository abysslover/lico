//! Unit tests for `broadcast` (`M33-P74`): target filtering, archived/sender exclusion, busy -> held,
//! `include_disconnected` -> skipped, strict per-request human approval for MCP and `SO_PEERCRED` IPC,
//! `keep: true` refusal, live re-evaluation on approval, and zero Call Room creation.

use super::*;
use crate::core;
use crate::handoff::Scratch;
use crate::session::{Session, State};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

struct Harness {
    _scratch: Scratch,
    shared: Arc<Shared>,
    receivers: std::collections::HashMap<String, mpsc::Receiver<String>>,
    held: Arc<AtomicUsize>,
    win: Mutex<Window>,
}

impl Harness {
    fn new(tag: &str) -> Self {
        let scratch = Scratch::new(tag);
        let shared = crate::test_shared::shared(&scratch.0);
        Self {
            _scratch: scratch,
            shared,
            receivers: std::collections::HashMap::new(),
            held: Arc::default(),
            win: Mutex::new(Window::default()),
        }
    }

    fn add(&mut self, id: &str, name: &str, provider: &'static str, cwd: Option<&str>, state: State) {
        let mut s = Session::new(id.into(), true, &self.shared.cfg.log_dir, 200, 20);
        s.provider = provider;
        s.state = state;
        s.settings.name = Some(name.into());
        s.settings.cwd = cwd.map(str::to_string);
        let (tx, rx) = mpsc::sync_channel(16);
        s.input_tx = Some(tx);
        self.shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s)));
        self.receivers.insert(id.into(), rx);
    }

    fn set_busy(&self, id: &str, busy: bool) {
        core::find(&self.shared, id).unwrap().lock().unwrap().busy = busy;
    }

    fn set_archived(&self, id: &str) {
        let s = core::find(&self.shared, id).unwrap();
        let mut g = s.lock().unwrap();
        g.codex_thread = Some(format!("conv-{id}"));
        let provider = g.provider;
        let conv = g.codex_thread.clone().unwrap();
        drop(g);
        let state_dir = self.shared.cfg.registry_dir.parent().unwrap();
        crate::chats::archived::open(state_dir);
        crate::chats::archived::set(state_dir, provider, &conv, true).unwrap();
    }

    fn delivered(&self, id: &str) -> Vec<String> {
        let Some(rx) = self.receivers.get(id) else { return Vec::new() };
        let mut out = Vec::new();
        while let Ok(line) = rx.try_recv() {
            if let Some(hex) = line.split_whitespace().nth(2) {
                if let Some(bytes) = lico_util::hex::unhex(hex) {
                    if let Ok(text) = String::from_utf8(bytes) {
                        out.push(text);
                    }
                }
            }
        }
        out
    }

    fn decide(&self, caller: &str, id: i64, answer: &str, keep: bool) -> Reply {
        let generation = core::find(&self.shared, caller).unwrap().lock().unwrap().generation as i64;
        crate::input::approval_answer(&self.shared, caller, generation, id, answer, keep)
    }
}

const S1: &str = "s1000000000000001";
const S2: &str = "s2000000000000002";
const S3: &str = "s3000000000000003";
const S4: &str = "s4000000000000004";
const S5: &str = "s5000000000000005";
const S6: &str = "s6000000000000006";

#[test]
fn human_broadcast_filters_archived_provider_prefix_handles_busy_held_and_disconnected_skipped_without_call_rooms() {
    let mut h = Harness::new("bcast_human");
    h.add(S1, "Alpha", "claude", Some("/proj/a"), State::Running);
    h.add(S2, "BetaBusy", "codex", Some("/proj/a/sub"), State::Running);
    h.add(S3, "GammaArchived", "agy", Some("/proj/a"), State::Running);
    h.add(S4, "DeltaDisc", "claude", Some("/proj/a"), State::Disconnected);
    h.add(S5, "OtherProj", "claude", Some("/proj/b"), State::Running);
    h.add(S6, "LocalModel", "local", Some("/proj/a"), State::Running);
    h.set_busy(S2, true);
    h.set_archived(S3);

    let req = json!({
        "op": "transfer.broadcast",
        "text": "Stage 2 is live!\n---\nCheck paths.",
        "folder_prefix": "/proj/a/",
        "include_disconnected": true
    })
    .as_object()
    .cloned()
    .unwrap();
    let rep = ipc_broadcast(&h.shared, &req, None).unwrap();
    assert_eq!(rep["status"], "sent");
    assert_eq!(rep["total"], 3, "Alpha + BetaBusy + DeltaDisc; excludes archived, /proj/b, and local: {rep:?}");
    assert_eq!(rep["sent"], 2);
    assert_eq!(rep["held"], 1);
    assert_eq!(rep["skipped"], 1);
    assert_eq!(rep["failed"], 0);

    let targets = rep["targets"].as_array().unwrap();
    let by_id = |id: &str| targets.iter().find(|t| t["id"] == id).unwrap();
    assert_eq!(by_id(S1)["delivery"], "inline");
    assert!(by_id(S1).get("held").is_none());
    assert_eq!(by_id(S2)["delivery"], "inline");
    assert_eq!(by_id(S2)["held"], true);
    assert_eq!(by_id(S2)["busy"], true);
    assert_eq!(by_id(S4)["skipped"], true);
    assert_eq!(by_id(S4)["reason"], "session_disconnected");

    let alpha_msgs = h.delivered(S1);
    assert_eq!(alpha_msgs.len(), 1);
    assert!(alpha_msgs[0].contains("| broadcast |"), "{}", alpha_msgs[0]);
    assert!(alpha_msgs[0].contains("Stage 2 is live!\n---\nCheck paths."), "{}", alpha_msgs[0]);
    assert!(h.delivered(S2).is_empty(), "busy recipient queues deferred instead of injecting mid-turn");
    assert_eq!(core::find(&h.shared, S2).unwrap().lock().unwrap().peer_turn.deferred_replies.len(), 1);
    assert!(h.delivered(S3).is_empty(), "archived session never receives broadcast");
    assert!(h.delivered(S5).is_empty(), "outside folder_prefix excluded");
    assert!(h.delivered(S6).is_empty(), "local non-participant session excluded");
    assert!(crate::call_room::status_json(&h.shared).as_array().unwrap().is_empty(), "broadcast must never spawn Call Rooms");
}

#[test]
fn agent_broadcast_always_requires_approval_ignores_agent_talk_and_refuses_keep_and_reevaluates_live() {
    let mut h = Harness::new("bcast_agent_approval");
    // Turn agent_talk ON explicitly — broadcast MUST STILL require per-request approval!
    crate::host_settings::update_settings(
        &h.shared.cfg.handoff_dir,
        crate::host_settings::Patch { agent_talk: Some(true), ..Default::default() },
    )
    .unwrap();
    assert!(crate::pending::unasked(&h.shared), "agent_talk is enabled");

    h.add(S1, "Sender", "claude", Some("/proj/x"), State::Running);
    h.add(S2, "WorkerOne", "codex", Some("/proj/x"), State::Running);
    h.add(S3, "WorkerTwo", "agy", Some("/proj/x"), State::Running);

    let body = "Begin Stage 2 now\n---\nLiteral separator in body";
    let res = ask_from_agent_with(&h.shared, S1, body, &Options::default(), &h.win, Instant::now(), &h.held).unwrap();
    assert_eq!(res["status"], "pending");
    let id = res["approval_id"].as_i64().unwrap();
    assert_eq!(res["target_count"], 2);
    assert_eq!(res["targets_preview"], json!(["WorkerOne", "WorkerTwo"]));
    assert!(h.delivered(S2).is_empty() && h.delivered(S3).is_empty(), "nothing delivered before approval");

    // Full text via approval.text shows recipient header + exact body
    let gen = core::find(&h.shared, S1).unwrap().lock().unwrap().generation as i64;
    let page = crate::pending::text_page(&h.shared, S1, gen, id, 0, crate::pending::PAGE).unwrap();
    let shown = page["text"].as_str().unwrap();
    assert!(shown.contains("Broadcast to 2 active sessions: WorkerOne") && shown.contains(body), "{shown}");

    // keep: true ("Always allow") MUST be refused with bad_request!
    assert_eq!(h.decide(S1, id, "allow", true), Err("bad_request"));

    // Archive WorkerTwo BEFORE the person approves -> live re-evaluation must exclude it!
    h.set_archived(S3);

    let approved = h.decide(S1, id, "allow", false).unwrap();
    assert_eq!(approved["outcome"], "done");

    // WorkerOne received exact body (NOT the approval header); WorkerTwo (archived) received nothing; Sender excluded
    let w1 = h.delivered(S2);
    assert_eq!(w1.len(), 1);
    assert!(w1[0].contains("| broadcast |"), "{}", w1[0]);
    assert!(w1[0].contains(body), "{}", w1[0]);
    assert!(!w1[0].contains("Broadcast to 2 active sessions:"), "must deliver exact body, not card header: {}", w1[0]);
    assert!(h.delivered(S3).is_empty(), "newly archived session excluded at approval time");
    assert!(crate::call_room::status_json(&h.shared).as_array().unwrap().is_empty(), "no Call Room created");

    // Caller receives structured JSON summary via pending::notify
    let notices = h.delivered(S1);
    assert_eq!(notices.len(), 1);
    let (_, notice_body) = notices[0].split_once('\n').unwrap();
    let json_str = notice_body.strip_prefix("approved and done: ").expect(notice_body);
    let summary: Value = serde_json::from_str(json_str).unwrap();
    assert_eq!(summary["status"], "sent");
    assert_eq!(summary["total"], 1);
    assert_eq!(summary["sent"], 1);
    assert_eq!(summary["targets"][0]["id"], S2);
}

#[test]
fn denied_agent_broadcast_delivers_nothing_and_notifies_sender() {
    let mut h = Harness::new("bcast_deny");
    h.add(S1, "Sender", "claude", Some("/proj/x"), State::Running);
    h.add(S2, "Worker", "codex", Some("/proj/x"), State::Running);
    let res = ask_from_agent_with(&h.shared, S1, "hello all", &Options::default(), &h.win, Instant::now(), &h.held).unwrap();
    let id = res["approval_id"].as_i64().unwrap();
    let denied = h.decide(S1, id, "deny", false).unwrap();
    assert_eq!(denied["outcome"], "declined");
    assert!(h.delivered(S2).is_empty());
    let notices = h.delivered(S1);
    assert_eq!(notices.len(), 1);
    assert!(notices[0].contains("declined: the person did not allow this broadcast to 1 active session."), "{}", notices[0]);
}

#[test]
fn unix_socket_transfer_broadcast_from_agent_peer_cannot_bypass_approval() {
    let mut h = Harness::new("bcast_peercred");
    h.add(S1, "SenderAgent", "agy", Some("/proj/x"), State::Running);
    h.add(S2, "PeerWorker", "claude", Some("/proj/x"), State::Running);
    // Mark current test process PID as S1's agent_pid so SO_PEERCRED identifies us as S1
    core::find(&h.shared, S1).unwrap().lock().unwrap().agent_pid = std::process::id();

    let (server, mut client) = lico_os::unix::net::UnixStream::pair().unwrap();
    let shared_bg = Arc::clone(&h.shared);
    let handle = std::thread::spawn(move || crate::ipc::connection(server, shared_bg));

    let mut reader = BufReader::new(client.try_clone().unwrap());
    writeln!(client, "{}", json!({"op": "transfer.broadcast", "text": "via cli inside agent", "id": "b1"})).unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let rep: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(rep["ok"], 1, "{rep}");
    assert_eq!(rep["status"], "pending", "agent CLI over socket must queue approval, never auto-send: {rep}");
    assert_eq!(rep["target_count"], 1);
    assert!(h.delivered(S2).is_empty(), "nothing sent until approved");

    // Spoofing unknown `from` field is refused by valid_request
    writeln!(client, "{}", json!({"op": "transfer.broadcast", "text": "spoof", "from": S2, "id": "b2"})).unwrap();
    line.clear();
    reader.read_line(&mut line).unwrap();
    let spoof: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(spoof["ok"], 0);
    assert_eq!(spoof["error"], "bad_request");

    drop(reader);
    drop(client);
    handle.join().unwrap();
}
