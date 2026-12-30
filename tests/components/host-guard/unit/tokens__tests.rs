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
