//! What a session holds in memory alone, as one build of the host says it to the next (M31-P12): a host that becomes another build in place keeps its programs, and with them the turn that
//! runs, the cards that wait for the person, the inputs that were taken once already and the exchange with another session. What the registry keeps comes from the registry and is not said
//! here. A word that a later build adds is absent for an earlier one, and then has its usual value.

use super::{tasks::Tasks, InputState, Looked, Session};
use crate::grants::Grant;
use crate::peer_turn::{DeferredReply, PeerTurn, Turn};
use crate::pending_state::{known_tool, Held, Pending, Record};
use lico_offered::{Command, Model, Offered, Said};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// The value under a name as the type the place wants, or the usual one of that type.
macro_rules! said {
    ($from:expr, $name:literal) => {
        serde_json::from_value($from[$name].clone()).unwrap_or_default()
    };
}

impl Session {
    /// Everything of this session that is in memory alone. The program's own link is its adapter's to say.
    pub fn hand_over(&self) -> Value {
        json!({
            "busy": self.busy, "busy_since": self.busy_since, "last_event_at": self.last_event_at, "resting": self.resting, "background": self.background, "tasks": self.tasks.said(), "compacting": self.compacting,
            "model": self.model, "account_issue": self.account_issue, "state_at": self.state_at, "finished_seq": self.finished_seq,
            "unshown": self.unshown, "looked": [json!(self.looked.failed), json!(self.looked.shown)],
            "approvals": self.approvals, "approval_counter": self.approval_counter,
            "salt": self.salt, "inputs": self.input_order.iter().filter_map(|key| Some((*key, *self.inputs.get(key)? as u8))).collect::<Vec<_>>(),
            "pending": pending(&self.pending), "peer": peer(&self.peer_turn), "offered": offered(&self.offered), "choice": self.choice.entry(), "change": self.change(),
        })
    }

    /// How far a change of its program has come, and what waits for the new one (M36-P01). An earlier build knows none of it.
    pub fn change(&self) -> Value {
        json!({"going_on": self.going_on, "begins_anew": self.begins_anew, "went_on_from": self.went_on_from, "cut": self.cut, "told": self.told, "keeps_waiting": self.keeps_waiting, "closes": self.going_on && self.closes, "emptying": self.emptying, "gone_over": self.gone_over, "stopping": self.stopping, "conversation": self.codex_thread})
    }

    /// The words of a session whose program is being changed and does not go over: all but what was of that program. The next build puts the session where the change can end well (`ipc::after_a_new_build`), and
    /// what it owes, what is held back for it and what waits for the person is lost with no program.
    pub fn hand_over_change(&self) -> Value {
        let mut words = self.hand_over();
        for name in ["busy", "busy_since", "resting", "background", "tasks", "compacting"] { words[name] = Value::Null; }
        words
    }

    /// Takes over what `hand_over` of the build before said. `held` counts the text that waits for the person over all sessions.
    pub fn take_over(&mut self, from: &Value, held: &Arc<AtomicUsize>) {
        self.set_busy(said!(from, "busy"));
        (self.busy_since, self.last_event_at) = (said!(from, "busy_since"), said!(from, "last_event_at"));
        (self.resting, self.background, self.compacting) = (said!(from, "resting"), said!(from, "background"), said!(from, "compacting"));
        self.tasks = Tasks::of(&from["tasks"]);
        (self.model, self.account_issue) = (said!(from, "model"), said!(from, "account_issue"));
        self.finished_seq = from["finished_seq"].as_i64().unwrap_or(-1).min(self.last_seq());
        self.unshown = said!(from, "unshown");
        self.looked = Looked { busy: false, failed: said!(from["looked"], 0), shown: said!(from["looked"], 1) };
        (self.approvals, self.approval_counter) = (said!(from, "approvals"), said!(from, "approval_counter"));
        if let Some(salt) = from["salt"].as_u64() {
            self.salt = salt;
            let inputs: Vec<(u64, u8)> = said!(from, "inputs");
            for (key, state) in inputs {
                self.input_order.push_back(key);
                self.inputs.insert(key, state_of(state));
            }
        }
        self.pending = pending_from(&from["pending"], held);
        self.peer_turn = peer_from(&from["peer"]);
        self.offered = offered_from(&from["offered"]);
        self.choice = lico_offered::Waits::of_entry(&from["choice"]);
        let change = &from["change"];
        (self.going_on, self.begins_anew, self.went_on_from) = (said!(change, "going_on"), said!(change, "begins_anew"), said!(change, "went_on_from"));
        (self.cut, self.told, self.keeps_waiting) = (said!(change, "cut"), said!(change, "told"), said!(change, "keeps_waiting"));
        (self.closes, self.emptying) = (said!(change, "closes"), said!(change, "emptying"));
        (self.gone_over, self.stopping) = (said!(change, "gone_over"), said!(change, "stopping"));
        if self.going_on {
            let kept = self.codex_thread.take(); // (the registry has the one a host that starts again goes on in, `leads_back`)
            self.codex_thread = said!(change, "conversation");
            self.went_on(kept);
        }
        if let Some(at) = from["state_at"].as_u64() {
            self.state_at = at;
        }
    }
}

fn state_of(number: u8) -> InputState {
    [InputState::Accepted, InputState::Submitted, InputState::Observed].into_iter().find(|s| *s as u8 == number).unwrap_or(InputState::Failed)
}

fn pending(p: &Pending) -> Value {
    json!({
        "records": p.records.iter().map(|r| json!([r.id, r.tool, r.target, r.who, r.text, r.expires])).collect::<Vec<_>>(),
        "keeps": p.keeps, "grants": p.grants.list.iter().map(|g| json!([g.tool, g.target, g.expires])).collect::<Vec<_>>(),
    })
}

fn pending_from(from: &Value, held: &Arc<AtomicUsize>) -> Pending {
    let mut p = Pending::default();
    let records: Vec<(i64, String, String, String, String, u64)> = said!(from, "records");
    for (id, tool, target, who, text, expires) in records {
        let Some(tool) = known_tool(&tool) else { continue };
        let bytes = text.len();
        held.fetch_add(bytes, Ordering::Relaxed);
        p.records.push(Record { id, tool, target, who, text, expires, _held: Held { total: held.clone(), bytes } });
    }
    let keeps: Vec<(String, String)> = said!(from, "keeps");
    p.keeps = keeps.into_iter().filter_map(|(tool, target)| Some((known_tool(&tool)?, target))).collect();
    let grants: Vec<(String, String, u64)> = said!(from, "grants");
    p.grants.list = grants.into_iter().filter_map(|(tool, target, expires)| Some(Grant { tool: known_tool(&tool)?, target, expires })).collect();
    p
}

fn peer(p: &PeerTurn) -> Value {
    json!({
        "active": p.active, "fresh": p.fresh, "also": p.also, "queue": p.queue, "reply": p.reply_buf, "assistant": p.assistant_buf, "sent": p.sent_in_turn, "aside": p.aside, "over": p.over,
        "last": p.last_words, "told": p.told_of_dashboard, "spoke": p.person_since_hang_up,
        "turns": p.turns.iter().map(|t| json!({"carried": t.carried, "ask": t.ask, "person": t.person, "own": t.own})).collect::<Vec<_>>(),
        "next": p.next_reply_slot,
        "deferred": p.deferred_replies.iter().map(|d| json!({"id": d.request_id, "send": d.send_text, "shown": d.shown_text, "slot": d.reply_slot})).collect::<Vec<_>>(),
    })
}

fn peer_from(from: &Value) -> PeerTurn {
    let list = |name: &str| from[name].as_array().cloned().unwrap_or_default();
    PeerTurn {
        active: said!(from, "active"),
        fresh: said!(from, "fresh"),
        also: said!(from, "also"),
        queue: said!(from, "queue"),
        reply_buf: said!(from, "reply"),
        assistant_buf: said!(from, "assistant"),
        sent_in_turn: said!(from, "sent"),
        aside: said!(from, "aside"),
        over: said!(from, "over"),
        last_words: said!(from, "last"),
        said: None,
        told_of_dashboard: said!(from, "told"),
        person_since_hang_up: said!(from, "spoke"),
        turns: list("turns").iter().map(|t| Turn { carried: said!(t, "carried"), ask: said!(t, "ask"), person: said!(t, "person"), own: said!(t, "own") }).collect(),
        next_reply_slot: said!(from, "next"),
        deferred_replies: list("deferred").iter().map(|d| DeferredReply { request_id: said!(d, "id"), send_text: said!(d, "send"), shown_text: said!(d, "shown"), reply_slot: said!(d, "slot") }).collect(),
    }
}

fn offered(o: &Offered) -> Value {
    json!({
        "ready": o.ready, "models": o.models.iter().map(|m| (&m.id, &m.name, &m.efforts)).collect::<Vec<_>>(), "model": o.model, "effort": o.effort,
        "commands": o.said.commands.iter().map(|c| (&c.insert, &c.about, &c.hint)).collect::<Vec<_>>(), "ultracode": o.said.ultracode, "defaults": o.said.defaults, "goal": o.said.goal.as_ref().map(lico_offered::Goal::handed),
    })
}

fn offered_from(from: &Value) -> Offered {
    let models: Vec<(String, String, Vec<String>)> = said!(from, "models");
    let commands: Vec<(String, String, String)> = said!(from, "commands");
    Offered {
        ready: said!(from, "ready"),
        models: models.into_iter().map(|(id, name, efforts)| Model { id, name, efforts }).collect(),
        model: said!(from, "model"),
        effort: said!(from, "effort"),
        said: Said {
            commands: commands.into_iter().map(|(insert, about, hint)| Command { insert, about, hint }).collect(),
            ultracode: said!(from, "ultracode"),
            defaults: said!(from, "defaults"),
            goal: lico_offered::Goal::of_entry(&from["goal"]),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Origin;

    fn session(dir: &std::path::Path) -> Session {
        Session::new("s0000000000000051".to_string(), false, dir, 100, 100)
    }

    #[test]
    fn what_a_session_holds_in_memory_is_the_same_after_it_was_handed_over() {
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&self.0));
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir = Scratch(std::env::temp_dir().join(format!("lico_handed_{}", lico_util::random::random_hex(6))));
        let dir = &dir.0;
        std::fs::create_dir_all(dir).unwrap();
        let mut old = session(&dir);
        old.set_busy(true);
        (old.busy_since, old.background, old.resting, old.model) = (77, 2, true, Some("m".into()));
        old.peer_turn.begin_call("s2", Some("c1".into()), 2);
        old.record_input("r1", "a question", Origin::Session(1), 5);
        old.advance_input("r1", InputState::Observed);
        old.record_input("r2", "wait", Origin::Person, 6);
        old.peer_turn.push_line("the answer so far");
        old.approvals.push((3, "run: ls".into()));
        old.approval_counter = 3;
        let held = Arc::new(AtomicUsize::new(4));
        old.pending.records.push(Record { id: 2, tool: "send", target: "s2".into(), who: "w".into(), text: "four".into(), expires: 9, _held: Held { total: held.clone(), bytes: 4 } });
        old.pending.keeps.push(("history", "s3".into()));
        old.pending.grants.give("capture", "screen", 1000);
        old.offered = Offered { ready: true, models: vec![Model { id: "a".into(), name: "A".into(), efforts: vec!["low".into()] }], model: None, effort: Some("low".into()), said: Said { commands: vec![Command { insert: "/x".into(), about: "b".into(), hint: String::new() }], ultracode: Some(false), defaults: vec![("a".into(), "low".into())], goal: lico_offered::Goal::of(&json!({"objective": "o", "status": "usageLimited"})) } };
        old.choice = lico_offered::Waits { effort: Some("low".into()), ultracode: Some(true), ..Default::default() };
        (old.going_on, old.begins_anew, old.went_on_from, old.cut, old.keeps_waiting) = (true, true, 4, true, true);
        (old.closes, old.codex_thread, old.emptying) = (true, Some("new".into()), Some(3));
        (old.gone_over, old.stopping) = (true, true);
        old.told = Some(("c-1".into(), "the hand-over".into()));
        let said = old.hand_over();
        let now_held = Arc::new(AtomicUsize::new(0));
        let mut new = session(&dir);
        new.next_seq = old.next_seq;
        (new.provider, new.codex_thread) = ("codex", Some("before".into())); // (from the registry)
        new.take_over(&serde_json::from_str(&said.to_string()).unwrap(), &now_held);
        assert_eq!(new.hand_over(), said, "every word of it");
        assert!(new.codex_thread.as_deref() == Some("new") && new.earlier.last().is_some_and(|e| e.conversation == "before"), "the new conversation, and the one before it to go back to");
        assert_eq!((new.busy, new.busy_since, new.background, new.resting), (true, 77, 2, true));
        assert!(new.input_state("r1") == Some(InputState::Observed) && new.input_state("r2") == Some(InputState::Accepted) && new.input_state("r3").is_none(), "an input that was taken is not taken twice");
        assert!(new.peer_turn.is_answering("s2") && new.peer_turn.person_since_hang_up && new.peer_turn.reply_buf == "the answer so far");
        assert_eq!(now_held.load(Ordering::Relaxed), 4, "the text that waits is counted again");
        assert!(new.pending.grants.take("capture", "screen", 1001) && new.pending.keeps == vec![("history", "s3".to_string())]);
        assert!(new.gone_over && new.stopping && new.going_on && new.begins_anew && new.went_on_from == 4 && new.cut && new.keeps_waiting && new.closes && new.emptying == Some(3) && new.told.as_ref().is_some_and(|told| told.1 == "the hand-over"), "a change of the program is known to be under way");
        // a program that is being changed does not go over, all that the session holds does
        let mut over = session(&dir);
        over.next_seq = old.next_seq;
        over.take_over(&serde_json::from_str(&old.hand_over_change().to_string()).unwrap(), &now_held);
        assert!(!over.busy && over.background == 0 && !over.resting && over.going_on, "nothing runs in it");
        assert!(over.peer_turn.is_answering("s2") && over.approvals == old.approvals && over.pending.records.len() == 1 && over.input_state("r2") == Some(InputState::Accepted), "what it owes and what waits for the person");
        let mut bare = session(&dir);
        bare.take_over(&json!({}), &now_held);
        assert!(!bare.busy && !bare.going_on && bare.told.is_none() && bare.finished_seq == -1 && bare.approvals.is_empty(), "nothing said is the usual state");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
