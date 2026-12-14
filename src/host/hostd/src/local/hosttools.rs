//! The host's tools for a local session: the same operations and approvals the other sessions have. The component hands a call here; the tools that need no approval answer
//! at once, every other tool leaves its card on the session's row and answers that it is pending, which ends the turn (the decision comes back as a message).

use lico_llm_wire::ToolDef;
use lico_local::Answer;
use serde_json::{Map, Value};
use std::sync::Arc;

use crate::core::Shared;

/// The tools the host offers now (the table of `mcp.rs`, with `clipboard_write` only while writing is switched on, `pane` unless the panes are switched off and `decision` for a session that runs in a folder), as definitions for a model.
pub fn tool_defs(shared: &Shared, session: &str) -> Vec<ToolDef> {
    let on = crate::mcp::Switches { decision: crate::hooks::offers_tool(shared, session, "decision"), ..crate::mcp::Switches::read(&shared.cfg.handoff_dir) };
    crate::mcp::list(on)["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter(|t| !matches!(t["name"].as_str(), Some("capture" | "computer")))
                .filter_map(|t| Some(ToolDef { name: t["name"].as_str()?.to_string(), description: t["description"].as_str()?.to_string(), parameters: t["inputSchema"].clone() }))
                .collect()
        })
        .unwrap_or_default()
}

/// Runs a tool of the host for the session `id`; a card the person has to answer comes back as the text `pending`, which the component takes for a turn that waits.
/// Screenshot/vision-only tools (`capture`, `computer`) are refused directly without creating an approval card because Local LLM sessions read text only.
pub fn call(shared: &Arc<Shared>, id: &str, name: &str, arguments: &Map<String, Value>) -> Result<Answer, String> {
    if matches!(name, "capture" | "computer") {
        return Err("unsupported: this Local LLM session is text-only and cannot view screenshots; use pane (terminal) or ask the person instead".into());
    }
    crate::tools::run(shared, id, name, arguments).map(answer)
}

/// What a tool answered, as the component takes it: the text, or "a picture or another kind of block", which a local session reads no further.
pub(super) fn answer(from: crate::mcp::Answer) -> Answer {
    match from {
        crate::mcp::Answer::Text(text) => Answer::Text(text),
        crate::mcp::Answer::Blocks(_) => Answer::Blocks,
    }
}
