use super::*;
use crate::handoff::Scratch;
use lico_core::core::Config;
use lico_core::session::Session;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, RwLock};

fn at(base: Instant, millis: u64) -> Instant {
    base + Duration::from_millis(millis)
}

fn held(w: &Window, session: &str) -> usize {
    w.held(session)
}

/// 20 calls spread over the first 20 s, then the 21st at t=20 s: refused, and it counts.
fn spread(base: Instant) -> Window {
    let mut w = Window::default();
    for k in 0..20 {
        assert_eq!(w.take("a", at(base, k * 1000)), Ok(()), "call {k}");
    }
    assert!(w.take("a", at(base, 20_000)).is_err());
    w
}

#[test]
fn twenty_calls_in_a_minute_are_let_through_and_the_next_ones_are_refused_with_the_seconds_to_wait_and_a_refused_call_counts() {
    let (mut w, base) = (Window::default(), Instant::now());
    for k in 0..PER_MINUTE {
        assert_eq!(w.take("a", base), Ok(()), "call {k}");
    }
    assert_eq!(w.take("a", base), Err(60), "the 21st");
    assert_eq!(w.take("a", base), Err(60), "and the 22nd: the refused ones are counted, not forgiven");
    assert_eq!(w.take("a", at(base, 59_000)), Err(1), "one second before the end: every call so far is from the first instant");
    let mut fresh = Window::default();
    for _ in 0..PER_MINUTE {
        fresh.take("a", base).unwrap();
    }
    assert_eq!(fresh.take("a", at(base, 59_900)), Err(1), "a tenth of a second short of the end: wait one second, never zero");
    assert_eq!(fresh.take("b", base), Ok(()), "another session has a window of its own");
}

#[test]
fn the_window_slides_a_call_leaves_it_a_minute_after_it_was_made() {
    let base = Instant::now();
    let mut w = spread(base);
    assert_eq!(w.take("a", at(base, 21_000)), Err(41), "the refused calls count: the third call of the first minute has to leave, at 62 s");
    let mut w = spread(base);
    assert!(w.take("a", at(base, 60_000)).is_err(), "at 60 s only the first call has left: 19 of the minute and the refused one make 20");
    let mut w = spread(base);
    assert_eq!(w.take("a", at(base, 61_000)), Ok(()), "at 61 s the first two have left: 18 and the refused one, and this is the 20th");
}

#[test]
fn a_session_that_goes_on_asking_does_not_make_its_list_grow_and_an_idle_one_is_forgotten() {
    let (mut w, base) = (Window::default(), Instant::now());
    for _ in 0..10_000 {
        let _ = w.take("a", base);
    }
    assert!(held(&w, "a") <= 2 * PER_MINUTE, "{}", held(&w, "a"));
    assert!(w.take("a", at(base, 1000)).is_err());
    assert_eq!(w.take("b", at(base, 61_000)), Ok(()));
    assert_eq!(held(&w, "a"), 0, "a minute without a call and the session is not in the table");
    assert_eq!(held(&w, "b"), 1);
}

#[test]
fn line_count_and_lines_word_handle_empty_single_and_multiline() {
    assert_eq!(line_count(""), 0);
    assert_eq!(line_count("one"), 1);
    assert_eq!(line_count("one\n"), 1);
    assert_eq!(line_count("one\ntwo"), 2);
    assert_eq!(lines_word(0), "0 lines");
    assert_eq!(lines_word(1), "1 line");
    assert_eq!(lines_word(2), "2 lines");
}

#[test]
fn counted_formats_send_limit_error_on_overflow() {
    let w = Mutex::default();
    let base = Instant::now();
    for _ in 0..PER_MINUTE {
        assert_eq!(counted(&w, "s1", base), Ok(()));
    }
    let err = counted(&w, "s1", base).unwrap_err();
    assert!(err.starts_with("send_limit: at most 20 calls a minute from one session; wait 60 seconds"), "{err}");
}

#[test]
fn card_tail_and_card_line_format_quotes_hidden_counts_and_truncation() {
    assert_eq!(card_tail("hi", 0), " | 2 B | \"");
    assert_eq!(card_tail("a\nb", 1), " | 3 B, 2 lines | 1 hidden character removed | \"");
    assert_eq!(card_tail("abc", 5), " | 3 B | 5 hidden characters removed | \"");

    let quoted = card_line("send to 'a'", "say \"hi\"", 0);
    assert_eq!(quoted, "send to 'a' | 8 B | \"say 'hi'\"");

    let long = "x".repeat(250);
    let truncated = card_line("head", &long, 0);
    assert_eq!(truncated.chars().count(), CARD_CHARS);
    assert!(truncated.ends_with("\u{2026}\""), "{truncated}");
}

#[test]
fn takes_part_and_mention_hint_follow_provider_rules() {
    assert!(takes_part("claude") && takes_part("codex") && takes_part("agy"));
    assert!(!takes_part("local") && !takes_part("owner") && !takes_part(""));

    let claude = mention_hint("claude", "Bee", "sid-1", "room", "c123456");
    assert!(claude.contains("mcp__lico__send(to=\"sid-1\", text=...)"));
    assert!(!claude.contains("begins with"));

    let agy = mention_hint("agy", "Bee", "sid-1", "room", "c123456");
    assert!(agy.contains("begins with @Bee at the start of the line"));
    assert!(!agy.contains("mcp__lico__send"));
}

#[test]
fn refusal_explains_every_code_and_chain_depth_limit() {
    let dir = Scratch::new("call-limits-refusal");
    let cfg = Config {
        login_bin: None,
        login_args: Vec::new(),
        login_timeout: 60,
        log_dir: dir.0.join("log"),
        agent: PathBuf::new(),
        retain: 100,
        window: 100,
        queue_bytes: 1 << 20,
        payload: 4096,
        max_sessions: 8,
        codex: PathBuf::new(),
        codex_args: Vec::new(),
        claude: PathBuf::new(),
        claude_args: Vec::new(),
        cred_bin: PathBuf::new(),
        cred_args: Vec::new(),
        job_bin: PathBuf::new(),
        cred_dir: dir.0.join("cred"),
        workspace_root: dir.0.join("work"),
        handoff_dir: dir.0.join("handoff"),
        accounts_dir: dir.0.join("accounts"),
        registry_dir: dir.0.join("registry"),
        ssh_bin: PathBuf::new(),
        ssh_config: None,
        text: false,
        realistic_text: false,
    };
    std::fs::create_dir_all(dir.0.join("log")).unwrap();
    let shared = Arc::new(Shared {
        cfg,
        sessions: RwLock::new(Vec::new()),
        views: Mutex::new(HashMap::new()),
        started: Instant::now(),
        pending_creates: AtomicUsize::new(0),
        accounts: Default::default(),
        logins: Default::default(),
        clip: Default::default(),
        calls: Default::default(),
        panes: Default::default(),
    });
    let one = "s0000000000000001";
    let mut sess = Session::new(one.to_string(), false, &dir.0.join("log"), 100, 100);
    sess.incoming_hops = 3;
    shared.sessions.write().unwrap().push(Arc::new(Mutex::new(sess)));
    for code in ["unknown_session", "session_disconnected", "session_exited", "busy", "too_large", "bad_request", "other"] {
        let msg = refusal(&shared, one, code);
        assert!(msg.starts_with(&format!("{code}: ")) && msg.len() > code.len() + 10, "{msg}");
    }
    let depth = refusal(&shared, one, "chain_depth");
    assert!(depth.starts_with("chain_depth: ") && depth.contains("step 4") && depth.contains("limit is 4"), "{depth}");
}
