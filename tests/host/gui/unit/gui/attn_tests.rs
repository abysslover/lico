use super::super::super::scroll_oracle::app;
use super::super::{ListItem, Row};

fn sample_row(id: &str, name: &str, finished_seq: Option<i64>) -> Row {
    Row {
        session: id.into(),
        provider: "claude".into(),
        account: "a1".into(),
        state: "running".into(),
        activity: "idle".into(),
        name: name.into(),
        finished_seq,
        ..Default::default()
    }
}

#[test]
fn the_local_sessions_are_listed_under_a_heading_of_their_own_not_under_no_account() {
    let mut a = app(1.0, false);
    a.session = "s1".into();
    let mut local = sample_row("s2", "notes", None);
    (local.provider, local.account) = ("local".into(), String::new());
    a.ui.rows = vec![sample_row("s1", "front", None), local];
    a.refresh_list();
    assert!(a.ui.list_sig.contains("Local / this machine"), "{}", a.ui.list_sig);
    assert!(!a.ui.list_sig.contains("local / no account") && !a.ui.list_sig.contains("Local / no account"), "{}", a.ui.list_sig);
    assert!(a.ui.list_sig.contains("claude / "), "the others keep their heading: {}", a.ui.list_sig);
    let mut agy = sample_row("s3", "talk", None);
    (agy.provider, agy.account) = ("agy".into(), String::new());
    a.ui.rows.push(agy);
    a.refresh_list();
    assert!(a.ui.list_sig.contains("agy") && !a.ui.list_sig.contains("agy / "), "agy has a heading of its own, with no account word: {}", a.ui.list_sig);
    let mut on_account = sample_row("s4", "work", None);
    (on_account.provider, on_account.account) = ("agy".into(), "g1".into());
    a.ui.rows.push(on_account);
    a.refresh_list();
    assert!(a.ui.list_sig.contains("agy / "), "a session on an account of agy is under that account, like the others: {}", a.ui.list_sig);
}

#[test]
fn background_turn_finish_marks_dot_and_title_while_echo_does_not_and_viewing_clears_both() {
    let mut a = app(1.0, false);
    a.session = "s1".into();
    a.ui.rows = vec![sample_row("s1", "front", Some(3)), sample_row("s2", "back", None)];
    a.refresh_list();
    assert!(!a.row_unread(&a.ui.rows[0]) && !a.row_unread(&a.ui.rows[1]));
    assert_eq!(a.ui.window_title, lico_host::ident::title());

    // Input echo (`>> `) in s2 leaves finished_seq unchanged (None): not marked unread.
    a.refresh_list();
    assert!(!a.row_unread(&a.ui.rows[1]));
    assert!(a.ui.list_sig.contains(" 2 back"), "{}", a.ui.list_sig);

    // Background turn finishes in s2: dot `•` and `[finished]` title appear, keeping `Lico ` prefix.
    a.ui.rows[1].finished_seq = Some(9);
    a.refresh_list();
    assert!(a.row_unread(&a.ui.rows[1]));
    assert!(a.ui.list_sig.contains("\u{2022}2 back"), "{}", a.ui.list_sig);
    assert!(a.ui.window_title.starts_with("Lico ") && a.ui.window_title.ends_with(" [finished]"), "{}", a.ui.window_title);

    // Background approval beats `[finished]` in the title and `!` in the row.
    a.ui.rows[1].approvals = vec![(1, "run: ls".into())];
    a.refresh_list();
    assert!(a.ui.list_sig.contains("!2 back"), "{}", a.ui.list_sig);
    assert!(a.ui.window_title.ends_with(" [approval]"), "{}", a.ui.window_title);

    // Viewing s2 clears its unread mark and restores the plain title once the approval is gone.
    a.ui.rows[1].approvals.clear();
    a.session = "s2".into();
    a.refresh_list();
    assert!(!a.row_unread(&a.ui.rows[1]));
    assert_eq!(a.ui.window_title, lico_host::ident::title());
}

#[test]
fn workspace_grouping_rolls_worktrees_under_parent_repo_disambiguates_collisions_and_marks_scratch() {
    let mut a = app(1.0, false);
    a.ui.group_by_workspace = true;
    let mut r1 = sample_row("s1", "main", None);
    r1.cwd = "/work/team-a/service".into();
    let mut r2 = sample_row("s2", "wt-feat", None);
    r2.provider = "codex".into();
    r2.account = "a2".into();
    r2.cwd = "/work/.wt/s2".into();
    r2.worktree_repo = "/work/team-a/service".into();
    r2.worktree_branch = "feat/nav".into();
    let mut r3 = sample_row("s3", "other", None);
    r3.cwd = "/work/team-b/service".into();
    let r4 = sample_row("s4", "notes", None);
    a.ui.rows = vec![r1, r2, r3, r4];
    a.refresh_list();

    let headings: Vec<String> = a
        .ui
        .list_items
        .iter()
        .filter_map(|i| match i {
            ListItem::Heading(h) => Some(h.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        headings,
        vec!["workspace / team-a/service", "workspace / team-b/service", "workspace / (scratch)"]
    );
    assert_eq!(a.ui.numbered, vec!["s1", "s2", "s3", "s4"]);
    assert!(a.ui.list_sig.contains("wt-feat   idle (wt)"));
}

#[test]
fn the_tabs_stand_in_the_order_of_the_hosts_list_whatever_a_session_says_or_does() {
    let mut a = app(1.0, false);
    let mut closed_recent = sample_row("s_closed", "closed", None);
    closed_recent.state = "disconnected".into();
    closed_recent.last_active_at = 9_999;

    let mut old_active = sample_row("s_old", "older", None);
    old_active.last_active_at = 1_000;

    let mut new_active = sample_row("s_new", "newest", None);
    new_active.last_active_at = 5_000;

    a.ui.rows = vec![closed_recent, old_active, new_active];
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_closed", "s_old", "s_new"], "the order in which they were opened, not who spoke last and not who runs (M29-P17)");
    a.ui.rows[1].last_active_at = 99_999; // the second one speaks, the third one ends
    a.ui.rows[2].state = "disconnected".into();
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_closed", "s_old", "s_new"], "no tab changes its place by itself");
    (a.ui.workbench, a.ui.menu) = (true, true); // the tabs are shown: a closed tab is none of them
    assert!(a.tabs_shown());
    a.ui.rows[1].tab_closed = true;
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_closed", "s_new"], "the ones after a closed tab come one place nearer");
    a.session = "s_old".into(); // the person looks at the dismissed one: the host was told nothing yet and still says it is dismissed, at its old place of the list
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_closed", "s_new", "s_old"], "a dismissed tab that is looked at is drawn last: no other tab moves for it (M29-P20)");
    let back = a.ui.rows.remove(1); // the host heard: the tab is open and the session is the last of its list
    a.ui.rows.push(Row { tab_closed: false, ..back });
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_closed", "s_new", "s_old"], "and it stands where it was drawn when the host says it is open again");
    a.session.clear();
    a.ui.rows[0].tab_closed = true;
    a.tab_opened_again("s_closed");
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_new", "s_old", "s_closed"], "the person opens a dismissed tab: the last place at once, before the host answers");
    a.tab_opened_again("s_new");
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_new", "s_old", "s_closed"], "a tab that is open stays where it is");
    (a.ui.workbench, a.ui.menu) = (false, false); // no tabs are shown: the lines of the list keep the order of the host
    assert!(!a.tabs_shown());
    a.ui.rows[0].tab_closed = true;
    a.tab_opened_again("s_new");
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_new", "s_old", "s_closed"], "a line of the list does not move when it is chosen");
    assert!(!a.ui.rows[0].tab_closed);
}
/// Three sessions in the order of the list (the order of opening), `active` the one in the pane, and the strip scrolled to `scroll`.
fn strip_of_three(active: &str, scroll: usize) -> super::super::super::App {
    let mut a = app(1.0, false);
    let mut rows = Vec::new();
    for (id, at) in [("s_a", 3_000), ("s_b", 2_000), ("s_c", 1_000)] {
        let mut r = sample_row(id, id, None);
        r.last_active_at = at;
        rows.push(r);
    }
    a.ui.rows = rows;
    a.session = active.into();
    a.refresh_list();
    a.ui.tab_scroll = scroll;
    a.ui.tab_ensure_visible = false;
    a
}

#[test]
fn the_active_session_that_moves_to_the_front_pulls_the_strip_back_to_it() {
    let mut a = strip_of_three("s_c", 2);
    assert_eq!(a.ui.numbered, vec!["s_a", "s_b", "s_c"]);
    let moved = a.ui.rows.remove(2);
    a.ui.rows.insert(0, moved);
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_c", "s_a", "s_b"]);
    assert_eq!(a.ui.tab_scroll, 0, "the active tab is at the front and the strip must start at it");
}

#[test]
fn the_active_tab_that_moves_later_is_brought_into_view_by_the_next_draw() {
    let mut a = strip_of_three("s_a", 0);
    a.ui.rows.swap(0, 1);
    a.refresh_list();
    assert_eq!(a.ui.numbered, vec!["s_b", "s_a", "s_c"]);
    assert!(a.ui.tab_ensure_visible, "the draw is told to bring the active tab into view");
}

#[test]
fn a_strip_the_person_scrolled_by_hand_stays_while_the_order_does_not_change() {
    let mut a = strip_of_three("s_a", 2); // the person scrolled past the active tab with the arrows
    a.refresh_list();
    a.refresh_list();
    assert_eq!(a.ui.tab_scroll, 2, "nothing changed in the order: the person's scroll is not undone");
    assert!(!a.ui.tab_ensure_visible);
}
