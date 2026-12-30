use super::*;

#[test]
fn who_closed_a_session_is_recorded_shown_and_cleared_when_it_resumes() {
    record("g_s1", Some("guard"));
    record("g_s2", None);
    record("g_s3", Some("anything else"));
    assert_eq!((closed_by("g_s1"), closed_by("g_s2"), closed_by("g_s3"), closed_by("g_none")), (Some("guard"), Some("person"), Some("person"), None), "only the exact word guard is the guard");
    clear("g_s1");
    assert_eq!(closed_by("g_s1"), None);
}

fn entry(id: &str, kb: u64, activity: &str, approvals: usize) -> Value {
    serde_json::json!({"session": id, "generation": 3, "state": "running", "activity": activity, "approvals": vec![1; approvals], "memory": {"max_rss_kb": kb}})
}

#[test]
fn the_main_agent_is_warned_once_for_each_red_episode_only_when_it_is_idle_and_never_with_a_name_it_did_not_get_cleaned() {
    let cfg = Config { main_agent: Some("main".into()), ..Config::default() };
    let mut st = State::default();
    let t = 5_000_000;
    let mut heavy = entry("w1", 520 * 1024, "working", 0);
    heavy["name"] = serde_json::json!("builder\u{1b}[31m");
    let mut all = vec![entry("main", 50 * 1024, "idle", 0), heavy];
    let (id, text, key) = plan_warning(&all, &cfg, &mut st, t, None).expect("a warning");
    assert_eq!(key, "w1");
    assert_eq!(id, "main");
    assert!(text.contains("w1") && text.contains("520 MB") && text.contains("lico session close w1") && !text.contains('\u{1b}'), "{text}");
    assert!(plan_warning(&all, &cfg, &mut st, t, None).is_none(), "once for the episode");
    all[1] = entry("w1", 100 * 1024, "working", 0);
    assert!(plan_warning(&all, &cfg, &mut st, t, None).is_none());
    all[1] = entry("w1", 520 * 1024, "working", 0);
    assert!(plan_warning(&all, &cfg, &mut st, t, None).is_some(), "a new episode after it left red");
    // not while the main agent works, asks or is typed to; the episode is kept for later
    let mut st = State::default();
    for busy in [entry("main", 1, "working", 0), entry("main", 1, "idle", 1)] {
        all[0] = busy;
        assert!(plan_warning(&all, &cfg, &mut st, t, None).is_none());
    }
    all[0] = entry("main", 1, "idle", 0);
    st.typed.insert("main".into(), t - 1_000);
    assert!(plan_warning(&all, &cfg, &mut st, t, None).is_none(), "the person is typing to the main agent");
    assert!(plan_warning(&all, &cfg, &mut st, t + 40_000, None).is_some(), "later, at an idle moment, it is still sent");
    // switched off, or no main agent marked
    assert!(plan_warning(&all, &Config { warn_main: false, ..cfg.clone() }, &mut State::default(), t, None).is_none());
    assert!(plan_warning(&all, &Config::default(), &mut State::default(), t, None).is_none());
    // the machine
    let quiet = vec![entry("main", 1, "idle", 0)];
    let total = 20 * 1024 * 1024;
    let mut st = State::default();
    assert!(plan_warning(&quiet, &cfg, &mut st, t, Some((total / 4, total))).is_none());
    let (_, text, _) = plan_warning(&quiet, &cfg, &mut st, t, Some((total / 20, total))).expect("the machine is red");
    assert!(text.contains("1 sessions") && text.contains("5 percent"), "{text}");
    assert!(plan_warning(&quiet, &cfg, &mut st, t, Some((total / 20, total))).is_none(), "once for the episode");
}

fn entry_rss(id: &str, max_kb: u64, rss_kb: u64, activity: &str) -> Value {
    serde_json::json!({"session": id, "generation": 3, "state": "running", "activity": activity, "approvals": [], "memory": {"max_rss_kb": max_kb, "rss_kb": rss_kb}})
}

#[test]
fn after_the_warning_to_the_main_agent_the_auto_close_waits_two_minutes_and_without_a_main_agent_it_does_not_wait() {
    let cfg = Config { auto_close: true, main_agent: Some("main".into()), ..Config::default() };
    let all = vec![entry("main", 50 * 1024, "idle", 0), entry("w1", 520 * 1024, "idle", 0)];
    let ids = |p: Vec<(String, i64)>| p.into_iter().map(|(i, _)| i).collect::<Vec<_>>();
    let mut st = State::default();
    let t = 9_000_000;
    assert!(plan_warning(&all, &cfg, &mut st, t, None).is_some(), "the warning goes first");
    assert!(plan(&all, &cfg, &mut st, t, None).is_empty(), "and the close waits for the grace");
    assert!(plan(&all, &cfg, &mut st, t + GRACE_MS - 1, None).is_empty());
    assert_eq!(ids(plan(&all, &cfg, &mut st, t + GRACE_MS, None)), ["w1"], "still red after two minutes: closed");
    // no main agent marked, nobody to warn: no grace
    let none = Config { main_agent: None, ..cfg.clone() };
    assert_eq!(ids(plan(&all, &none, &mut State::default(), t, None)), ["w1"]);
    // the session left red: the next episode is warned again and waits again
    let mut st = State::default();
    assert!(plan_warning(&all, &cfg, &mut st, t, None).is_some());
    let calm = vec![entry("main", 1, "idle", 0), entry("w1", 100 * 1024, "idle", 0)];
    assert!(plan_warning(&calm, &cfg, &mut st, t + 10, None).is_none());
    assert!(plan_warning(&all, &cfg, &mut st, t + 20, None).is_some(), "a new episode");
    assert!(plan(&all, &cfg, &mut st, t + 21, None).is_empty());
}

#[test]
fn a_heavy_session_is_not_closed_before_the_main_agent_could_be_warned_but_not_for_ever_and_a_failed_delivery_is_tried_again() {
    let cfg = Config { auto_close: true, main_agent: Some("main".into()), ..Config::default() };
    let ids = |p: Vec<(String, i64)>| p.into_iter().map(|(i, _)| i).collect::<Vec<_>>();
    let t = 7_000_000;
    // the main agent works: no warning can go, and the close holds (it would otherwise close the session with no warning and no grace)
    let busy = vec![entry("main", 50 * 1024, "working", 0), entry("w1", 520 * 1024, "idle", 0)];
    let mut st = State::default();
    assert!(plan_warning(&busy, &cfg, &mut st, t, None).is_none());
    assert!(plan(&busy, &cfg, &mut st, t, None).is_empty(), "held for the warning");
    assert!(plan(&busy, &cfg, &mut st, t + WARN_WAIT_MS - 1, None).is_empty());
    assert_eq!(ids(plan(&busy, &cfg, &mut st, t + WARN_WAIT_MS, None)), ["w1"], "five minutes without an idle moment of the main agent: closed anyway");
    // the main agent is not running at all: nobody to wait for
    let gone = vec![serde_json::json!({"session": "main", "generation": 1, "state": "closed", "activity": "idle", "approvals": [], "memory": {}}), entry("w1", 520 * 1024, "idle", 0)];
    assert_eq!(ids(plan(&gone, &cfg, &mut State::default(), t, None)), ["w1"]);
    // the switch for the warning off: no wait either
    assert_eq!(ids(plan(&busy, &Config { warn_main: false, ..cfg.clone() }, &mut State::default(), t, None)), ["w1"]);
    // the episode ended while it waited: the next one waits from its own start
    let calm = vec![entry("main", 50 * 1024, "working", 0), entry("w1", 100 * 1024, "idle", 0)];
    assert!(plan(&calm, &cfg, &mut st, t + WARN_WAIT_MS + 10, None).is_empty());
    assert!(plan(&busy, &cfg, &mut st, t + WARN_WAIT_MS + 20, None).is_empty(), "a new episode waits again");
    // a delivery that failed: the episode is open again, tried again after RETRY_MS, and the grace runs from the first try
    let idle = vec![entry("main", 50 * 1024, "idle", 0), entry("w1", 520 * 1024, "idle", 0)];
    let mut st = State::default();
    let (_, _, key) = plan_warning(&idle, &cfg, &mut st, t, None).expect("the first try");
    st.episodes.warn_main(&key, Level::Ok); // what `warn_failed` does
    assert!(plan_warning(&idle, &cfg, &mut st, t + RETRY_MS - 1, None).is_none(), "not at every tick");
    assert!(plan_warning(&idle, &cfg, &mut st, t + RETRY_MS, None).is_some(), "again after the retry time");
    assert!(plan(&idle, &cfg, &mut st, t + GRACE_MS - 1, None).is_empty());
    assert_eq!(ids(plan(&idle, &cfg, &mut st, t + GRACE_MS, None)), ["w1"], "the grace counts from the first try: a main agent that never answers does not hold it for ever");
}

#[test]
fn a_red_machine_closes_the_heaviest_idle_session_that_is_not_the_main_agent_one_at_a_time_two_minutes_apart() {
    let cfg = Config { auto_close: true, main_agent: Some("main".into()), ..Config::default() };
    let total = 20 * 1024 * 1024;
    let red = Some((total / 20, total));
    let all = vec![
        entry_rss("main", 300 * 1024, 900 * 1024, "idle"),
        entry_rss("a", 200 * 1024, 300 * 1024, "idle"),
        entry_rss("b", 300 * 1024, 600 * 1024, "idle"),
        entry_rss("busy", 300 * 1024, 2000 * 1024, "working"),
    ];
    let ids = |p: Vec<(String, i64)>| p.into_iter().map(|(i, _)| i).collect::<Vec<_>>();
    let mut st = State::default();
    let t = 4_000_000;
    assert!(plan_warning(&all, &cfg, &mut st, t, red).is_some(), "the machine warning goes first");
    assert!(plan(&all, &cfg, &mut st, t, red).is_empty(), "grace");
    assert_eq!(ids(plan(&all, &cfg, &mut st, t + GRACE_MS, red)), ["b"], "the heaviest IDLE session that is not the main agent");
    assert_eq!(ids(plan(&all, &cfg, &mut st, t + GRACE_MS + 1_000, red)), ["b"], "until the close has really happened it is still the one chosen");
    st.mark_closed("b", t + GRACE_MS + 1_000);
    assert!(plan(&all, &cfg, &mut st, t + GRACE_MS + 2_000, red).is_empty(), "one at a time");
    let mut again = all.clone();
    again[2] = entry_rss("b", 300 * 1024, 100 * 1024, "idle");
    assert_eq!(ids(plan(&again, &cfg, &mut st, t + 2 * GRACE_MS + 1_000, red)), ["a"], "two minutes after the close, the next heaviest");
    // a healthy machine, or the switch off: nothing from the machine
    assert!(plan(&all, &cfg, &mut State::default(), t, Some((total / 2, total))).is_empty());
    assert!(plan(&all, &Config { auto_close: false, ..cfg.clone() }, &mut State::default(), t, red).is_empty());
    // the loop guard still holds
    let mut st = State::default();
    st.loops.closed("b", t - 1);
    st.loops.closed("b", t - 2);
    assert!(plan_warning(&all, &cfg, &mut st, t, red).is_some());
    assert_eq!(ids(plan(&all, &cfg, &mut st, t + GRACE_MS, red)), ["a"], "b was closed twice in ten minutes: not b, and never the main agent");
}

#[test]
fn the_note_after_an_automatic_close_names_the_memory_and_is_given_once() {
    assert_eq!(auto_note(612), "[memory 612 MB: closed and resumed automatically]");
    closed_ok("note_s1", 5, 612);
    assert_eq!(take_note("note_s1"), Some(612));
    assert_eq!(take_note("note_s1"), None);
    assert_eq!(take_note("note_none"), None);
}

#[test]
fn the_stall_time_is_ten_minutes_unless_the_file_says_otherwise_and_is_capped_at_a_day() {
    assert_eq!(Config::default().stall_secs, 600);
    assert_eq!(parse_config(r#"{"stall_min": 3}"#).stall_secs, 180);
    assert_eq!(parse_config(r#"{"stall_min": 0}"#).stall_secs, 0, "0 switches it off");
    assert_eq!(parse_config(r#"{"stall_min": 99999}"#).stall_secs, 24 * 3600);
    assert_eq!(parse_config(r#"{"stall_min": "x"}"#).stall_secs, 600);
    assert_eq!(parse_config(r#"{"stall_s": 3}"#).stall_secs, 3, "seconds");
    assert_eq!(parse_config(r#"{"stall_min": 3, "stall_s": 7}"#).stall_secs, 7, "seconds win");
    assert_eq!(parse_config(r#"{"stall_s": 999999}"#).stall_secs, 24 * 3600);
}

#[test]
fn the_settings_file_gives_limits_and_the_switch_and_anything_unusable_means_the_defaults_and_no_auto_close() {
    assert_eq!(parse_config("nonsense"), Config::default());
    assert!(!Config::default().auto_close);
    let c = parse_config(r#"{"warn_mb": 300, "limit_mb": 600, "auto_close": true, "auto_close_off": ["s9"]}"#);
    assert_eq!((c.limits, c.auto_close, c.auto_close_off), (Limits { warn_mb: 300, limit_mb: 600 }, true, vec!["s9".to_string()]));
    assert_eq!(parse_config(r#"{"warn_mb": 700, "limit_mb": 600}"#).limits, Limits::default(), "an unusable pair keeps the defaults");
    assert!(!parse_config(r#"{"auto_close": "yes"}"#).auto_close, "only the true of JSON switches it on");
}

#[test]
fn the_quiet_time_after_typing_is_thirty_seconds_unless_the_variable_names_a_shorter_one_of_at_least_a_tenth_of_a_second() {
    assert_eq!(quiet_from(None), 30_000);
    assert_eq!(quiet_from(Some("1500")), 1_500);
    assert_eq!(quiet_from(Some("100")), 100);
    assert_eq!(quiet_from(Some("99")), 30_000, "too short: the person's typing would not count");
    assert_eq!(quiet_from(Some("0")), 30_000);
    assert_eq!(quiet_from(Some("30000")), 30_000);
    assert_eq!(quiet_from(Some("30001")), 30_000, "never longer than the default");
    assert_eq!(quiet_from(Some("soon")), 30_000);
}

#[test]
fn only_a_red_idle_session_that_may_be_auto_closed_is_planned() {
    let on = Config { auto_close: true, ..Config::default() };
    let mut st = State::default();
    let red = 520 * 1024;
    let t = 1_000_000;
    let ids = |p: Vec<(String, i64)>| p.into_iter().map(|(i, _)| i).collect::<Vec<_>>();
    let all = vec![entry("red_idle", red, "idle", 0), entry("orange", 450 * 1024, "idle", 0), entry("working", red, "working", 0), entry("asking", red, "idle", 1), entry("typed", red, "idle", 0), entry("off", red, "idle", 0)];
    st.typed.insert("typed".into(), t - 1_000);
    let cfg = Config { auto_close_off: vec!["off".into()], ..on.clone() };
    assert_eq!(ids(plan(&all, &cfg, &mut st, t, None)), ["red_idle"]);
    assert!(plan(&all, &Config::default(), &mut st, t, None).is_empty(), "off by default");
    st.typed.insert("typed".into(), t - 31_000);
    assert!(ids(plan(&all, &cfg, &mut st, t, None)).contains(&"typed".to_string()), "typing ended 31 s ago");
    st.loops.closed("red_idle", t - 1);
    st.loops.closed("red_idle", t - 2);
    assert!(!ids(plan(&all, &cfg, &mut st, t, None)).contains(&"red_idle".to_string()), "twice in ten minutes: warn only");
}
#[test]
fn the_limit_of_a_conversation_is_the_owners_number_and_the_warning_follows_it() {
    let of = |text: &str| { let c = parse_config(text).context; (c.warn, c.limit) };
    assert_eq!(of("{}"), (240_000, 300_000));
    assert_eq!(of(r#"{"context_limit": 300000}"#), (240_000, 300_000));
    assert_eq!(of(r#"{"context_limit": 300000, "context_warn": 100000}"#), (100_000, 300_000));
    for bad in [r#"{"context_limit": 0}"#, r#"{"context_limit": "200k"}"#, r#"{"context_limit": 1000, "context_warn": 1000}"#, r#"{"context_warn": 5}"#] {
        assert_eq!(of(bad), (240_000, 300_000), "{bad}");
    }
}

#[test]
fn the_memory_of_the_machine_is_read_from_proc_unless_an_absolute_path_names_another_file_and_a_file_that_does_not_say_both_figures_says_nothing() {
    let proc_file = PathBuf::from("/proc/meminfo");
    for raw in [None, Some(""), Some("meminfo"), Some("./meminfo"), Some("~/meminfo")] {
        assert_eq!(memory_source_from(raw), proc_file, "{raw:?}: only an absolute path names another file");
    }
    assert_eq!(memory_source_from(Some("/run/test/meminfo")), PathBuf::from("/run/test/meminfo"));
    let dir = std::env::temp_dir().join(format!("lico-guard-meminfo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("meminfo");
    std::fs::write(&file, "MemTotal:       1000000 kB\nMemFree:          90000 kB\nMemAvailable:    140000 kB\n").unwrap();
    assert_eq!(meminfo_of(&file), Some((140_000, 1_000_000)), "(available, total), by their names and not by their order");
    std::fs::write(&file, "MemTotal:       1000000 kB\n").unwrap();
    assert_eq!(meminfo_of(&file), None, "one figure is not the memory of a machine");
    assert_eq!(meminfo_of(&dir.join("absent")), None);
    std::fs::remove_dir_all(&dir).unwrap();
    let (available, total) = meminfo_of(&proc_file).expect("the kernel says both");
    assert!(available > 0 && available <= total);
}
