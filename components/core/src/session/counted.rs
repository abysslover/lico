//! The contexts of a session (M33-P59, `contexts`): the one step in which a new one begins, whichever way it came, and what is known of each. A session of a build before has none until they were counted
//! from its record (`counted_from`); until then its lines have no number.

use super::{now_secs, Session};
use crate::contexts::{self, after, Begins, Context};

impl Session {
    /// A new context begins: its number is one more than the last, its line is written, and what is known of the one before is kept. Called at the moment the new one is certain, and only then: a change that
    /// fails raises nothing. The conversation is named by `holds`, now or later; one that goes on in the same conversation (made shorter in its program) calls `holds` with the same number after this.
    pub fn begins_context(&mut self, how: Begins) {
        self.ends_context(&how);
        let number = self.counted.last().map(|before| before.number + 1);
        if let Some(number) = number {
            after(&mut self.counted, number, now_secs());
            // (Codex and agy have named the new conversation already; Claude, whose session still stands on the one before, does it with its first answer)
            let named = self.codex_thread.clone().filter(|held| matches!(how, Begins::Shortened) || !self.was_in(held));
            if let Some(now) = self.counted.last_mut() { now.conversation = named; }
        }
        self.append(contexts::line(number, self.provider, &how).into_bytes());
        crate::flags::mark_dirty();
    }

    /// What the session knows of the context that is over is fixed with it.
    fn ends_context(&mut self, how: &Begins) {
        if self.provider == "claude" {
            let held = self.codex_thread.clone();
            self.names_context(held);
        }
        let account = if let Begins::OtherAccount(before) = how { before.clone() } else { self.account.clone() };
        let (provider, own) = (self.provider, self.own_conversation());
        if let Some(now) = self.counted.last_mut().filter(|c| c.ended.is_none()) {
            (now.provider, now.account) = (provider.to_string(), account);
            now.conversation = now.conversation.take().or(own);
        }
    }

    /// A local model has no number for its conversation: it is the one of the session.
    fn own_conversation(&self) -> Option<String> {
        lico_driver::local_kind(self.provider).then(|| self.codex_thread.clone().unwrap_or_else(|| self.id.clone()))
    }

    /// Whether the conversation is one of a context that is over.
    fn was_in(&self, conversation: &str) -> bool {
        self.counted.iter().any(|c| c.ended.is_some() && c.conversation.as_deref() == Some(conversation))
    }

    /// The context that goes on is in this conversation, when it is not known to be in one and none before it was.
    pub(super) fn names_context(&mut self, conversation: Option<String>) {
        let Some(conversation) = conversation.filter(|c| !self.was_in(c)) else { return };
        if let Some(now) = self.counted.last_mut().filter(|c| c.ended.is_none()) { now.conversation.get_or_insert(conversation); }
    }

    /// The program named the conversation: the context is in it, also when the one before was in the same one. While the program is changed nothing is said of the context, which may be the one before still.
    pub(super) fn context_holds(&mut self, conversation: &str) {
        if self.going_on { return; }
        if let Some(now) = self.counted.last_mut().filter(|c| c.ended.is_none()) { now.conversation.get_or_insert_with(|| conversation.to_string()); }
    }

    /// All that are known, the oldest first; the last one is the one that goes on. None: they were not counted yet.
    pub fn contexts(&self) -> Vec<Context> {
        let mut all = self.counted.clone();
        let held = self.codex_thread.clone().filter(|held| !self.going_on && !self.begins_anew && !self.was_in(held));
        if let Some(now) = all.last_mut().filter(|c| c.ended.is_none()) {
            (now.provider, now.account) = (self.provider.to_string(), self.account.clone());
            now.conversation = now.conversation.take().or(held).or_else(|| self.own_conversation());
        }
        all
    }

    /// A model answered in the context that goes on.
    pub fn answered_by(&mut self, model: &str) {
        if self.counted.last_mut().filter(|c| c.ended.is_none()).is_some_and(|now| now.takes_model(model)) { crate::flags::mark_dirty(); }
    }

    /// The same for a program that says once which model it is on: a turn of it came to its end.
    pub fn model_answered(&mut self) {
        if let Some(model) = self.model.clone() { self.answered_by(&model); }
    }

    /// This session takes the place of another one and goes on counting: the contexts it had are over, and the next line is the next number.
    pub fn counts_on_from(&mut self, mut before: Vec<Context>) {
        if let Some(last) = before.last_mut() { last.ended.get_or_insert(now_secs()); }
        self.counted = before;
    }

    /// The contexts were not counted yet.
    pub fn is_uncounted(&self) -> bool { self.counted.is_empty() }

    /// They were counted from the record of a session that did not know them.
    pub fn counted_from(&mut self, found: Vec<Context>) {
        if self.is_uncounted() && !found.is_empty() {
            self.counted = found;
            crate::flags::mark_dirty();
        }
    }

    /// The newest context in the lines began with a change of the account, also of one to the account it had: the conversation before it is over, and the session does not go back to it.
    pub(super) fn stands_on_another_account(&self) -> bool {
        self.window.iter().rev().find(|(_, line)| contexts::begun_by(line).is_some()).is_some_and(|(_, line)| contexts::of_an_account(line))
    }

    /// A host that ended before it had written down what a line says: the line is right.
    pub(super) fn counts_its_lines(&mut self) {
        let lines: Vec<(i64, u64)> = self.window.iter().filter_map(|(seq, line)| Some((*seq, contexts::begun_by(line)??))).collect();
        for (seq, number) in lines {
            if self.counted.last().is_some_and(|last| last.number < number) {
                let at = self.stamps(seq, seq + 1).runs.last().map_or_else(now_secs, |run| run.1);
                self.ends_context(&Begins::HandedOver);
                after(&mut self.counted, number, at);
                crate::flags::mark_dirty();
            }
        }
    }
}
