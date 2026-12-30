//! The place of a session in the host's list (`session.place`, M29-P18). The list is in the order in which the sessions were made, `status` says it in that order, the registry is
//! written and read back in it, and the tabs of the window stand in it (M29-P17, the owner's answer to the card OD-227). Nothing moves a session in it but this operation, which a person
//! asks for by dragging a tab. It changes the order and nothing else: no session is started, ended, told or shown anything.

use serde_json::json;

use crate::core::{Reply, Shared};
use crate::session::obj;

/// Puts `session` right before `before` in the list, or last when no `before` is given. The answer says the place it has now, counted from 0 as `status` lists the sessions.
pub fn place(shared: &Shared, session: &str, before: Option<&str>) -> Reply {
    let at = {
        let mut list = shared.sessions.write().unwrap(); // the list first, then each session for a moment: the order of locks of `find` and of a removal
        let known = |wanted: &str| list.iter().position(|s| { let s = s.lock().unwrap(); s.id == wanted && !s.purged });
        let from = known(session).ok_or("unknown_session")?;
        let target = match before {
            Some(other) if other == session => return Ok(obj(json!({"session": session, "place": from}))), // before itself: where it is
            Some(other) => Some(known(other).ok_or("unknown_session")?),
            None => None,
        };
        let moved = list.remove(from);
        let at = match target {
            Some(to) if to > from => to - 1, // the one it goes before came one place nearer when it left
            Some(to) => to,
            None => list.len(),
        };
        list.insert(at, moved);
        at
    };
    crate::registry::save(shared); // with no lock held: the order is the order of the file
    Ok(obj(json!({"session": session, "place": at})))
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/place_tests.rs"]
mod tests;
