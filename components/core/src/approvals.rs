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
mod tests {
    use super::*;
    use crate::session::Sub;

    #[test]
    fn a_card_of_the_host_is_cut_at_two_hundred_characters_counted_and_told_to_every_subscriber() {
        let dir = std::env::temp_dir().join(format!("lico_approvals_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new("s0000000000000041".to_string(), false, &dir, 100, 100);
        let sub = Sub::new(1 << 16);
        s.add_sub(&sub);
        s.add_card(7, "bot", &"x".repeat(300));
        assert_eq!(s.approvals, vec![(7, "x".repeat(200))], "the card is counted with the prompt cut at 200 characters");
        let told = sub.drain();
        assert_eq!(told.len(), 1, "the subscriber hears of the card once");
        assert!(told[0].contains("\"approval_id\":7") && told[0].contains("\"tool\":\"bot\"") && !told[0].contains(&"x".repeat(201)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn waits_for_person_ignores_host_cards_and_counts_only_the_programs_own_approvals() {
        use crate::pending_state::{Held, Record};
        let dir = std::env::temp_dir().join(format!("lico_waits_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new("s0000000000000042".to_string(), false, &dir, 100, 100);
        assert!(!s.waits_for_person(), "empty session waits for nobody");
        s.pending.records.push(Record {
            id: 1,
            tool: "send",
            target: "s2".into(),
            who: "reader".into(),
            text: "hi".into(),
            expires: 999,
            _held: Held { total: std::sync::Arc::default(), bytes: 0 },
        });
        s.approvals.push((1, "host card".into()));
        assert!(!s.waits_for_person(), "a host card recorded in pending does not make the program wait");
        s.approvals.push((2, "program question".into()));
        assert!(s.waits_for_person(), "a card of the program's own makes the session wait");
        s.pending = Pending::default();
        s.approvals.retain(|(n, _)| *n == 2);
        assert!(s.waits_for_person(), "program card alone also waits");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
