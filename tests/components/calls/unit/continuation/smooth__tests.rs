use super::*;

#[test]
fn it_goes_on_before_the_program_would_compact_and_never_over_the_limit_of_the_person() {
    assert_eq!(begins_at(Some(267_000), Some(1_000_000), 300_000), 237_000, "Claude names its point");
    assert_eq!(begins_at(None, Some(258_400), 300_000), 206_720, "Codex compacts at 245k");
    assert_eq!(begins_at(None, Some(1_048_576), 300_000), 300_000, "agy: the limit of the person");
    assert_eq!(begins_at(None, None, 300_000), 300_000);
    assert_eq!(begins_at(Some(400_000), None, 300_000), 300_000);
    assert_eq!(begins_at(Some(50_000), None, 300_000), 40_000, "a small point is not taken for nothing");
}

#[test]
fn only_a_session_that_rests_goes_on() {
    let made = || {
        let mut s = Session::new("s8a8a8a8a".into(), false, &std::env::temp_dir(), 500, 20);
        (s.provider, s.state, s.codex_thread) = ("claude", State::Running, Some("c".into()));
        s
    };
    assert!(rests(&made()));
    let stands_in_the_way: [(&str, fn(&mut Session)); 12] = [
        ("a turn", |s| s.busy = true),
        ("a question", |s| s.approvals.push((1, "x".into()))),
        ("an input that waits", |s| s.waiting.push(("r".into(), "x".into()))),
        ("a compaction", |s| s.compacting = true),
        ("a change that runs", |s| s.going_on = true),
        ("a change that was asked for", |s| s.renewing = true),
        ("a conversation that is being emptied", |s| s.emptying = Some(1)),
        ("a model that is being chosen", |s| s.choosing = true),
        ("a program that is gone", |s| s.state = State::Disconnected),
        ("a session that waits for the answer", |s| s.peer_turn.queue.push_back(("s1".into(), None, 1))),
        ("no conversation", |s| s.codex_thread = None),
        ("a local model", |s| s.provider = "local"),
    ];
    for (what, put) in &stands_in_the_way {
        let mut s = made();
        put(&mut s);
        assert!(!rests(&s), "{what}");
    }
    let mut s = made();
    s.busy = true;
    assert!(may_be_cut(&s), "a turn is what is cut");
    s.stopping = true;
    assert!(!may_be_cut(&s), "and not one that the person stops: its work would go on");
    for (what, put) in stands_in_the_way.iter().filter(|(what, _)| *what != "a turn") {
        let mut s = made();
        put(&mut s);
        assert!(!may_be_cut(&s), "{what}");
    }
    for provider in ["claude", "codex", "agy"] {
        let mut s = made();
        (s.provider, s.background) = (provider, 1);
        assert!(rests(&s), "background work of {provider} goes on");
        (s.busy, s.resting) = (true, true);
        assert_eq!(rests(&s), provider == "agy", "a turn of {provider} that only waits for it");
    }
}
