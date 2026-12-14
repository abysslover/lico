//! The parts the host registers in `hooks` (M28-P07b): for each module that says something about a session, or does something when it ends, the few lines that tell the kernel
//! so. Nothing names this module but the start of the host (`lib.rs`: `register_parts`), and it names the modules the kernel no longer does.

use crate::core::Shared;
use crate::hooks::Part;
use crate::session::{Origin, Session};
use serde_json::{Map, Value};
use std::sync::Arc;

struct Folders;
impl Part for Folders {
    fn entry(&self, _: &Shared, entry: &mut Value, s: &Session) {
        crate::folders::annotate(entry, s);
    }
    fn removed(&self, shared: &Shared, session: &str, scratch: bool) {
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
}

struct Memory;
impl Part for Memory {
    fn entry_late(&self, _: &Shared, entry: &mut Value, s: &Session) {
        let vd = crate::vdisplay::info(&s.id);
        if let Some((ref disp, _)) = vd {
            entry["virtual_display"] = serde_json::json!(disp);
        }
        crate::memory::annotate(entry, s, vd.map(|(_, f)| f));
    }
}

/// What the top of the host (`ipc`) gives the kernel: the answers that wait for a session (told with the first words that go to it), the listeners of slash commands, and the tools `bot` and `decision`.
struct Ipc;
impl Part for Ipc {
    fn input_text(&self, shared: &Shared, session: &str, origin: Origin, text: &str, llm: Option<String>) -> Option<String> {
        crate::ipc::with_waiting_line(shared, session, origin, text, llm) // the answers that wait, once for each session (M27-P02)
    }
    fn input_sent(&self, shared: &Shared, session: &str, text: &str) {
        crate::ipc::slash_heard(shared, session, text); // the listeners of slash commands hear what was sent and change nothing of it (M25-P28c-3)
    }
    fn tool(&self, shared: &Arc<Shared>, caller: &str, name: &str, arguments: &Map<String, Value>) -> Option<Result<String, String>> {
        match name {
            "bot" => Some(crate::ipc::bot_tool(shared, caller, arguments)),
            "decision" => Some(crate::ipc::decision_tool(shared, caller, arguments)),
            _ => None,
        }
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

/// What is said of the host as a whole: the sign-ins that run, the call rooms, the memory of the host, the clipboard settings, the real screen, the cues of the panes; and the registry
/// of sessions that it writes.
struct HostWhole;
impl Part for HostWhole {
    fn status_host(&self, shared: &Shared, reply: &mut Map<String, Value>) {
        reply.insert("logins_running".into(), serde_json::json!(crate::login::running_count(shared)));
        reply.insert("calls".into(), serde_json::json!(crate::call_room::status_json(shared)));
        reply.insert("host_memory".into(), serde_json::json!(crate::memory::host_json()));
        reply.insert("settings".into(), serde_json::json!(crate::host_settings::status_json(&shared.cfg.handoff_dir)));
        reply.insert("real_screen".into(), serde_json::json!(crate::computer::real::status_json(shared)));
        reply.insert("pane_cues".into(), serde_json::json!(crate::pane::cues_json(shared)));
    }
    fn running_logins(&self, shared: &Shared) -> usize {
        crate::login::running_count(shared)
    }
    fn save_registry(&self, shared: &Shared) {
        crate::registry::save(shared);
    }
}

/// The parts in the order the kernel called them before.
pub fn all() -> Vec<Arc<dyn Part>> {
    vec![Arc::new(Folders), Arc::new(Held), Arc::new(Worktree), Arc::new(Native), Arc::new(Signin), Arc::new(Tools), Arc::new(Memory), Arc::new(Ipc), Arc::new(Requests), Arc::new(AccountOfSession), Arc::new(HostWhole)]
}

/// Puts the parts in the registry of `hooks`.
pub fn register() {
    all().into_iter().for_each(crate::hooks::register);
}

#[cfg(test)]
#[path = "parts_tests.rs"]
mod tests;
