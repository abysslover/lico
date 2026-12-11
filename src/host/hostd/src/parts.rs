//! The parts the host registers in `hooks` (M28-P07b): for each module that says something about a session, or does something when it ends, the few lines that tell the kernel
//! so. Nothing names this module but the start of the host (`lib.rs`: `register_parts`), and it names the modules the kernel no longer does.

use crate::core::Shared;
use crate::hooks::Part;
use crate::session::Session;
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
        reply.insert("native".into(), Value::Array(crate::native::entries(shared)));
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
        crate::memory::annotate(entry, s);
    }
}

/// The parts in the order the kernel called them before.
pub fn all() -> Vec<Arc<dyn Part>> {
    vec![Arc::new(Folders), Arc::new(Held), Arc::new(Worktree), Arc::new(Native), Arc::new(Signin), Arc::new(Tools), Arc::new(Memory)]
}

/// Puts the parts in the registry of `hooks`.
pub fn register() {
    all().into_iter().for_each(crate::hooks::register);
}
