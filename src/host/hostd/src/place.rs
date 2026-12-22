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
mod tests {
    use super::place;
    use crate::test_shared::{world, ONE, THREE, TWO};
    use serde_json::Value;

    fn order(shared: &crate::core::Shared) -> Vec<String> {
        let said = crate::core::status(shared).unwrap();
        said["sessions"].as_array().unwrap().iter().map(|s| s["session"].as_str().unwrap().to_string()).collect()
    }

    fn written(shared: &crate::core::Shared) -> Vec<String> {
        let file: Value = serde_json::from_slice(&std::fs::read(shared.cfg.registry_dir.join("sessions.json")).unwrap()).unwrap();
        file["sessions"].as_array().unwrap().iter().map(|s| s["session"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn a_session_is_put_before_another_or_last_and_the_list_says_and_writes_the_new_order() {
        let w = world(&[ONE, TWO, THREE]);
        [ONE, TWO, THREE].iter().for_each(|id| w.with(id, |s| s.provider = "claude")); // a session of a program: the registry writes no other
        assert_eq!(order(&w.shared), [ONE, TWO, THREE]);
        assert_eq!(place(&w.shared, THREE, Some(ONE)).unwrap()["place"], 0);
        assert_eq!(order(&w.shared), [THREE, ONE, TWO], "a later one goes before an earlier one");
        assert_eq!(written(&w.shared), [THREE, ONE, TWO], "the registry is written in the new order: a restart reads it back");
        assert_eq!(place(&w.shared, THREE, Some(TWO)).unwrap()["place"], 1);
        assert_eq!(order(&w.shared), [ONE, THREE, TWO], "an earlier one goes before a later one: the place is counted after it left");
        assert_eq!(place(&w.shared, ONE, None).unwrap()["place"], 2);
        assert_eq!(order(&w.shared), [THREE, TWO, ONE], "no `before`: the last place");
        assert_eq!(written(&w.shared), [THREE, TWO, ONE]);
    }

    #[test]
    fn a_tab_that_is_opened_again_stands_last_and_an_open_tab_stays_where_it_is() {
        let w = world(&[ONE, TWO, THREE]);
        [ONE, TWO, THREE].iter().for_each(|id| w.with(id, |s| s.provider = "claude"));
        let first = crate::core::find(&w.shared, ONE).unwrap();
        crate::core::open_tab(&w.shared, &first);
        assert_eq!(order(&w.shared), [ONE, TWO, THREE], "its tab is open: nothing moves");
        first.lock().unwrap().tab_closed = true;
        assert_eq!(order(&w.shared), [ONE, TWO, THREE], "a dismissed tab keeps its place in the list");
        crate::core::open_tab(&w.shared, &first);
        assert_eq!(order(&w.shared), [TWO, THREE, ONE], "opened again: the last place, as a new tab (M29-P20)");
        assert!(!first.lock().unwrap().tab_closed);
        crate::registry::save(&w.shared);
        assert_eq!(written(&w.shared), [TWO, THREE, ONE], "the registry is written in that order");
        crate::core::open_tab(&w.shared, &first);
        assert_eq!(order(&w.shared), [TWO, THREE, ONE]);
    }

    #[test]
    fn a_place_that_changes_nothing_is_answered_and_an_unknown_or_deleted_session_is_refused() {
        let w = world(&[ONE, TWO, THREE]);
        assert_eq!(place(&w.shared, TWO, Some(TWO)).unwrap()["place"], 1, "before itself");
        assert_eq!(place(&w.shared, TWO, Some(THREE)).unwrap()["place"], 1, "before the one that is already after it");
        assert_eq!(place(&w.shared, THREE, None).unwrap()["place"], 2, "the last one, last");
        assert_eq!(order(&w.shared), [ONE, TWO, THREE]);
        assert_eq!(place(&w.shared, "s_nobody", None).unwrap_err(), "unknown_session");
        assert_eq!(place(&w.shared, ONE, Some("s_nobody")).unwrap_err(), "unknown_session");
        crate::core::find(&w.shared, TWO).unwrap().lock().unwrap().purged = true;
        assert_eq!(place(&w.shared, TWO, None).unwrap_err(), "unknown_session", "a deleted session has no place");
        assert_eq!(place(&w.shared, ONE, Some(TWO)).unwrap_err(), "unknown_session", "and nothing is put before it");
        assert_eq!(order(&w.shared).iter().filter(|id| *id != TWO).collect::<Vec<_>>(), [ONE, THREE], "a refusal moves nothing");
    }
}
