//! What the host keeps of the conversations that began outside Lico (`M25-P20`): the name a new session takes from one, and the command `lico records check` that reads every conversation of
//! this machine through the adapters. The adapters themselves (one for each program's own record, the registry that picks one, the pieces of a long record, the deadline of a read and the lists of
//! the versions that were measured) are the component `lico-records` (`M28-P05f`); this module names nothing of them but what it needs.

pub mod check;
#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/records/tests.rs"]
mod tests;

use lico_records::Found;

/// The name a new session takes: the title the program gave, else the first thing the person said, else the program and the start of the id.
pub fn name_of(found: &Found) -> String {
    let first = found.said.iter().find(|s| s.user).map(|s| s.text.as_str());
    crate::chats::clean_title(found.title.as_deref().or(first).unwrap_or(""), found.program, &found.id)
}
