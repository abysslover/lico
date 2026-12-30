use super::*;

#[test]
fn a_link_said_in_words_is_the_same_link_again() {
    let pipes = || {
        let (a, b) = std::io::pipe().unwrap();
        lico_procs::pipes(b, a).0
    };
    let mut one = link(mpsc::sync_channel(1).0, pipes(), Some("k".into()), "/w".into());
    (one.active_turn, one.compacting, one.next_rpc, one.ready, one.goal_waits) = (Some("t1".into()), true, 9, true, true);
    one.shorten = vec!["r1".into()];
    one.held = vec![("r2".into(), "words".into())];
    one.pending = [(1, Pending::RateLimits), (2, Pending::Turn("r3".into())), (3, Pending::Compact(vec!["r4".into(), "r5".into()])), (4, Pending::Steer("r6".into(), "more".into(), vec!["data:image/png;base64,QQ==".into()])), (5, Pending::Interrupt), (6, Pending::Goal(goal::Step::On)), (8, Pending::Goal(goal::Step::Asked("r7".into(), true))), (9, Pending::Goal(goal::Step::Settings(Some("r8".into()), "a line".into())))].into();
    one.approval_map.insert(7, json!({"id": 3}));
    one.buffers.insert("i".into(), "half a li".into());
    one.streamed.insert("c1".into());
    one.commands.started("c", "sleep 100", 5);
    one.commands.answered();
    one.commands.turn_over(true);
    one.steered = vec![("r9".into(), "words on their way".into())];
    one.threads.names(Some("main"), |_| false, &json!({"threadId": "main", "item": {"type": "subAgentActivity", "agentThreadId": "one", "agentPath": "/root/one"}}), 5);
    one.threads.hears("turn/started", &json!({"threadId": "one", "turn": {"id": "t2"}}), Some("main"), 6);
    let words = said(&one);
    let two = of(&words, mpsc::sync_channel(1).0, pipes()).unwrap();
    let sorted = |mut v: Value| {
        v["pending"].as_array_mut().unwrap().sort_by_key(|p| p[0].as_i64());
        v
    };
    assert_eq!(sorted(said(&two)), sorted(words.clone()));
    assert!(two.streamed.contains("c1"));
    assert_eq!((two.ready, two.commands.left().len(), two.goal_waits, two.threads.at_work().len()), (true, 1, true, 1));
    let mut before = words.clone();
    before.as_object_mut().unwrap().remove("threads");
    before.as_object_mut().unwrap().remove("streamed");
    let old = of(&before, mpsc::sync_channel(1).0, pipes()).unwrap();
    assert!(old.threads.at_work().is_empty() && old.streamed.is_empty(), "a build that knew no agents or streamed set is gone on with");
    let mut unknown = words;
    unknown["pending"] = json!([[1, ["other"]]]);
    assert!(of(&unknown, mpsc::sync_channel(1).0, pipes()).is_none(), "a request this build does not know is not taken for another");
}
