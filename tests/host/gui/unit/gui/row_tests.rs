use super::*;

fn row(name: &str, cwd: &str) -> Row {
    Row { session: "s0123456789abcdef".into(), name: name.into(), cwd: cwd.into(), ..Default::default() }
}

#[test]
fn the_list_calls_a_session_by_its_name_then_its_folder_then_its_id_and_every_title_has_the_same_width() {
    let columns = |t: &str| t.chars().map(|c| if editor::wide(c) { 2 } else { 1 }).sum::<usize>();
    let titles = [row("api", "/work/x"), row("", "/work/lico/"), row("", ""), row("a very long name indeed", ""), row("한글이름이긴경우", ""), row("", "/")];
    let shown: Vec<String> = titles.iter().map(|r| r.title(9)).collect();
    assert_eq!(shown[..3], ["api      ", "lico     ", "s012345  "]);
    assert_eq!(shown[3], "a very l…");
    assert_eq!(shown[4], "한글이름…");
    assert_eq!(shown[5], "s012345  ", "a folder that is the root has no name to show");
    assert!(shown.iter().all(|t| columns(t) == 9), "{shown:?}");
    let wt = Row { session: "s0123456789abcdef".into(), cwd: "/var/worktrees/s0123456789abcdef".into(), worktree_repo: "/work/lico".into(), worktree_branch: "feat/nav".into(), ..Default::default() };
    assert_eq!(wt.name(), "lico");
    assert_eq!(wt.workspace_label(), "lico@feat/nav");
    let auto = Row { session: "s0123456789abcdef".into(), cwd: "/work/lico".into(), auto_title: "fix sidebar click".into(), ..Default::default() };
    assert_eq!(auto.name(), "fix sidebar click");
    let named = Row { name: "explicit".into(), ..auto };
    assert_eq!(named.name(), "explicit");
}

#[test]
fn a_status_entry_gives_the_folder_and_the_name_and_a_synthetic_session_no_row() {
    let entry = json_entry();
    let row = Row::of_status(&entry).unwrap();
    assert_eq!((row.cwd.as_str(), row.name.as_str(), row.provider.as_str()), ("/work/lico", "api", "claude"));
    assert!(Row::of_status(&serde_json::json!({"session": "s1", "state": "running"})).is_none());
}

fn json_entry() -> Value {
    serde_json::json!({"session": "s1", "provider": "claude", "cwd": "/work/lico", "name": "api", "state": "running"})
}

fn working(busy_since: u64, last_event_at: u64, stalled: bool) -> Row {
    Row {
        session: "s".into(), provider: "claude".into(), account: String::new(), model: "m".into(), state: "running".into(), state_at: 100, activity: "working".into(),
        generation: 1, approvals: Vec::new(), issue: String::new(), mode: String::new(), busy_since, last_event_at, stalled, ..Default::default()
    }
}

#[test]
fn a_local_session_header_says_local_and_the_model_and_has_neither_an_account_nor_the_provider_mode_words() {
    let shown_row = || Row { session: "s".into(), provider: "local".into(), model: "llama3".into(), state: "running".into(), activity: "idle".into(), mode: "auto".into(), ..Default::default() };
    let row = shown_row();
    let header = row.header_line("no account", 0, false, None);
    assert!(header.starts_with("Local | llama3 | "), "{header}");
    assert!(!header.contains("mode") && !header.contains("account") && !header.contains("skipped"), "{header}");
    let shown = Row { name: "notes".into(), ..row.clone() }.header_line("no account", 0, true, None);
    assert!(shown.starts_with("Local | llama3 | ") && shown.contains("| notes"), "{shown}");
    // agy has an account of its own, not Lico's: no account in its header, and the mode words of the others
    let agy = Row { provider: "agy".into(), mode: "default".into(), ..shown_row() }.header_line("no account", 0, false, None);
    assert!(agy.starts_with("agy | llama3 | ") && !agy.contains("account") && agy.contains("mode: asks for approval"), "{agy}");
    // an agy session on an account of agy (M25-P11) says the account like the others
    let on_account = Row { provider: "agy".into(), account: "g1".into(), mode: "default".into(), ..shown_row() }.header_line("Google", 0, false, None);
    assert!(on_account.starts_with("agy | Google | llama3 | "), "{on_account}");
    // the other providers keep their header
    let claude = Row { provider: "claude".into(), ..row }.header_line("Work", 0, false, None);
    assert!(claude.starts_with("claude | Work | llama3 | ") && claude.contains("mode: auto (permissions skipped)"), "{claude}");
}

#[test]
fn the_clock_of_an_open_turn_is_read_in_seconds_then_minutes_then_hours() {
    let spoken: Vec<String> = [0, 7, 59, 60, 125, 3599, 3600, 7385].iter().map(|n| clock_text(*n)).collect();
    assert_eq!(spoken, ["0 s", "7 s", "59 s", "1 m 00 s", "2 m 05 s", "59 m 59 s", "1 h 00 m", "2 h 03 m"]);
    let narrow: Vec<String> = [0, 7, 59, 60, 125, 3599, 3600, 7385].iter().map(|n| clock_compact(*n)).collect();
    assert_eq!(narrow, ["0s", "7s", "59s", "1m00s", "2m05s", "59m59s", "1h00m", "2h03m"]);
}

#[test]
fn a_working_session_shows_its_clock_and_a_silent_one_says_so_in_the_header_and_the_list() {
    let row = working(1000, 1037, false);
    assert_eq!(row.state_with_clock(1037), "working 37 s");
    assert_eq!(row.list_parts(1037), ("working".to_string(), "37s".to_string()));
    let quiet = working(1000, 1000, true);
    assert_eq!(quiet.state_with_clock(1071), "working 1 m 11 s, no output for 1 m 11 s");
    assert_eq!(quiet.list_parts(1071), ("silent".to_string(), "1m11s".to_string()));
    // a stall flag from the host means nothing unless the session works
    let mut idle = working(0, 0, true);
    idle.activity = "idle".into();
    assert_eq!(idle.state_with_clock(5000), "idle");
    assert_eq!(idle.list_parts(5000), ("idle".to_string(), ago(5000, 100)));
}

#[test]
fn a_silent_turn_with_nothing_left_of_its_limit_says_when_the_limit_comes_back() {
    let now = 1_798_000_000;
    let turn = |stalled, short, weekly| Row { short_remaining_pct: short, short_resets_at: Some(now + 60), weekly_remaining_pct: weekly, weekly_resets_at: Some(now + 3 * 86_400), ..working(now - 900, now - 800, stalled) };
    let (soon, later) = (back_at(now, now + 60), back_at(now, now + 3 * 86_400));
    let waits = turn(true, Some(4), Some(50));
    assert_eq!((waits.state_with_clock(now), waits.list_parts(now)), (format!("waits for the limit until {soon}"), ("limit".to_string(), soon)));
    assert_eq!(turn(true, Some(4), Some(0)).list_parts(now), ("limit".to_string(), later.clone()), "the limit of the week holds longer");
    assert!(later.contains('/') && later.ends_with(&back_at(now + 3 * 86_400, now + 3 * 86_400)), "another day is said with its date: {later}");
    assert_eq!(turn(false, Some(0), Some(0)).list_parts(now).0, "working", "it still says something");
    assert_eq!(turn(true, Some(60), Some(50)).list_parts(now).0, "silent", "enough is left: the silence has another cause");
    assert_eq!(turn(true, None, None).list_parts(now).0, "silent");
    assert_eq!(Row { short_resets_at: Some(now - 1), ..turn(true, Some(0), None) }.list_parts(now).0, "silent", "it is back already");
}

#[test]
fn a_session_that_waits_for_a_person_has_no_clock_and_no_stall() {
    let mut row = working(1000, 1000, true);
    row.approvals = vec![(3, "run: ls".into())];
    assert_eq!(row.working_for(1100), None);
    assert_eq!(row.silent_for(1100), None);
    assert_eq!(row.state_with_clock(1100), "waiting for approval");
    assert_eq!(row.list_parts(1100).0, "approval");
}

#[test]
fn an_agent_that_waits_for_its_own_work_waits_and_does_not_work() {
    let entry = |activity: &str| Row::of_status(&serde_json::json!({"session": "s1", "provider": "agy", "state": "running", "activity": activity, "busy_since": 1000, "background": 1, "waiting": true})).unwrap();
    for activity in ["working", "idle"] {
        let row = entry(activity);
        assert_eq!((row.state_with_clock(1100), row.background_part(), row.working_for(1100)), ("waiting".to_string(), " | BG: 1".to_string(), None), "{activity}");
        assert_eq!(row.list_parts(1100).0, "waiting");
    }
    let mut asks = entry("working");
    asks.approvals = vec![(3, "run: ls".into())];
    assert_eq!(asks.state_text(), "waiting for approval", "the person comes first");
}

#[test]
fn a_status_without_the_clock_fields_is_a_session_that_does_not_work() {
    let mut row = working(0, 0, false);
    row.activity = "idle".into();
    assert_eq!((row.working_for(9), row.silent_for(9)), (None, None));
    let mut unreported = working(0, 0, false); // the host said working but gave no start: no clock is made up
    unreported.busy_since = 0;
    assert_eq!(unreported.working_for(9), None);
}

#[test]
fn quota_badges_and_header_lines_show_reported_allowance_and_omit_unknown_usage() {
    assert_eq!(format_quota_badge(None, None), "");
    assert_eq!(format_quota_badge(Some(68), Some(91)), "7d 68% left");
    assert_eq!(format_quota_badge(Some(14), Some(80)), "7d LOW 14% left");
    assert_eq!(format_quota_badge(Some(3), None), "7d CRITICAL 3% left");
    assert_eq!(format_quota_badge(None, Some(85)), "5h 85% left");
    assert_eq!(format_quota_detail(Some(68), Some(91)), "7d 68% left / 5h 91% left");

    let mut r = Row::of_status(&serde_json::json!({
        "session": "s1", "provider": "claude", "account": "a1", "model": "sonnet",
        "state": "running", "activity": "idle", "mode": "auto", "cwd": "/work/lico",
        "auto_title": "Check weekly allowance",
        "account_usage": {"updated_at": 100, "weekly_remaining_pct": 68, "short_remaining_pct": 91}
    })).unwrap();
    assert_eq!(r.weekly_remaining_pct, Some(68));
    let h = r.header_line("Work", 200, true, None);
    assert!(h.contains("dir: /work/lico") && h.contains("7d 68% left"), "{h}");
    let bare = r.header_line("Work", 200, false, None);
    assert_eq!(bare, "claude | Work | sonnet | idle | mode: auto (permissions skipped)");
    r.weekly_remaining_pct = None;
    r.short_remaining_pct = None;
    assert!(!r.header_line("Work", 200, true, None).contains("left"));
}
