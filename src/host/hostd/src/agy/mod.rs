//! The adapter of the session kind `agy` (M25; the program, the protocol and the mapping are the component `lico-agy` since M28-P06g): Antigravity's command line program run as
//! `agy acp` as a session of its own. What is left here is what only the host can do: the driver that plugs the component into the driver port (`driver.rs`), the surface through which
//! the component reaches one session (`HostSurface`: what a start needs, the process that becomes the session's, the note of the place, the effects of a turn applied under one lock of the
//! session, the end of the process) and the tool `bot` of one start (`bot_server`, `ToolKey`). It is registered once by the host after its arguments are read; no hub names it.
//!
//! A permission request is put to the person as an approval of the session (the session's mode `default`), or answered with the one-shot yes at once and said in the transcript (the mode
//! `auto`, the host's own default for every session); an answer is never wider than one request. In the mode `default` the program asks for the tools of Lico and for every command, `ls` too
//! (measured with agy 1.6.4); a request for a tool of Lico, or for a command that only reads the folder of the session, is no question for the person and is answered like in `auto` (M33-P22).

use lico_agy::{Agy, Applied, Approval, Begin, Effect, Rec, Surface, Wire, SERVER};
use lico_driver::{Driver, Link, Opaque, Target};
use serde_json::{json, Value};
use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::core::Shared;
use crate::session::{InputState, Session, State, MAX_APPROVALS};

/// How a note to `agy` begins: the reader of its store knows the note by it.
pub(crate) const AGY_NOTE_HEAD: &str = "Lico note (it replaces any earlier Lico note):";

/// The key of the tool connection of one start of the program (M25-P40). It ends with the start, wherever the start ends: a refusal on the way (the surface is dropped by the component), or the end of the
/// process (the surface is dropped with the actor, after the process is reaped).
struct ToolKey(String);

impl Drop for ToolKey {
    fn drop(&mut self) {
        crate::tools::release(&self.0);
    }
}

/// The tool server for this start of the program (M25-P40, M31-P06b): a limited key, and the server entry that makes the program start `mcp-stdio` of this very executable with the file of the key. The host
/// answers the permission the program asks for such a tool by itself (`asks_nothing`), so the key reaches only the tools of talk and, for a session that is offered them, `bot` and `decision` (`mcp::Reach::Limited`; the host
/// decides for each request). Nothing when the executable is not where the host started from, or when no key can be made: the start then goes on as it did before, and the note names no tool.
fn lico_server(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>) -> Option<(ToolKey, Value)> {
    let (id, generation) = {
        let s = session.lock().unwrap();
        (s.id.clone(), s.generation)
    };
    let program = shared.cfg.job_bin.to_str().filter(|p| std::path::Path::new(p).is_absolute() && std::path::Path::new(p).is_file())?;
    let grant = crate::tools::issue_limited(shared, &id, generation).ok()?;
    let key = ToolKey(grant.key);
    let file = grant.path.to_str()?;
    Some((key, json!({"name": SERVER, "command": program, "args": ["mcp-stdio", file], "env": []})))
}

/// Whether the person has nothing to decide in this request (M33-P22): the tool is one of Lico's own, which the host decides for each call by itself, or the command only reads the folder of the session.
fn asks_nothing(approval: &Approval, session: &Session, shared: &Shared) -> bool {
    let own = |tool: &str| crate::mcp::TALK_TOOLS.contains(&tool) || tool == crate::mcp::DECISION_TOOL;
    if approval.tool.strip_prefix("mcp_").and_then(|t| t.strip_prefix(SERVER)).and_then(|t| t.strip_prefix('_')).is_some_and(own) {
        return true;
    }
    let folder = session.settings.cwd.as_ref().map_or_else(|| shared.cfg.workspace_root.join(&session.id), PathBuf::from);
    approval.tool == "run_command" && approval.command.as_deref().is_some_and(|line| lico_agy::only_reads(line, &folder))
}

/// The home of the account a session is bound to, none for the places of the person. An account that was removed under a session is refused: no program is started in another home.
fn home_of(shared: &Shared, account: Option<&str>) -> Result<Option<PathBuf>, &'static str> {
    account.map(|id| crate::accounts::of(shared).lock().unwrap().homes(id).map(|homes| homes.home).ok_or("unknown_account")).transpose()
}

/// The component `lico-agy` on the driver port: the two downcasts of the host's handles, and the surface of the session.
pub struct Port {
    agy: Arc<Agy>,
    kind: &'static str,
}

impl Port {
    pub fn new(program: PathBuf, args: Vec<String>) -> Port {
        Port { agy: Arc::new(Agy::new(program, args)), kind: "agy" }
    }

    /// A driver of another kind name (a test registers its own, so that tests do not share one).
    #[cfg(test)]
    fn with_kind(program: PathBuf, args: Vec<String>, kind: &'static str) -> Port {
        Port { agy: Arc::new(Agy::new(program, args)), kind }
    }
}

impl Driver for Port {
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn accepts(&self, target: Option<&Target>) -> Result<(), &'static str> {
        self.agy.accepts(target)
    }

    fn takes_folder(&self) -> bool {
        true
    }

    fn start(&self, shared: &Opaque, session: &Opaque) -> Result<Box<dyn Link>, &'static str> {
        let shared: Arc<Shared> = shared.clone().downcast().map_err(|_| "bad_request")?;
        let session: Arc<Mutex<Session>> = session.clone().downcast().map_err(|_| "bad_request")?;
        self.agy.start(Arc::new(HostSurface { shared, session, agy: self.agy.clone(), tool: Mutex::new(None) }))
    }

    fn take_over(&self, shared: &Opaque, session: &Opaque, pid: u32, said: &Value, input: File, output: File) -> Result<Box<dyn Link>, &'static str> {
        let shared: Arc<Shared> = shared.clone().downcast().map_err(|_| "bad_request")?;
        let session: Arc<Mutex<Session>> = session.clone().downcast().map_err(|_| "bad_request")?;
        let tool = said["host"].as_str().map(|key| ToolKey(key.to_string()));
        let home = home_of(&shared, session.lock().unwrap().account.as_deref()).unwrap_or(None);
        self.agy.take_over(Arc::new(HostSurface { shared, session, agy: self.agy.clone(), tool: Mutex::new(tool) }), pid, said, home, input, output)
    }
}

/// One session of the host, as the component reaches it. It owns the key of the tool of this start (`tool`), so the key ends when the component lets the surface go.
struct HostSurface {
    shared: Arc<Shared>,
    session: Arc<Mutex<Session>>,
    agy: Arc<Agy>,
    tool: Mutex<Option<ToolKey>>,
}

impl Surface for HostSurface {
    fn begin(&self) -> Result<Begin, &'static str> {
        if self.session.lock().unwrap().purged {
            return Err("busy"); // a deleted session gets no workspace and no process
        }
        let workspace = crate::folders::working_dir(&self.shared, &self.session)?;
        let stored = self.session.lock().unwrap().to_open();
        let account = self.session.lock().unwrap().account.clone();
        let home = home_of(&self.shared, account.as_deref())?;
        let servers = match lico_server(&self.shared, &self.session) {
            Some((key, server)) => {
                *self.tool.lock().unwrap() = Some(key); // a refusal from here to the end of the process drops the surface, and the key ends with it
                vec![server]
            }
            None => Vec::new(),
        };
        let session = self.session.lock().unwrap().id.clone();
        let extra = account.as_deref().map(|id| crate::account_keys::given(&self.shared, id)).unwrap_or_default();
        let bus = extra.iter().find(|(k, _)| *k == "DBUS_SESSION_BUS_ADDRESS").map(|(_, v)| v.clone());
        let gh_config = extra.iter().find(|(k, _)| *k == "GH_CONFIG_DIR").map(|(_, v)| PathBuf::from(v));
        let tmp_dir = crate::session_tmp::prepare(&self.shared, "agy", &session);
        Ok(Begin { workspace, stored, home, bus, gh_config, tmp_dir, servers, session, client_version: env!("CARGO_PKG_VERSION") })
    }

    fn attach(&self, pid: u32) -> bool {
        let mut s = self.session.lock().unwrap();
        if s.purged {
            return false;
        }
        s.agent_pid = pid;
        s.process_group = true;
        s.provider = "agy";
        true
    }

    /// Tells a session in a folder where the person decides (`decision` tool on the Dashboard).
    fn note(&self) -> Option<String> {
        let id = self.session.lock().unwrap().id.clone();
        let offered = self.tool.lock().unwrap().is_some() && crate::hooks::offers_tool(&self.shared, &id, "decision");
        offered.then(|| format!("{AGY_NOTE_HEAD} {}", lico_board::asked_in_text::start_words(&format!("mcp_{SERVER}_decision"))))
    }

    /// Applies what the conversation decided to the session, in order, under one lock of it. A process that is not the session's any more (a close, a purge, a resume after it) changes nothing.
    fn apply(&self, wire: &Wire, pid: u32, heard: bool, effects: Vec<Effect>) -> Applied {
        let mut done = Applied::default();
        let mut asked_of = None;
        let mut peer_done = Vec::new();
        let mut used = Vec::new(); // what the turns that ended used: no record of the program says it, so it is added to the sums of the day (M33-P21)
        let mut limits_of = None; // the conversation is open or a turn is over: the program is asked what is left (M31-P16)
        let mut turn_ended: Option<(String, Option<String>, Option<String>)> = None;
        let (mut began, mut rests) = (None, None);
        {
            let mut s = self.session.lock().unwrap();
            if s.agent_pid != pid {
                return done;
            }
            if heard {
                s.heard();
            }
            for effect in effects {
                match effect {
                    Effect::Send(message) => wire.send(&message),
                    Effect::Rec(Rec::Note(text)) => s.append(text.into_bytes()),
                    Effect::Rec(Rec::Agent { raw, text }) => {
                        s.peer_turn.push_line(&raw);
                        s.append(text.into_bytes());
                    }
                    Effect::Submitted(request_id) => s.advance_input(&request_id, InputState::Submitted),
                    Effect::Observed(request_id) => {
                        wire.taken(&request_id);
                        s.advance_input(&request_id, InputState::Observed);
                        began = Some(s.id.clone());
                    }
                    Effect::Failed(request_id) => {
                        wire.taken(&request_id);
                        s.advance_input(&request_id, InputState::Failed);
                    }
                    Effect::Unsent(request_id) => {
                        wire.taken(&request_id);
                        wire.turn_ended();
                    }
                    Effect::Session(id) => {
                        s.holds(&id);
                    }
                    Effect::Model(model) => s.model = Some(model),
                    Effect::Usage { input, again, output } => crate::tokens::observe_agy(&s.id, input, again, output),
                    Effect::Fill { used, size } => crate::tokens::observe_fill(&s.id, used, size),
                    Effect::Offer(offer) => {
                        limits_of = Some(s.account.clone());
                        s.offered = lico_offered::Offered { said: std::mem::take(&mut s.offered.said), ..offer };
                    }
                    Effect::Open => s.opened = true,
                    Effect::Commands(commands) => s.offered.said.commands = commands,
                    Effect::Chosen { token, what, value, result } => {
                        if let Ok(answer) = &result {
                            lico_offered::agy_switched(&mut s.offered, &what, &value, answer);
                            if let Some(id) = lico_offered::agy_model_id(&s.offered) {
                                s.model = Some(id); // the header says what the program runs on, as the program says it
                            }
                        }
                        lico_offered::answer(&token, result);
                    }
                    Effect::Compacted => {
                        crate::tokens::forget_fill(&s.id);
                        s.compacting = false; // (its turn may go on for hours)
                        s.append(crate::tokens::COMPACTED.as_bytes().to_vec());
                    }
                    Effect::NotCompacted { blind } => s.append(if blind { crate::tokens::NOT_SEEN } else { crate::tokens::NOT_COMPACTED }.as_bytes().to_vec()),
                    Effect::Passed => { // (the host's own words joined or ended: no turn of anybody, and nobody's answer)
                        wire.turn_ended();
                        used.push(crate::tokens::agy_turn_ended(&s.id));
                    }
                    Effect::Shortened { done: short, open } => done.lead = crate::hooks::shortened(&self.shared, &mut s, short, open),
                    Effect::Joined => {
                        wire.turn_ended();
                        used.push(crate::tokens::agy_turn_ended(&s.id)); // the program counts the tokens of the later prompt from nothing
                        s.peer_turn.merge_steered_turn();
                    }
                    Effect::Turn { ok, more } => {
                        limits_of = Some(s.account.clone());
                        wire.turn_ended();
                        used.push(crate::tokens::agy_turn_ended(&s.id));
                        if !more {
                            s.set_busy(false);
                            s.cut &= s.emptying.is_none(); // (it came to its end before the conversation was made short: there is nothing to go on with)
                        }
                        s.drop_program_approvals(); // a request the turn left unanswered is over with it
                        wire.forget_asked();
                        if ok {
                            s.model_answered();
                            let label = crate::transfer::session_label(&s);
                            let sid = s.id.clone();
                            peer_done.push(s.peer_turn.finish(&sid, label));
                        } else {
                            let sid = s.id.clone();
                            peer_done.push(s.peer_turn.drop_active(&sid));
                        }
                        s.mark_finished();
                        crate::calls::flush_deferred(&mut s);
                        turn_ended = Some((s.id.clone(), s.settings.name.clone(), s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone())));
                    }
                    Effect::Approval(approval) if s.mode == "auto" || (!approval.cut && asks_nothing(&approval, &s, &self.shared)) => {
                        s.append(format!("[auto-allowed] {}", approval.prompt).into_bytes()); // the mode is the person's choice, or nothing is there to decide; what was allowed is said
                        done.answers.push((approval.request_id, true));
                    }
                    Effect::Approval(approval) if approval.cut => {
                        s.append(b"[permission refused: request exceeded line limit]".to_vec()); // manual confirmation never asks a person to approve truncated content
                        done.answers.push((approval.request_id, false));
                    }
                    Effect::Approval(approval) if s.approvals.len() >= MAX_APPROVALS => done.answers.push((approval.request_id, false)), // too many are waiting: this one is denied once
                    Effect::Approval(approval) => {
                        s.approval_counter += 1;
                        let number = s.approval_counter;
                        wire.ask(number, approval.request_id);
                        s.add_approval(number, approval.prompt);
                        asked_of = Some((s.id.clone(), s.settings.name.clone(), s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone())));
                    }
                    Effect::Rests(calls) => {
                        s.background = calls.len() as u32;
                        let one = |(id, what)| crate::session::tasks::Task { id, what, kind: "tool", since: 0 };
                        s.tasks.run_now(calls.into_iter().map(one).collect(), crate::session::now_secs());
                        s.resting = s.background > 0;
                        if s.resting {
                            let (sid, label) = (s.id.clone(), crate::transfer::session_label(&s));
                            peer_done.push(s.peer_turn.rests(&sid, label)); // the turn may never end: who asked is answered now (M33-P47)
                            crate::calls::flush_deferred(&mut s);
                            rests = Some(sid);
                        }
                    }
                    Effect::SwarmRests(resting) => {
                        s.resting = resting || s.background > 0;
                        if resting {
                            let (sid, label) = (s.id.clone(), crate::transfer::session_label(&s));
                            peer_done.push(s.peer_turn.rests(&sid, label)); // swarm/helper turn stays open: who asked is answered now (M33-P99)
                            crate::calls::flush_deferred(&mut s);
                            rests = Some(sid);
                        }
                    }
                    Effect::Fatal => done.fatal = true,
                }
            }
        }
        if let Some(id) = began { crate::hooks::turn_began(&self.shared, &id); }
        for [fresh, again, out] in used {
            if let Some(state) = self.shared.cfg.registry_dir.parent() {
                lico_usage::turn_used(state, "agy", lico_usage::Used { fresh, again, out, cache_write: 0 });
            }
        }
        for done in peer_done {
            crate::calls::deliver_peer_reply(&self.shared, done);
        }
        if let Some(account) = limits_of {
            let home = account.as_deref().and_then(|id| crate::accounts::of(&self.shared).lock().unwrap().homes(id)).map(|homes| homes.home);
            if account.is_none() || home.is_some() {
                crate::limits::ask_agy(&self.agy, account.as_deref(), home);
            }
        }
        if let Some(id) = rests { crate::hooks::turn_rests(&self.shared, &id); }
        if let Some((id, name, cwd)) = turn_ended {
            crate::notify::on_turn_finished(&self.shared, &id, name.as_deref(), cwd.as_deref());
        }
        if let Some((id, name, cwd)) = asked_of {
            crate::notify::on_approval_needed(&self.shared, &id, name.as_deref(), cwd.as_deref());
        }
        done
    }

    fn said(&self) -> Value {
        json!(self.tool.lock().unwrap().as_ref().map(|key| &key.0))
    }

    fn ended(&self, pid: u32) {
        let mut s = self.session.lock().unwrap();
        let mine = s.agent_pid == pid; // a close or a purge zeroed it, and a resume may have put its own process there
        if mine {
            s.agent_pid = 0; // reaped: the number may now belong to another process
            if s.state != State::Exited {
                if s.state == State::Running {
                    s.set_state(State::Disconnected);
                }
                s.set_busy(false);
                s.driver = None;
                s.drop_program_approvals();
                s.append(b"[provider disconnected]".to_vec());
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/agy/tests.rs"]
mod tests;
