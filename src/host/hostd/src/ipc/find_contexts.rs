//! Which context of a session a conversation is that a search found (M33-P59): the number and the agent, also when it is an earlier one of the session.

use std::collections::HashMap;

use crate::contexts::{self, Of};
use crate::core::Shared;
use crate::session::State;

/// A conversation by its program and its number, and the session that the list says it is in.
pub(super) type Asked<'a> = (&'a str, &'a str, Option<&'a str>);

/// The program and the number of a conversation from its name (`program:number`, or `program:number@account`).
pub(super) fn named(handle: &str) -> Option<(&str, &str)> {
    let (program, rest) = handle.split_once(':')?;
    Some((program, rest.split_once('@').map_or(rest, |(number, _)| number)))
}

/// The context of each, in the same order. The account is not asked for: the number of a conversation is its own. A session that went on in another program and the one before it both know the contexts of
/// before; where two sessions say different things and the list names none of them, nothing is said.
pub(super) fn contexts_of(shared: &Shared, asked: &[Asked]) -> Vec<Option<Of>> {
    let mut known: HashMap<usize, Vec<(String, Of)>> = HashMap::new();
    let sessions = shared.sessions.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    for session in sessions {
        let s = session.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if s.purged || s.state == State::Exited { continue; }
        let all = s.contexts();
        for (k, (program, conversation, _)) in asked.iter().enumerate() {
            if let Some(of) = contexts::of(&all, program, conversation) { known.entry(k).or_default().push((s.id.clone(), of)); }
        }
    }
    let one = |(k, (_, _, session)): (usize, &Asked)| {
        let mut found = known.remove(&k)?;
        let at = found.iter().position(|(id, _)| Some(id.as_str()) == *session);
        let alike = found.iter().all(|(_, of)| (of.first, of.last.number) == (found[0].1.first, found[0].1.last.number));
        at.or(alike.then_some(0)).map(|at| found.swap_remove(at).1)
    };
    asked.iter().enumerate().map(one).collect()
}

/// As the lines of the search say it: ` [context #23, Claude, claude-opus-5-6]`; nothing for a hit whose context is not known.
pub(super) fn tag(of: Option<&Of>) -> String {
    of.map(|of| format!(" [context {}]", of.words())).unwrap_or_default()
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/find_contexts_tests.rs"]
mod tests;
