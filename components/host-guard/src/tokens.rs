//! Per-session provider token telemetry (`M07-P01`).
//!
//! Collects cumulative `input` and `output` token counts reported by official provider streams:
//! - Claude Code CLI (`stream-json`): live mid-turn `"assistant"` `message.usage` (`input_tokens` +
//!   `cache_creation_input_tokens` + `cache_read_input_tokens`, `output_tokens`) keyed by `message.id`,
//!   reconciled on `"result"` `usage` so multi-call turns update live without double-counting.
//! - Codex `app-server`: `"thread/tokenUsage/updated"` (`tokenUsage.total` `inputTokens` +
//!   `cachedInputTokens`, `outputTokens`) and turn-completion `usage` payloads, folded cleanly across
//!   session reconnects.
//!
//! - agy (ACP): the `usage_update` of a turn (`_meta.antigravity.turnUsage`, counted from the start of the turn), kept as the turn that runs and added to the
//!   total when the turn ends (M31-P07d).
//!
//! How full the conversation is (M31-P07f) is a figure of its own: what the last request of the conversation itself carried, and the size of the model's window as the program says it
//! (Claude Code: `usage` of the last answer that is no sub-agent's, `modelUsage.<model>.contextWindow` of the result, `compact_boundary`; Codex: `last.totalTokens` and `modelContextWindow`;
//! agy: `used` and `size` of a `usage_update`). A window the program has not named stays unknown: no size is guessed from the name of a model.
//!
//! Unreported is never guessed: `annotate` omits `"tokens"` until a provider emits at least one usage
//! payload (or persisted counts are restored from `sessions.json`).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

#[derive(Clone, Debug, Default)]
struct TokenEntry {
    seen: bool,
    completed_in: u64,
    completed_out: u64,
    open_claude_msgs: HashMap<String, (u64, u64)>,
    anon_seq: u64,
    codex_base_in: u64,
    codex_base_out: u64,
    /// What each thread of the Codex program that runs has used so far: the main one and every agent count for themselves (M36-P05).
    codex_threads: HashMap<String, (u64, u64)>,
    agy_turn: (u64, u64, u64),
    /// What the conversation holds now and the size of its window (0: not known), and the model of the last answer (Claude Code names the window by the model).
    fill: (u64, u64),
    fill_model: String,
    /// From how many tokens on the program makes the conversation shorter by itself, when the person set that for it.
    compacts_at: Option<u64>,
    /// The program was asked for it and has not answered yet.
    compacts_awaited: bool,
}

impl TokenEntry {
    fn open_claude_sum(&self) -> (u64, u64) {
        self.open_claude_msgs.values().fold((0, 0), |(ai, ao), &(i, o)| (ai.saturating_add(i), ao.saturating_add(o)))
    }

    fn codex_sum(&self) -> (u64, u64) {
        self.codex_threads.values().fold((0, 0), |(ai, ao), &(i, o)| (ai.saturating_add(i), ao.saturating_add(o)))
    }

    fn totals(&self) -> (u64, u64) {
        let ((ci, co), (ti, to)) = (self.open_claude_sum(), self.codex_sum());
        let inp = self
            .completed_in
            .saturating_add(ci)
            .saturating_add(self.codex_base_in)
            .saturating_add(ti)
            .saturating_add(self.agy_turn.0);
        let out = self
            .completed_out
            .saturating_add(co)
            .saturating_add(self.codex_base_out)
            .saturating_add(to)
            .saturating_add(self.agy_turn.1);
        (inp, out)
    }
}

fn store() -> &'static Mutex<HashMap<String, TokenEntry>> {
    static STORE: OnceLock<Mutex<HashMap<String, TokenEntry>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn u64_any(obj: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|k| obj.get(*k).and_then(Value::as_u64))
}

/// Extract `(total_input_tokens, output_tokens)` from a Claude or Codex usage object.
fn extract_usage_pair(usage: &Value) -> Option<(u64, u64)> {
    if !usage.is_object() {
        return None;
    }
    let raw_in = u64_any(usage, &["input_tokens", "inputTokens"]);
    let raw_out = u64_any(usage, &["output_tokens", "outputTokens"]);
    if raw_in.is_none() && raw_out.is_none() {
        return None;
    }
    let cache_create = u64_any(usage, &["cache_creation_input_tokens", "cacheCreationInputTokens"]).unwrap_or(0);
    let cache_read = u64_any(usage, &["cache_read_input_tokens", "cached_input_tokens", "cachedInputTokens"]).unwrap_or(0);
    // Note: in Anthropic API usage, `input_tokens` is uncached input and cache_* are separate; in OpenAI/Codex
    // `inputTokens` already includes `cachedInputTokens` when `cachedInputTokens <= inputTokens`.
    let base_in = raw_in.unwrap_or(0);
    let is_camel = usage.get("inputTokens").is_some() || usage.get("outputTokens").is_some();
    let total_in = if is_camel {
        base_in.max(cache_read)
    } else {
        base_in.saturating_add(cache_create).saturating_add(cache_read)
    };
    Some((total_in, raw_out.unwrap_or(0)))
}

/// Observe live mid-turn usage on a Claude `"assistant"` stream event.
pub fn observe_claude_assistant(session: &str, message: &Value) {
    if session.is_empty() {
        return;
    }
    let inner = &message["message"];
    let usage = if inner["usage"].is_object() { &inner["usage"] } else { &message["usage"] };
    let Some((inp, out)) = extract_usage_pair(usage) else { return };
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.entry(session.to_string()).or_default();
    let key = match inner["id"].as_str().filter(|s| !s.is_empty()) {
        Some(id) => id.to_string(),
        None => {
            entry.anon_seq += 1;
            format!("__anon_{}", entry.anon_seq)
        }
    };
    entry.open_claude_msgs.insert(key, (inp, out));
    entry.seen = true;
    // a sub-agent has a conversation of its own, and a line the program made up itself carries no request
    if message["parent_tool_use_id"].is_null() && inp > 0 {
        let model = inner["model"].as_str().unwrap_or("");
        if entry.fill_model != model {
            (entry.fill.1, entry.fill_model) = (if entry.fill_model.is_empty() { entry.fill.1 } else { 0 }, model.to_string()); // another model, another window
        }
        entry.fill.0 = inp;
    }
}

/// The size of the window of `model` in the `modelUsage` of a result: the entry of that name, of that name with the mark of the long window, or whose plain name it is. Where two are it, the
/// smallest one that holds what is used.
fn window_of(usage: &Value, model: &str, used: u64) -> Option<u64> {
    let of_it = |(name, about): (&String, &Value)| {
        let it = name == model || name.strip_suffix("[1m]") == Some(model) || about["canonicalModel"] == model;
        it.then(|| about["contextWindow"].as_u64()).flatten().filter(|&size| size > 0)
    };
    let sizes: Vec<u64> = usage.as_object()?.iter().filter_map(of_it).collect();
    sizes.iter().copied().filter(|&size| size >= used).min().or(sizes.into_iter().max())
}

/// Claude Code made the conversation shorter (`compact_boundary`): what it holds now is what the program says, or not known until the next answer.
pub fn observe_claude_compacted(session: &str, message: &Value) {
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = guard.get_mut(session) {
        entry.fill.0 = compacted_to(message).unwrap_or(0);
        lico_core::flags::mark_dirty();
    }
}

/// What a `compact_boundary` says the conversation holds after it (the stream and the record of the program spell it differently).
pub fn compacted_to(message: &Value) -> Option<u64> {
    ["/compact_metadata/post_tokens", "/compactMetadata/postTokens"].iter().find_map(|at| message.pointer(at)?.as_u64())
}

/// What the conversation holds and the size of its window, as a program says both (agy), or as they were kept; 0 is not known and changes nothing.
pub fn observe_fill(session: &str, used: u64, size: u64) {
    if session.is_empty() || (used == 0 && size == 0) {
        return;
    }
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let fill = &mut guard.entry(session.to_string()).or_default().fill;
    *fill = (if used > 0 { used } else { fill.0 }, if size > 0 { size } else { fill.1 });
    lico_core::flags::mark_dirty();
}

/// What the record of a session says when its program made the conversation shorter, by itself or because it was asked to.
pub const COMPACTED: &str = "[compacted] The conversation so far was shortened to its gist. The session goes on, and what it runs in the background runs on.";
/// The same when it was to be made shorter and was not (M36-P08); and when the host has no way to see whether it was.
pub const NOT_COMPACTED: &str = "[not compacted] The conversation could not be shortened. The session goes on in it as it was, with all that it runs.";
pub const NOT_SEEN: &str = "[not compacted] The program ended its shortening, and Lico cannot see here whether the conversation is shorter. The session goes on.";

/// What the conversation holds is not known until the next answer: it was made shorter, or another one was begun in its place. The size of the window stays.
pub fn forget_fill(session: &str) {
    if let Some(entry) = store().lock().unwrap_or_else(|e| e.into_inner()).get_mut(session) {
        entry.fill.0 = 0;
        lico_core::flags::mark_dirty();
    }
}

/// What the conversation holds now and the size of its window (none: the program has not said it); nothing while it is not known what it holds.
pub fn fill(session: &str) -> Option<(u64, Option<u64>)> {
    let guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let (used, size) = guard.get(session)?.fill;
    (used > 0).then_some((used, (size > 0).then_some(size)))
}

/// `fill` as the status and `sessions.json` say it: `{"used": N, "size": M or null}`, with `compacts_at` when the program makes the conversation shorter by itself.
pub fn fill_json(session: &str) -> Option<Value> {
    let mut said = fill(session).map(|(used, size)| json!({"used": used, "size": size}))?;
    if let Some(at) = compacts_at(session) {
        said["compacts_at"] = json!(at);
    }
    if store().lock().unwrap_or_else(|e| e.into_inner()).get(session).is_some_and(|e| e.compacts_awaited) {
        said["compacts_awaited"] = json!(true);
    }
    Some(said)
}

pub fn compacts_at(session: &str) -> Option<u64> {
    store().lock().unwrap_or_else(|e| e.into_inner()).get(session)?.compacts_at
}

/// The program is asked for it: until it has answered nobody knows whether the person's limit or the program's own point counts.
pub fn await_compacts_at(session: &str) {
    store().lock().unwrap_or_else(|e| e.into_inner()).entry(session.to_string()).or_default().compacts_awaited = true;
}

pub fn observe_compacts_at(session: &str, at: Option<u64>) {
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    if at.is_some() || guard.contains_key(session) {
        let entry = guard.entry(session.to_string()).or_default();
        entry.compacts_awaited = false;
        if std::mem::replace(&mut entry.compacts_at, at) != at {
            lico_core::flags::mark_dirty();
        }
    }
}

/// Where Claude Code makes a conversation shorter by itself (its answer to `get_context_usage`, measured with 2.1.358): only what the person set (`autoCompactWindow` in its settings) counts. A
/// value the program chose itself is of its model and may be five times what the person wants a conversation to hold.
pub fn claude_compacts_at(answer: &Value) -> Option<u64> {
    let own = !matches!(answer["autocompactSource"].as_str(), None | Some("model-default" | "experiment" | "auto"));
    answer["autoCompactThreshold"].as_u64().filter(|at| own && *at > 0 && answer["isAutoCompactEnabled"] == true)
}

/// Reconcile turn usage on a Claude `"result"` stream event.
pub fn observe_claude_result(session: &str, message: &Value) {
    if session.is_empty() {
        return;
    }
    let res_pair = extract_usage_pair(&message["usage"]);
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let Some(entry) = (if res_pair.is_some() {
        Some(guard.entry(session.to_string()).or_default())
    } else {
        guard.get_mut(session)
    }) else {
        return;
    };
    if let Some(size) = window_of(&message["modelUsage"], &entry.fill_model, entry.fill.0) {
        entry.fill.1 = size;
        lico_core::flags::mark_dirty();
    }
    let (open_in, open_out) = entry.open_claude_sum();
    entry.open_claude_msgs.clear();
    if let Some((turn_in, turn_out)) = res_pair {
        entry.completed_in = entry.completed_in.saturating_add(turn_in.max(open_in));
        entry.completed_out = entry.completed_out.saturating_add(turn_out.max(open_out));
        entry.seen = true;
        lico_core::flags::mark_dirty();
    } else if open_in > 0 || open_out > 0 {
        entry.completed_in = entry.completed_in.saturating_add(open_in);
        entry.completed_out = entry.completed_out.saturating_add(open_out);
        lico_core::flags::mark_dirty();
    }
}

/// Fold prior Codex thread counters into base before a new `codex app-server` process starts.
pub fn on_codex_spawn(session: &str) {
    if session.is_empty() {
        return;
    }
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = guard.get_mut(session) {
        let (inp, out) = entry.codex_sum();
        entry.codex_base_in = entry.codex_base_in.saturating_add(inp);
        entry.codex_base_out = entry.codex_base_out.saturating_add(out);
        entry.codex_threads.clear();
    }
}

/// The most threads of one program that are counted: an agent more is counted nowhere.
const THREADS: usize = 256;

/// Observe Codex `"thread/tokenUsage/updated"` or `"turn/completed"` notifications. `main`: they are of the main thread, which alone says how full the conversation is (M36-P05).
pub fn observe_codex(session: &str, method: &str, params: &Value, main: bool) {
    if session.is_empty() {
        return;
    }
    let thread = params["threadId"].as_str().unwrap_or("");
    if method == "thread/tokenUsage/updated" {
        let total_obj = params
            .pointer("/tokenUsage/total")
            .or_else(|| params.pointer("/token_usage/total"))
            .unwrap_or(&params["tokenUsage"]);
        let said = |at: &str| params.pointer(at).and_then(Value::as_u64).unwrap_or(0);
        if main { observe_fill(session, said("/tokenUsage/last/totalTokens"), said("/tokenUsage/modelContextWindow")); }
        if let Some((inp, out)) = extract_usage_pair(total_obj) {
            let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
            let entry = guard.entry(session.to_string()).or_default();
            if entry.codex_threads.len() < THREADS || entry.codex_threads.contains_key(thread) {
                let of = entry.codex_threads.entry(thread.to_string()).or_default();
                *of = (of.0.max(inp), of.1.max(out));
            }
            entry.seen = true;
            lico_core::flags::mark_dirty();
        }
        return;
    }
    if method == "turn/completed" {
        let turn_usage = params.pointer("/turn/usage").or_else(|| params.get("usage"));
        if let Some(u) = turn_usage {
            if let Some((inp, out)) = extract_usage_pair(u) {
                let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
                let entry = guard.entry(session.to_string()).or_default();
                if !entry.codex_threads.contains_key(thread) {
                    entry.completed_in = entry.completed_in.saturating_add(inp);
                    entry.completed_out = entry.completed_out.saturating_add(out);
                }
                entry.seen = true;
                lico_core::flags::mark_dirty();
            }
        }
    }
}

/// What a turn of agy has used so far (the program counts from the start of the turn, so a later count of the same turn takes the place of the earlier one).
/// `again` is the part of `input` that came from the cache.
pub fn observe_agy(session: &str, input: u64, again: u64, output: u64) {
    if session.is_empty() {
        return;
    }
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.entry(session.to_string()).or_default();
    entry.agy_turn = (entry.agy_turn.0.max(input), entry.agy_turn.1.max(output), entry.agy_turn.2.max(again));
    entry.seen = true;
    lico_core::flags::mark_dirty();
}

/// A turn of agy ended: what it used is of the total now, and the next turn counts from nothing. Answers what it read for the first time, what came
/// from the cache and what it wrote.
pub fn agy_turn_ended(session: &str) -> [u64; 3] {
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let Some(entry) = guard.get_mut(session) else { return [0; 3] };
    let (input, output, again) = std::mem::take(&mut entry.agy_turn);
    entry.completed_in = entry.completed_in.saturating_add(input);
    entry.completed_out = entry.completed_out.saturating_add(output);
    [input.saturating_sub(again), again, output]
}

/// Restore persisted token totals from `sessions.json` during host recovery.
pub fn restore(session: &str, input: u64, output: u64) {
    if session.is_empty() {
        return;
    }
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.entry(session.to_string()).or_default();
    entry.completed_in = input;
    entry.completed_out = output;
    entry.seen = true;
}

/// Snapshot `(input, output)` for `sessions.json` persistence when observed.
pub fn persisted_pair(session: &str) -> Option<(u64, u64)> {
    let guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.get(session)?;
    entry.seen.then(|| entry.totals())
}

/// Attach `"tokens": {"input": N, "output": M}` to a session's status object when observed.
pub fn annotate(entry: &mut Value, session: &str) {
    if let Some((inp, out)) = persisted_pair(session) {
        entry["tokens"] = json!({"input": inp, "output": out});
    }
    if let Some(fill) = fill_json(session) {
        entry["context"] = fill;
    }
}

/// Remove stored token telemetry when a session is purged.
pub fn forget(session: &str) {
    if !session.is_empty() {
        store().lock().unwrap_or_else(|e| e.into_inner()).remove(session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_live_assistant_and_result_reconcile_without_double_counting() {
        let sid = "s_tok_claude_test";
        forget(sid);
        assert_eq!(persisted_pair(sid), None);

        observe_claude_assistant(
            sid,
            &json!({"type": "assistant", "message": {"id": "msg_1", "usage": {"input_tokens": 120, "cache_read_input_tokens": 1000, "output_tokens": 45}}}),
        );
        assert_eq!(persisted_pair(sid), Some((1120, 45)));

        // Streaming update for same msg_1 replaces msg_1 rather than adding twice
        observe_claude_assistant(
            sid,
            &json!({"type": "assistant", "message": {"id": "msg_1", "usage": {"input_tokens": 120, "cache_read_input_tokens": 1000, "output_tokens": 80}}}),
        );
        assert_eq!(persisted_pair(sid), Some((1120, 80)));

        // Second API call in same turn
        observe_claude_assistant(
            sid,
            &json!({"type": "assistant", "message": {"id": "msg_2", "usage": {"input_tokens": 50, "cache_creation_input_tokens": 200, "output_tokens": 30}}}),
        );
        assert_eq!(persisted_pair(sid), Some((1370, 110)));

        // Turn result locks in the turn total cleanly
        observe_claude_result(
            sid,
            &json!({"type": "result", "subtype": "success", "usage": {"input_tokens": 170, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 200, "output_tokens": 110}}),
        );
        assert_eq!(persisted_pair(sid), Some((1370, 110)));
        forget(sid);
    }

    #[test]
    fn how_full_a_conversation_is_follows_the_last_request_of_the_conversation_itself_and_the_window_the_program_names() {
        let sid = "s_fill_claude_test";
        forget(sid);
        let answer = |id: &str, model: &str, read: u64, parent: Value| json!({"type": "assistant", "parent_tool_use_id": parent, "message": {"id": id, "model": model, "usage": {"input_tokens": 2, "cache_read_input_tokens": read, "output_tokens": 9}}});
        observe_claude_assistant(sid, &answer("m1", "big", 99_998, Value::Null));
        assert_eq!(fill(sid), Some((100_000, None)), "no size before the program names one");
        observe_claude_assistant(sid, &answer("m2", "small", 5_000, json!("toolu_1")));
        observe_claude_assistant(sid, &answer("m3", "<synthetic>", 0, Value::Null).as_object().map(|m| { let mut m = m.clone(); m["message"]["usage"] = json!({"input_tokens": 0, "output_tokens": 0}); Value::Object(m) }).unwrap());
        assert_eq!(fill(sid), Some((100_000, None)), "a sub-agent and a line of the program's own are not the conversation");
        observe_claude_result(sid, &json!({"type": "result", "modelUsage": {"small": {"contextWindow": 200_000}, "big[1m]": {"contextWindow": 1_000_000}}}));
        assert_eq!(fill(sid), Some((100_000, Some(1_000_000))), "the window of the model that answered, not of the sub-agent's");
        let mut entry = json!({});
        annotate(&mut entry, sid);
        assert_eq!(entry["context"], json!({"used": 100_000, "size": 1_000_000}));
        observe_claude_compacted(sid, &json!({"type": "system", "subtype": "compact_boundary", "compact_metadata": {"trigger": "manual", "pre_tokens": 100_000, "post_tokens": 7_000}}));
        assert_eq!(fill(sid), Some((7_000, Some(1_000_000))));
        observe_claude_compacted(sid, &json!({"compact_metadata": {"trigger": "manual", "pre_tokens": 100_000}}));
        assert_eq!(fill(sid), None, "not known until the next answer");
        observe_claude_assistant(sid, &answer("m4", "small", 8_000, Value::Null));
        assert_eq!(fill(sid), Some((8_002, None)), "another model has another window");
        forget(sid);

        let codex = "s_fill_codex_test";
        forget(codex);
        observe_codex(codex, "thread/tokenUsage/updated", &json!({"tokenUsage": {"total": {"inputTokens": 900_000, "outputTokens": 10}, "last": {"totalTokens": 136_000}, "modelContextWindow": 272_000}}), true);
        assert_eq!(fill(codex), Some((136_000, Some(272_000))), "the last request, not the sum of all");
        observe_fill(codex, 0, 0);
        assert_eq!(fill(codex), Some((136_000, Some(272_000))), "nothing said changes nothing");
        forget(codex);
    }

    #[test]
    fn codex_thread_token_usage_accumulates_across_reconnects() {
        let sid = "s_tok_codex_test";
        forget(sid);
        observe_codex(
            sid,
            "thread/tokenUsage/updated",
            &json!({"tokenUsage": {"total": {"inputTokens": 4500, "cachedInputTokens": 3000, "outputTokens": 620}}}),
            true,
        );
        assert_eq!(persisted_pair(sid), Some((4500, 620)));

        on_codex_spawn(sid);
        observe_codex(
            sid,
            "thread/tokenUsage/updated",
            &json!({"tokenUsage": {"total": {"inputTokens": 1500, "outputTokens": 180}}}),
            true,
        );
        assert_eq!(persisted_pair(sid), Some((6000, 800)));
        forget(sid);
    }

    #[test]
    fn each_thread_counts_for_itself_and_the_main_one_says_how_full_it_is() {
        let sid = "s_tok_codex_threads_test";
        forget(sid);
        let said = |thread: &str, input: u64, last: u64| json!({"threadId": thread, "tokenUsage": {"total": {"inputTokens": input, "outputTokens": 10}, "last": {"totalTokens": last}, "modelContextWindow": 272_000}});
        let used = "thread/tokenUsage/updated";
        observe_codex(sid, used, &said("main", 1_000, 900), true);
        observe_codex(sid, used, &said("agent", 50_000, 48_000), false);
        assert_eq!((persisted_pair(sid), fill(sid)), (Some((51_000, 20)), Some((900, Some(272_000)))), "an agent is counted, and fills a conversation of its own");
        observe_codex(sid, used, &said("agent", 60_000, 9_000), false);
        observe_codex(sid, used, &said("new", 2_000, 1_900), true);
        assert_eq!((persisted_pair(sid), fill(sid)), (Some((63_000, 30)), Some((1_900, Some(272_000)))), "another main thread of the same program begins at nothing and adds to what was used");
        on_codex_spawn(sid);
        observe_codex(sid, used, &said("new", 100, 100), true);
        assert_eq!(persisted_pair(sid), Some((63_100, 40)), "the next program counts anew");
        forget(sid);
    }
}
