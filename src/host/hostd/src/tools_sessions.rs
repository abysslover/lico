//! The tool `sessions` (what an agent sees of the other sessions of the host). M27-P01: besides the id, name, kind, state and whether it is busy, each row says the **folder** the session works in
//! (none: the Bots place), its **role** (`bot`: a pinned Bot of a folder; `ordinary`) and what it **waits on** (a card of the board; always none until M27-P02 makes a session wait for an answer), so that an agent
//! can ask for "the reviewer of this project" by what a session is and where it works, not only by a name it has to know. The id is the whole id, as in every other tool result.

use serde_json::{json, Value};

// This module names nothing of the host on purpose: it stays out of the cycle of the hubs (the guard of `tools/xtask/tests/tools.rs`), and the caller (`tools.rs`) gathers what a row says.

/// One row of the answer.
pub(crate) fn row(id: &str, name: Option<&str>, kind: &str, state: &str, busy: bool, folder: Option<&str>) -> Value {
    json!({"id": id, "name": name, "kind": kind, "state": state, "busy": busy, "folder": folder, "role": "ordinary", "waits_on": Value::Null})
}

/// The answer of the tool from the agents in the person's terminal tabs (`terminals`, said only when there is one) and its rows (the other sessions of the host that run a provider, not the caller, not a purged one; nothing of their account, model or history).
pub(crate) fn answer(rows: Vec<Value>, terminals: Vec<Value>) -> String {
    let mut said = json!({"sessions": rows});
    if !terminals.is_empty() {
        said["terminals"] = json!(terminals);
    }
    said.to_string()
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/tools_sessions_tests.rs"]
mod tests;
