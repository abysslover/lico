//! Between two steps of a turn (M33-P41). Claude Code makes a conversation shorter by itself as soon as it is full, also in the middle of its work, where the end of a turn comes too late. So the host asks
//! to be heard after each batch of tools (`PostToolBatch`, registered with `initialize`). Near the limit it first gives the program a last word to say, how the work stands, and at the next step it ends
//! the turn; the work goes on in an empty context (`ipc::smooth::turn_cut`). Measured with 2.1.358: `additionalContext` reaches the model before its next step, `continue: false` ends the turn cleanly
//! with `terminal_reason` `hook_stopped`, and nothing of the conversation is lost.

use lico_text::lines;
use serde_json::{json, Value};

use super::{claude_mut, claude_ref, decided, send};
use crate::core::Shared;
use crate::session::Session;

const HOOK: &str = "lico-step";
/// How long the program waits for the answer, in seconds: it goes on without one.
const PATIENCE: u64 = 10;
/// The most of one text of a result that is counted, in bytes: the program itself cuts what is longer.
const MOST: usize = 100_000;
const LAST_WORD: &str = "[from lico | last step] This conversation is near its limit. After your next step the work goes on in an empty context, without a break, and what you say now is what you will know there. \
Before your next tool call write, in the language you speak with the person and in eight lines at most: what you are doing, what is done, what is open, and what comes next, with the paths, numbers and words that are needed for it. \
Then go on with the work as before, and say nothing else about this.";

/// How far the end of the turn has come.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(super) enum Step {
    #[default]
    Free,
    /// The program was given its last word.
    Told,
    Stopped,
}

pub(super) fn hooks() -> Value {
    json!({"PostToolBatch": [{"hookCallbackIds": [HOOK], "timeout": PATIENCE}]})
}

/// About how many tokens the results of a batch are: they are in no count of the program yet. A picture counts little, and a text the reader cut counts as long as it was.
fn weight(value: &Value) -> usize {
    match value {
        Value::String(text) => lines::cut_info(text).map_or(text.len(), |(head, more)| head.len() + more).min(MOST) * 2 / 7,
        Value::Array(all) => all.iter().map(weight).sum(),
        Value::Object(all) => all.iter().filter(|(key, _)| !matches!(key.as_str(), "data" | "base64")).map(|(_, v)| weight(v)).sum(),
        _ => 1,
    }
}

/// Answers the program when `message` says that a batch of tools has ended; false: it is another request.
pub(super) fn asked(shared: &Shared, s: &mut Session, message: &Value) -> bool {
    let request = &message["request"];
    let Some(id) = message["request_id"].as_str().filter(|id| !id.is_empty() && id.len() <= 64 && request["subtype"] == "hook_callback" && request["callback_id"] == HOOK) else { return false };
    let of_a_helper = !request["input"]["agent_id"].is_null(); // (a sub-agent has a conversation of its own)
    let Some(link) = claude_ref(&s.claude) else { return true };
    let (step, engaged) = (link.step, of_a_helper || !link.pending_inputs.is_empty() || link.anew.is_some());
    let near = if engaged { None } else { crate::hooks::ends_between_steps(shared, s, weight(&request["input"]["tool_calls"]) as u64) };
    let (next, answer) = match (near, step) {
        (None, step) => (step, json!({"continue": true})),
        (Some(false), Step::Free) => (Step::Told, json!({"continue": true, "hookSpecificOutput": {"hookEventName": "PostToolBatch", "additionalContext": LAST_WORD}})),
        (Some(_), _) => (Step::Stopped, json!({"continue": false, "stopReason": "lico: the work goes on in an empty context"})),
    };
    if let Some(link) = claude_mut(&mut s.claude) {
        if send(link, decided(id, answer), None).is_ok() {
            link.step = next;
        }
    }
    true
}

/// The turn is over: whether the host ended it between two steps. The person's stop, or an error, that came first is none of it.
pub(super) fn cut(s: &mut Session, message: &Value) -> bool {
    let step = claude_mut(&mut s.claude).map(|link| std::mem::take(&mut link.step));
    step == Some(Step::Stopped) && message["terminal_reason"] == "hook_stopped"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_results_of_a_batch_are_counted_as_long_as_they_were_and_a_picture_is_not() {
        let calls = |text: &str| json!([{"tool_name": "Read", "tool_response": [{"type": "text", "text": text}]}]);
        assert!((1_000..1_050).contains(&weight(&calls(&"x".repeat(3_500)))));
        assert!(weight(&calls(&format!("{}\u{1}35000", "x".repeat(3_500)))) > 10_000, "what the reader left out");
        assert!(weight(&calls(&"x".repeat(9_000_000))) < 30_000);
        assert!(weight(&json!([{"tool_response": {"base64": "x".repeat(500_000)}}])) < 10);
    }
}
