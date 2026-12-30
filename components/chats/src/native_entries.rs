//! The Native entries of `account.list`: what `native` says of each program's own home, with the count of its chats from the chat index. A module of its own since
//! M28-P10-S6 (it was in `native`, which named the chats for this count alone while the chats name `native` for the homes): it names both and only the parts name it.

use serde_json::{json, Value};

use lico_core::core::Shared;
use crate::native::{chosen, id_of, label, state, State};

/// The counts of the last look, so that the window asking every few seconds does not list the folders every time.
fn counted(shared: &Shared, provider: &str) -> Option<usize> {
    static LAST: std::sync::Mutex<Vec<(String, std::time::Instant, Option<usize>)>> = std::sync::Mutex::new(Vec::new());
    let mut last = LAST.lock().unwrap();
    if let Some((_, at, n)) = last.iter().find(|(p, at, _)| p == provider && at.elapsed().as_secs() < 30) {
        let _ = at;
        return *n;
    }
    let n = crate::chats::count_of(shared, provider);
    last.retain(|(p, _, _)| p != provider);
    last.push((provider.to_string(), std::time::Instant::now(), n));
    n
}

/// The Native entries for `account.list`: the managed accounts stay in their own array. The chats of a home that is on are counted from the chat index, and no more
/// often than every 30 seconds.
pub fn entries(shared: &Shared) -> Vec<Value> {
    ["claude", "codex"]
        .into_iter()
        .map(|provider| {
            let state = state(shared, provider);
            json!({
                "account": id_of(provider), "provider": provider, "label": label(shared, provider), "state": state.word(),
                "chosen": chosen(shared, provider), "chats": if state == State::On { counted(shared, provider) } else { None },
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/components/chats/unit/native_entries_tests.rs"]
pub(crate) mod tests;
