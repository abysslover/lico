//! The parts the host registers in `hooks` (M28-P07b): for each module that says something about a session, or does something when it ends, the few lines that tell the kernel
//! so. Nothing names this module but the start of the host (`lib.rs`: `register_parts`), and it names the modules the kernel no longer does.

use crate::core::Shared;
use crate::hooks::{AfterPeerDeliver, ExplicitPeerReply, Part, PeerDeliver, PerformRequest, PersonInput, PersonRoute};
use crate::session::{Origin, Session};
use serde_json::{Map, Value};
use std::sync::Arc;

struct Folders;
impl Part for Folders {
    fn entry(&self, _: &Shared, entry: &mut Value, s: &Session) {
        crate::folders::annotate(entry, s);
    }
    fn removed(&self, shared: &Shared, session: &str, scratch: bool) {
        crate::ipc::smooth::removed(shared, session);
        crate::agent_answers::removed(shared, session);
        crate::folders::remove_own(shared, session, scratch); // a folder the person chose is never touched
    }
}

struct Held;
impl Part for Held {
    fn entry(&self, _: &Shared, entry: &mut Value, s: &Session) {
        crate::held::annotate(entry, s.provider, s.codex_thread.as_deref()); // `held_by`: the name and number of another process that drives the conversation (M25-P30)
    }
    fn refuse_input(&self, s: &Session) -> Result<(), &'static str> {
        crate::held::refuse_if_held(s.provider, s.codex_thread.as_deref()) // another process drives this conversation
    }
}

struct Archived;
impl Part for Archived {
    fn entry(&self, _: &Shared, entry: &mut Value, s: &Session) {
        if crate::chats::archived::shown(s) {
            entry["archived"] = Value::Bool(true); // the conversation is read and not gone on with (M31-P07o)
        }
    }
    fn refuse_input(&self, s: &Session) -> Result<(), &'static str> {
        if crate::chats::archived::shown(s) { Err("archived") } else { Ok(()) }
    }
}

/// The sub-agents and the swarm of an agy conversation (M31-P07z).
struct Helpers;
impl Part for Helpers {
    fn entry(&self, _: &Shared, entry: &mut Value, s: &Session) {
        crate::chats::helpers::annotate(entry, s);
    }
}

/// The goal of a Codex conversation that is not reached (M31-P13).
struct Goals;
impl Part for Goals {
    fn entry(&self, _: &Shared, entry: &mut Value, s: &Session) {
        if let Some(goal) = s.offered.said.goal.as_ref().filter(|_| s.state == crate::session::State::Running) {
            entry["goal"] = goal.entry();
        }
    }
}

struct Worktree;
impl Part for Worktree {
    fn entry(&self, shared: &Shared, entry: &mut Value, s: &Session) {
        crate::worktree::annotate(shared, entry, s);
    }
    fn check_removal(&self, shared: &Shared, s: &Session, policy: Option<&str>, force_dirty: bool) -> Result<bool, &'static str> {
        crate::worktree::check_before_remove(shared, s, policy, force_dirty)
    }
    fn remove_checked(&self, shared: &Shared, repo: Option<&str>, id: &str) {
        crate::worktree::remove_checked(shared, repo, id);
    }
}

struct Native;
impl Part for Native {
    fn entry(&self, shared: &Shared, entry: &mut Value, s: &Session) {
        crate::native::annotate(shared, entry, s);
    }
    fn account_reply(&self, shared: &Shared, reply: &mut Map<String, Value>) {
        reply.insert("native".into(), Value::Array(crate::native_entries::entries(shared)));
    }
}

struct Signin;
impl Part for Signin {
    fn account_entry(&self, shared: &Arc<Shared>, account: &str, entry: &mut Value) {
        entry["signed_in"] = serde_json::json!(crate::signin::known(account)); // true, false, or null when the program has not said (M25-P23); never waits for the program
        crate::signin::refresh_if_stale(shared, account);
    }
}

struct Tools;
impl Part for Tools {
    fn program_ended(&self, session: &str) {
        crate::tools::forget(session); // its tool connection ends with it
    }
    fn stopping(&self) {
        crate::tools::clear();
    }
    fn tool_works(&self, session: &str) -> bool {
        crate::tools::works(session)
    }
}

struct Memory;
impl Part for Memory {
    fn entry_late(&self, _: &Shared, entry: &mut Value, s: &Session) {
        let vd = crate::screen_tools_host::vdisplay_info(&s.id);
        if let Some((ref disp, _)) = vd {
            entry["virtual_display"] = serde_json::json!(disp);
        }
        crate::memory::annotate(entry, s, vd.map(|(_, f)| f));
    }
}

/// What the top of the host (`ipc`) gives the kernel: the answers that wait for a session (told with the first words that go to it) and the tool `decision`.
struct Ipc;
impl Part for Ipc {
    fn input_text(&self, shared: &Shared, session: &str, origin: Origin, text: &str, llm: Option<String>) -> Option<String> {
        crate::ipc::with_waiting_line(shared, session, origin, text, llm) // the answers that wait, once for each session (M27-P02)
    }
    fn opening(&self, shared: &Shared, s: &Session, text: &str) -> Option<String> {
        crate::ipc::smooth::opening(shared, s, text) // the end of the conversation before, once (M33-P17)
    }
    fn opening_went(&self, shared: &Shared, s: &mut Session, taken: bool) {
        if taken { crate::ipc::smooth::given(shared, s) } else { crate::ipc::smooth::refused(shared, s) }
    }
    fn sends_again(&self, shared: &Shared, session: &str) {
        crate::ipc::smooth::opens(shared, session); // the hand-over that stands there goes in front of it (M36-P01)
    }
    fn starts_again(&self, shared: &Shared, s: &mut Session) {
        crate::ipc::smooth::starts_again(shared, s); // it begins the new conversation once more when no turn of that one began (M36-P02)
    }
    fn turn_began(&self, shared: &Shared, session: &str) {
        crate::ipc::smooth::turn_began(shared, session); // from here on the new conversation is the one it holds (M36-P02)
    }
    fn turn_over(&self, shared: &Shared, session: &str) {
        crate::ipc::smooth::turn_over(shared, session); // near its limit the conversation goes on in an empty context (M33-P17)
        crate::ipc::choice_after_turn(shared, session); // the model and the effort chosen while it ran (M33-P05)
        crate::ipc::dashboard_words::turn_over(shared, session); // a question left in the text belongs on the Dashboard (M31-P15)
    }
    fn ends_between_steps(&self, shared: &Shared, s: &Session, more: u64) -> Option<bool> {
        crate::ipc::smooth::between_steps(shared, s, more)
    }
    fn entry_late(&self, _: &Shared, entry: &mut Value, s: &Session) {
        crate::ipc::in_place::annotate(entry, s);
    }
    fn turn_cut(&self, shared: &Shared, session: &str) {
        crate::ipc::smooth::turn_cut(shared, session);
    }
    fn emptied(&self, shared: &Shared, s: &mut Session, given: crate::program::Given, done: bool) {
        crate::ipc::in_place::emptied(shared, s, given, done); // the session goes on in the conversation that is empty now (M36-P02)
    }
    fn shortened(&self, shared: &Shared, s: &mut Session, done: bool, open: bool) -> Option<(String, String)> {
        crate::ipc::shorter::shortened(shared, s, done, open) // or in the one that is short now (M36-P08)
    }
    fn turn_rests(&self, shared: &Shared, session: &str) {
        crate::ipc::smooth::turn_over(shared, session); // agy that only waits for its work can go on in a short context (M36-P08)
        crate::ipc::dashboard_words::turn_over(shared, session); // a question left in the text of a resting/swarm turn belongs on the Dashboard (M33-P102)
    }
    fn tool(&self, shared: &Arc<Shared>, caller: &str, name: &str, arguments: &Map<String, Value>) -> Option<Result<String, String>> {
        (name == "decision").then(|| crate::ipc::decision_tool(shared, caller, arguments))
    }
    fn offers_tool(&self, shared: &Shared, session: &str, name: &str) -> Option<bool> {
        (name == "decision").then(|| crate::ipc::offers_the_decision_tool(shared, session)) // a session in a folder of this machine has a project to ask in (M27-P02)
    }
}

/// The requests that an agent made and the person has not answered (`pending`): they end when they have waited too long, they are on the line of the session, and a turn that waits for one is not stalled.
struct Requests;
impl Part for Requests {
    fn entry_late(&self, _: &Shared, entry: &mut Value, s: &Session) {
        crate::pending::annotate(entry, s);
    }
    fn status_prepare(&self, shared: &Shared) {
        crate::pending::sweep_all(shared); // a request that has waited too long ends here, and its asker is told
    }
    fn waits(&self, s: &Session) -> bool {
        s.waits_for_person()
    }
}

/// What the accounts say of a session (`ssh_host`: the machine its program runs on when the account is a remote one).
struct AccountOfSession;
impl Part for AccountOfSession {
    fn entry_late(&self, shared: &Shared, entry: &mut Value, s: &Session) {
        if let Some(h) = s.account.as_deref().and_then(|account| crate::accounts::of(shared).lock().unwrap().ssh_host(account)) {
            entry["ssh_host"] = serde_json::json!(h);
        }
    }
}

/// The folder whose tabs a session is shown among (`workspace`, M29-P19): said last, of the folder and the machine the line already has.
struct Workspace;
impl Part for Workspace {
    fn entry_late(&self, _: &Shared, entry: &mut Value, _: &Session) {
        crate::workspace::annotate(entry);
    }
}

/// What is said of the host as a whole: the sign-ins that run, the call rooms, the memory of the host, the clipboard settings, the real screen, the cues of the panes; and the registry
/// of sessions that it writes.
struct HostWhole;
impl Part for HostWhole {
    fn status_host(&self, shared: &Shared, reply: &mut Map<String, Value>) {
        reply.insert("logins_running".into(), serde_json::json!(crate::login::running_count(shared)));
        reply.insert("calls".into(), serde_json::json!(crate::call_room::status_json(shared)));
        reply.insert("host_memory".into(), serde_json::json!(crate::memory::host_json()));
        reply.insert("settings".into(), serde_json::json!(crate::host_settings::status_json(&shared.cfg.handoff_dir)));
        reply.insert("real_screen".into(), serde_json::json!(crate::screen_tools_host::real_status_json(shared)));
        reply.insert("decisions".into(), crate::ipc::open_questions());
        reply.insert("automatic".into(), crate::ipc::automatic_json(shared));
        reply.insert("limits".into(), crate::limits::json(shared));
        reply.insert("pane_cues".into(), serde_json::json!(crate::pane::cues_json(shared)));
    }
    fn running_logins(&self, shared: &Shared) -> usize {
        crate::login::running_count(shared)
    }
    fn save_registry(&self, shared: &Shared) {
        crate::registry::save(shared);
    }
}

/// Real-screen grants (`computer::real`) and real-screen `perform` dispatch.
struct Computer;
impl Part for Computer {
    fn folder_removed(&self, _shared: &Shared, session: &str) {
        crate::computer::real::revoke(session);
    }
    fn perform(&self, shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        (req.tool == "computer").then(|| crate::screen_tools_host::perform_computer(shared, req.caller))
    }
}

/// Call Room label sync when a session is renamed.
struct CallRoom;
impl Part for CallRoom {
    fn session_renamed(&self, shared: &Shared, _session: &str) {
        crate::call_room::sync_labels(shared);
    }
}

/// Approved `create` tool requests.
struct Create;
impl Part for Create {
    fn perform(&self, shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        (req.tool == "create").then(|| crate::create::perform(shared, req.caller, req.target, req.text))
    }
}

/// Approved `history` tool requests.
struct History;
impl Part for History {
    fn perform(&self, shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        (req.tool == "history").then(|| crate::history::perform(shared, req.caller, req.target, req.text))
    }
}

/// Approved `capture`, `clipboard_read`, and `clipboard_write` tool requests.
struct Screentools;
impl Part for Screentools {
    fn perform(&self, shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        matches!(req.tool, "capture" | "clipboard_read" | "clipboard_write")
            .then(|| crate::screen_tools_host::perform_screentools(shared, req.caller, req.id, req.tool, req.target, req.who, req.text))
    }
}

/// Approved `llm_endpoints` tool requests.
struct LlmEndpoints;
impl Part for LlmEndpoints {
    fn perform(&self, shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        (req.tool == "llm_endpoints").then(|| crate::llm::tool::perform(shared, req.caller, req.target, req.text))
    }
}

/// Approved `broadcast` tool requests (`M33-P74`).
struct Broadcast;
impl Part for Broadcast {
    fn perform(&self, shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        (req.tool == "broadcast").then(|| crate::broadcast::perform(shared, req.caller, req.target, req.text))
    }
}

/// Approved `fleet` tool requests (`M33-P75`).
struct Fleet;
impl Part for Fleet {
    fn tool(&self, shared: &Arc<Shared>, caller: &str, name: &str, arguments: &Map<String, Value>) -> Option<Result<String, String>> {
        (name == "fleet").then(|| crate::ipc::mcp_fleet(shared, caller, arguments))
    }
    fn perform(&self, shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        (req.tool == "fleet").then(|| crate::ipc::perform_fleet(shared, req.caller, req.target))
    }
}

/// Approved `send` tool requests and peer-delivery hooks for `transfer`.
struct Calls;
impl Part for Calls {
    fn perform(&self, shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        (req.tool == "send").then(|| crate::calls::perform_send(shared, req.caller, req.target, req.who, req.text))
    }
    fn before_peer_deliver(&self, shared: &Shared, deliver: &PeerDeliver<'_>) -> Option<(Option<String>, u32)> {
        crate::calls::before_peer_deliver(shared, deliver)
    }
    fn format_explicit_peer_reply(&self, shared: &Shared, reply: &ExplicitPeerReply<'_>) -> Option<String> {
        Some(crate::calls::format_explicit_peer_reply(shared, reply))
    }
    fn after_peer_deliver(&self, shared: &Shared, outcome: &AfterPeerDeliver<'_>) {
        crate::calls::after_peer_deliver(shared, outcome);
    }
}

/// Pending approval/expiration notices delivered via `input`.
struct Input;
impl Part for Input {
    fn pending_notice(&self, shared: &Shared, session: &str, id: i64, words: &str) {
        crate::input::send_pending_notice(shared, session, id, words);
    }
}

/// Person input routing (`/rename`, leading and inline `@Target` mentions).
struct MentionRoute;
impl Part for MentionRoute {
    fn route_person_input(&self, shared: &Shared, input: &PersonInput<'_>) -> PersonRoute {
        crate::mention_route::route_person_input(shared, input)
    }
}

/// The parts in the order the kernel called them before. The part of the record kept on another computer is not one of them: the adapter `local` gives it when the
/// executable registers it, after these, so it hears of a removal only when no part here refused it (M30-P08).
pub fn all() -> Vec<Arc<dyn Part>> {
    vec![
        Arc::new(Folders),
        Arc::new(Held),
        Arc::new(Archived), Arc::new(Helpers), Arc::new(Goals),
        Arc::new(Worktree),
        Arc::new(Native),
        Arc::new(Signin),
        Arc::new(Tools),
        Arc::new(Memory),
        Arc::new(Ipc),
        Arc::new(Requests),
        Arc::new(AccountOfSession),
        Arc::new(Workspace),
        Arc::new(HostWhole),
        Arc::new(Computer),
        Arc::new(CallRoom),
        Arc::new(Create),
        Arc::new(History),
        Arc::new(Screentools),
        Arc::new(LlmEndpoints),
        Arc::new(Broadcast),
        Arc::new(Fleet),
        Arc::new(Calls),
        Arc::new(Input),
        Arc::new(MentionRoute),
    ]
}

/// Puts the parts in the registry of `hooks`, and tells four modules below the boards and the socket whom they ask.
pub fn register() {
    all().into_iter().for_each(crate::hooks::register);
    let _ = crate::screen_tools_host::ASK_WITH_CARD.set(crate::ipc::real_card::ask); // the question about the person's own screen is a card (M31-P07x)
    let _ = crate::board_ops::ANSWERED.set(crate::ipc::real_card::answered);
    let _ = crate::create::OPEN_AGAIN.set(crate::ipc::reopened::run); // a name is one session (M33-P51)
    let _ = crate::renew::CHANGED.set((crate::ipc::change_under_way, crate::ipc::after_a_new_build)); // a new build waits for a session whose program is being changed (M36-P01)
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/parts_tests.rs"]
mod tests;
