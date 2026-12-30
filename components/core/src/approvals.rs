//! What a session does with the cards of its approvals (S04, moved from `pending` by M28-P07f so that the kernel owns every method of `Session`): a card for a question of the
//! host's own, the cards of the program's requests dropped when the program ends and the lot dropped when the session ends.

use crate::pending_state::Pending;
use crate::session::{encode, obj, Session};
use serde_json::json;

impl Session {
    /// A card for a question of the host's own: shown like the program's, marked with its tool, and counted with them against `MAX_APPROVALS`.
    pub fn add_card(&mut self, number: i64, tool: &str, prompt: &str) {
        let prompt: String = prompt.chars().take(200).collect();
        let line = encode(obj(json!({"ev": "approval", "session": self.id, "approval_id": number, "prompt": prompt, "tool": tool})));
        self.approvals.push((number, prompt));
        for sub in &self.subs {
            sub.push(line.clone());
        }
    }

    /// The program ended: its own requests are stale. The cards of the host's questions stay, they are not the program's.
    pub fn drop_program_approvals(&mut self) {
        let host = &self.pending;
        self.approvals.retain(|(n, _)| host.has(*n));
    }

    /// Whether the session's program waits for the person: a card of the host's own question does not make it wait.
    pub fn waits_for_person(&self) -> bool {
        self.approvals.iter().any(|(n, _)| !self.pending.has(*n))
    }

    /// The session ended for good: nobody is left to tell what became of its requests.
    pub fn drop_requests(&mut self) {
        let ids: Vec<i64> = self.pending.records.iter().map(|r| r.id).collect();
        self.approvals.retain(|(n, _)| !ids.contains(n));
        self.pending = Pending::default();
    }
}

#[cfg(test)]
#[path = "../../../tests/components/core/unit/approvals__tests.rs"]
mod tests;
