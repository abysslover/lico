//! `M29-P19`: which tabs the strip holds for the folder of the left side, what it does with a host that names no folders, and what it says of the conversations elsewhere.

use super::*;
use crate::gui::scroll_oracle::app;
use crate::gui::ui::Row;

fn row(id: &str, of: Option<&str>) -> Row {
    Row { session: id.into(), provider: "claude".into(), state: "running".into(), cwd: of.unwrap_or("").into(), workspace: of.map(str::to_string), ..Default::default() }
}

/// A window whose left side shows the folder `side` (none: the host has not named it), with one session of `/one`, one of `/two` and one of no folder, and `front` in the pane.
fn window(side: Option<&str>, front: &str) -> crate::gui::App {
    let mut a = app(1.0, false);
    a.ui.rows = vec![row("one", Some("/one")), row("two", Some("/two")), row("none", Some(""))];
    (a.ui.sidebar.cwd, a.ui.sidebar.workspace) = (side.unwrap_or("/one").into(), side.map(str::to_string));
    a.session = front.into();
    a.workspace_follow();
    a
}

#[test]
fn a_tab_is_drawn_when_it_is_of_the_folder_shown_or_in_front_or_when_a_folder_is_not_known() {
    assert!(here(Some("/one"), Some("/one"), false) && !here(Some("/one"), Some("/two"), false));
    assert!(here(Some("/one"), Some("/two"), true), "the tab in front stays, whatever its folder");
    assert!(here(None, Some("/two"), false) && here(Some("/one"), None, false), "a folder that is not known hides nothing");
    assert!(here(Some("/one"), Some(""), false) && here(Some("/two"), Some(""), false), "a tab of no folder is of every folder");
}

#[test]
fn the_strip_holds_the_sessions_of_the_folder_of_the_left_side_and_the_one_in_front() {
    let mut a = window(Some("/one"), "one");
    assert_eq!(a.ui.numbered, ["one", "none"], "the session of another folder is no tab here; the one of no folder is a tab of every folder");
    a.session = "two".into();
    a.refresh_list();
    assert_eq!(a.ui.numbered, ["one", "two", "none"], "the conversation in front keeps its tab, at its place in the order of opening");
    a.ui.sidebar.workspace = Some("/two".into()); // the left side went to the other folder
    a.ui.tab_scroll = 1;
    a.ui.tabs_geom.items = a.ui.numbered.iter().map(|id| crate::gui::ui::tabs::TabItemGeom { session: id.clone(), ..Default::default() }).collect();
    a.tab_drag_arm("two", 0.0, 0.0);
    assert!(a.ui.tab_drag.is_some());
    a.tab_drag_arm("gone", 0.0, 0.0);
    assert!(a.ui.tab_drag.is_none(), "a press on what is no tab of the strip (the box of the conversations elsewhere) holds nothing");
    a.tab_drag_arm("two", 0.0, 0.0);
    a.workspace_follow();
    assert_eq!(a.ui.numbered, ["two", "none"]);
    assert!(a.ui.tab_scroll == 0 && a.ui.tab_drag.is_none(), "the strip of another folder starts at its first tab and no tab is held");
    a.ui.sidebar.global_scope = true; // a session of no folder came to the front: the left side still lists the folder, and the strip is still of it
    a.session = "none".into();
    a.workspace_follow();
    assert_eq!(a.ui.numbered, ["two", "none"]);
    assert_eq!(a.workspace_now().as_deref(), Some("/two"));
}

#[test]
fn a_host_that_names_no_folders_and_a_window_with_no_strip_show_every_session() {
    let mut a = window(None, "");
    a.ui.rows.iter_mut().for_each(|r| r.workspace = None); // an older host: no line says a folder
    a.refresh_list();
    assert_eq!(a.workspace_now(), None);
    assert_eq!(a.ui.numbered, ["one", "two", "none"]);
    let mut listed = window(Some("/one"), "");
    listed.ui.menu = false; // the window of the measures has no strip: it lists every session
    listed.workspace_follow();
    assert_eq!(listed.workspace_now(), None);
    assert_eq!(listed.ui.numbered, ["one", "two", "none"]);
    assert_eq!(listed.workspace_of_the_side().as_deref(), Some("/one"), "a tab it opens is still of the folder of the left side");
}

/// Found with the real window: the session that began to wait has no line in the strip, so nothing of the strip had changed and the box was not drawn until something else was.
#[test]
fn the_window_is_drawn_again_when_what_waits_elsewhere_changes() {
    let mut a = window(Some("/one"), "one");
    a.refresh_list();
    a.dirty = false;
    a.refresh_list();
    assert!(!a.dirty, "nothing changed: nothing is drawn");
    a.ui.rows[1].finished_seq = Some(4);
    a.refresh_list();
    assert!(a.dirty, "a conversation of another folder has an answer nobody saw: the box appears");
    a.dirty = false;
    a.ui.rows[1].approvals = vec![(7, "may I".into())];
    a.refresh_list();
    assert!(a.dirty, "it asks for an approval now: the box says so");
}

#[test]
fn the_conversations_of_other_folders_that_wait_are_counted_and_the_approvals_come_first() {
    let mut a = window(Some("/one"), "one");
    assert_eq!(a.tabs_elsewhere(), None, "nothing waits elsewhere: no box");
    a.ui.rows.push(row("three", Some("/three")));
    a.ui.rows[1].finished_seq = Some(4); // the session of `/two` has finished a turn nobody has seen
    a.ui.rows[2].finished_seq = Some(2); // so has the one of no folder: its tab is here and says so itself
    a.ui.rows[3].finished_seq = Some(1);
    let unread = a.tabs_elsewhere().unwrap();
    assert_eq!((unread.count, unread.asks, unread.session.as_str()), (2, false, "two"));
    assert_eq!(caption(&unread), "\u{2022} 2");
    a.ui.rows[3].approvals = vec![(7, "may I".into())];
    let asks = a.tabs_elsewhere().unwrap();
    assert_eq!((asks.count, asks.asks, asks.session.as_str()), (1, true, "three"), "an approval holds a program up: it is counted alone and a press goes to it");
    assert_eq!(caption(&asks), "! 1");
    a.ui.rows[3].tab_closed = true;
    assert_eq!(a.tabs_elsewhere().map(|e| e.session), Some("two".into()), "a closed tab asks nothing of the strip");
    a.ui.rows[0].approvals = vec![(8, "here".into())];
    a.ui.rows[1].finished_seq = None;
    assert_eq!(a.tabs_elsewhere(), None, "what waits in the folder shown has its own tab");
    assert_eq!(a.folder_tabs_json(None)["workspace"], json!("/one"));
}

#[test]
fn a_new_terminal_or_browser_tab_is_told_the_folder_of_the_left_side_and_a_terminal_is_shown_by_what_the_host_said() {
    let mut a = window(Some("/one"), "one");
    assert_eq!(a.with_workspace(json!({"op": "terminal.open"}))["workspace"], json!("/one"));
    assert!(a.with_workspace(json!({"op": "terminal.open", "cwd": "/other/sub"})).get("workspace").is_none(), "explicit cwd lets hostd derive workspace");
    assert!(a.with_workspace(json!({"op": "terminal.open", "ssh_host": "box"})).get("workspace").is_none(), "explicit ssh_host lets hostd derive workspace");
    assert_eq!(a.with_workspace(json!({"op": "browser.open", "url": "x"}))["workspace"], json!("/one"));
    assert_eq!(a.with_workspace(json!({"op": "browser.reopen"}))["workspace"], json!("/one"));
    assert!(a.with_workspace(json!({"op": "terminal.list"})).get("workspace").is_none(), "only an open says a folder");
    a.ui.sidebar.workspace = None;
    a.ui.rows.iter_mut().for_each(|r| r.workspace = None);
    assert!(a.with_workspace(json!({"op": "terminal.open"})).get("workspace").is_none(), "an older host is sent no field it does not know");
    a.ui.sidebar.workspace = Some("/one".into());
    a.note_terminal_workspaces(&json!({"ok": 1, "tab": "t1", "workspace": "/one"}));
    a.note_terminal_workspaces(&json!({"ok": 1, "terminals": [{"tab": "t2", "workspace": "/two"}, {"tab": "t3"}]}));
    assert!(a.terminal_is_here("t1", false) && !a.terminal_is_here("t2", false));
    assert!(a.terminal_is_here("t2", true), "the terminal in front stays");
    assert!(a.terminal_is_here("t3", false), "a terminal the host said no folder of is shown everywhere");
    a.forget_terminal_workspaces();
    assert!(a.ui.folder_tabs.terminals.is_empty(), "the window has none of these terminals: their folders are forgotten");
}

/// `M29-P23`: the conversation a window opens with is one of the folder the left side lists.
#[test]
fn the_window_opens_with_the_conversation_that_was_in_front_when_it_is_of_the_folder_and_else_with_the_one_of_the_folder_that_spoke_last() {
    let tabs = [("a", Some("/one"), 9), ("b1", Some("/two"), 5), ("b2", Some("/two"), 3), ("none", Some(""), 7)];
    assert_eq!(front_at_start(Some("/two"), "b2", &tabs).as_deref(), Some("b2"), "the one that was in front is of the folder: it comes back, whoever spoke later");
    assert_eq!(front_at_start(Some("/two"), "none", &tabs).as_deref(), Some("none"), "a conversation of no folder is of every folder");
    assert_eq!(front_at_start(Some("/two"), "a", &tabs).as_deref(), Some("b1"), "the one that was in front is of another folder: the one of this folder that spoke last");
    assert_eq!(front_at_start(Some("/two"), "gone", &tabs).as_deref(), Some("b1"), "its tab is no longer open");
    assert_eq!(front_at_start(Some("/three"), "a", &tabs), None, "a folder with no conversation of its own opens with none in front, not with one of no folder");
    assert_eq!(front_at_start(None, "a", &tabs).as_deref(), Some("a"), "a host that names no folders: the window opens as it always did");
    assert_eq!(front_at_start(None, "gone", &tabs), None);
}

#[test]
fn the_conversation_waits_for_the_answer_of_the_left_side_and_a_person_who_went_somewhere_meanwhile_is_left_there() {
    let mut a = app(1.0, false);
    a.session.clear(); // a window that has just started: no conversation is in front
    a.ui.rows = vec![row("one", Some("/one")), row("two", Some("/two"))];
    assert!(!a.front_waits_for_the_side("one") && a.ui.folder_tabs.front_wanted.is_none(), "a left side with no place of its own goes to the folder of the conversation, as it always did");
    a.ui.sidebar.nav.history.push(Default::default());
    assert!(a.front_waits_for_the_side("one"));
    a.workspace_follow();
    assert!(a.session.is_empty() && a.ui.folder_tabs.front_wanted.is_some(), "the left side has not answered: nothing is in front yet");
    a.ui.sidebar.loading = Some("/two".into());
    a.ui.sidebar.load_count = 1;
    a.workspace_follow();
    assert!(a.session.is_empty() && a.ui.folder_tabs.front_wanted.is_some(), "a listing is still on its way");
    (a.ui.sidebar.loading, a.ui.sidebar.workspace) = (None, Some("/two".into()));
    a.workspace_follow();
    let shown = a.pending_show.take().map(|(id, _)| id); // no window in this test: the conversation that goes to the front is the one kept for it
    assert_eq!((shown.as_deref(), a.ui.folder_tabs.front_wanted.as_deref()), (Some("two"), None), "the conversation of the folder the left side lists, not the one that was in front");
    assert!(a.front_waits_for_the_side("one"));
    a.session = "two".into(); // the person pressed a tab before the left side answered
    a.workspace_follow();
    assert_eq!((a.session.as_str(), a.pending_show.is_some(), a.ui.folder_tabs.front_wanted.as_deref()), ("two", false, None));
}


#[test]
fn a_click_on_a_notice_is_opened_once_by_the_window_the_host_names_and_not_when_it_is_old() {
    use crate::gui::dashboard_ui::Dashboard;
    use serde_json::json;
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let click = |at: u64, view: Option<&str>| json!({"opened": {"session": "two", "at": at, "view": view}});
    let went = |a: &crate::gui::App| a.session == "two" || a.pending_show.is_some();
    let mut a = window(Some("/one"), "one");
    a.view_id = "w1".into();
    a.sync_opened(&click(now(), Some("w2")));
    assert!(!went(&a) && a.ui.opened_at == 0, "another window is named");
    a.sync_opened(&click(now() - 60_000, Some("w1")));
    assert!(!went(&a), "a click of a minute ago: the person has gone on");
    // the question on the screen, which may be what the notice was about, comes back over the session
    a.panel_open(crate::gui::panel::Step::Dashboard);
    a.ui.panel.as_mut().unwrap().dashboard = Some(Dashboard { dir: "/two".into(), expanded: Some(7), solo: true, ..Dashboard::default() });
    let asked = crate::gui::question::Question { dir: "/two".into(), card: 7 };
    a.ui.questions.shown.insert(asked.clone());
    let at = now();
    a.sync_opened(&click(at, Some("w1")));
    assert!(went(&a) && a.ui.opened_at == at && a.ui.panel.is_none() && !a.ui.questions.shown.contains(&asked));
    // a sign-in that is on its way is not closed
    let mut b = window(Some("/one"), "one");
    b.panel_open(crate::gui::panel::Step::Login);
    b.sync_opened(&click(now(), None));
    assert!(!went(&b) && b.ui.panel.is_some());
}

#[test]
fn toolbar_new_terminal_while_files_panel_is_open_targets_files_dir_and_preview_parent() {
    use crate::gui::panel::files_ui::{Explorer, FilePreview};
    use crate::gui::panel::Step;
    use lico_os::unix::net::UnixListener;
    use std::io::{BufRead, BufReader, Write};

    let capture = |setup: fn(&mut crate::gui::App)| -> Value {
        let tmp = std::env::temp_dir().join(format!("lico_tb_term_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&tmp).unwrap();
        let sock = tmp.join("s.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let heard = std::thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(conn.try_clone().unwrap()).read_line(&mut line).unwrap();
            let _ = conn.write_all(b"{\"ok\": 0, \"error\": \"refused\"}\n");
            serde_json::from_str::<Value>(&line).unwrap()
        });
        let mut a = window(Some("/unrelated/B"), "one");
        a.socket = sock.to_string_lossy().into_owned();
        a.ui.sidebar.cwd = "/unrelated/B".into();
        a.ui.sidebar.workspace = Some("/unrelated/B".into());
        setup(&mut a);
        a.toolbar_click("new_terminal");
        assert!(a.ui.panel.is_none(), "toolbar new_terminal closes the panel after reading its target");
        let req = heard.join().unwrap();
        let _ = std::fs::remove_dir_all(tmp);
        req
    };

    let list_req = capture(|a| {
        a.panel_open(Step::Files);
        a.ui.panel.as_mut().unwrap().files = Some(Explorer::new(None, Vec::new(), "/proj/A/sub".into()));
    });
    assert_eq!((list_req["op"].as_str(), list_req["cwd"].as_str()), (Some("terminal.open"), Some("/proj/A/sub")));
    assert!(list_req.get("workspace").is_none());

    let preview_req = capture(|a| {
        let mut ex = Explorer::new(None, Vec::new(), "/proj/A".into());
        ex.preview = Some(FilePreview {
            path: "/proj/A/sub/foo.rs".into(),
            name: "foo.rs".into(),
            size: 12,
            binary: false,
            truncated: false,
            text: "fn main() {}\n".into(),
            written: true,
            shape: None,
            lines: Vec::new(),
            from: Vec::new(),
            cols: 80,
            top: 0,
        });
        a.panel_open(Step::Files);
        a.ui.panel.as_mut().unwrap().files = Some(ex);
    });
    assert_eq!((preview_req["op"].as_str(), preview_req["cwd"].as_str()), (Some("terminal.open"), Some("/proj/A/sub")));
    assert!(preview_req.get("workspace").is_none());

    let ssh_req = capture(|a| {
        a.panel_open(Step::Files);
        a.ui.panel.as_mut().unwrap().files = Some(Explorer::new(Some("box".into()), Vec::new(), "/srv/app".into()));
    });
    assert_eq!((ssh_req["op"].as_str(), ssh_req["ssh_host"].as_str(), ssh_req["cwd"].as_str()), (Some("terminal.open"), Some("box"), Some("/srv/app")));
    assert!(ssh_req.get("workspace").is_none());
}

#[test]
fn opening_a_terminal_in_another_workspace_syncs_strip_so_older_terminal_from_other_workspace_is_not_shown_alongside() {
    use lico_gui_terminal::TermJob;

    let mut a = window(Some("/proj/B"), "two");
    a.ui.rows = vec![row("one", Some("/proj/A")), row("two", Some("/proj/B"))];
    a.ui.sidebar.cwd = "/proj/B".into();
    a.ui.sidebar.workspace = Some("/proj/B".into());
    a.workspace_follow();

    // Existing older terminal in /proj/B (from earlier work)
    a.on_terminal_async(
        TermJob::List,
        json!({"ok": 1, "terminals": [{"tab": "t_old", "cwd": "/proj/B", "workspace": "/proj/B", "running": true, "cols": 80, "rows": 24}]}),
    );
    let ids = |a: &crate::gui::App| a.terminal_strip().into_iter().map(|(id, ..)| id).collect::<Vec<_>>();
    assert_eq!(ids(&a), ["t_old"]);

    // User opens a new terminal from Step::Files in /proj/A/sub while sidebar was in /proj/B
    a.on_terminal_async(
        TermJob::Open,
        json!({"ok": 1, "tab": "t_new", "pid": 42, "cwd": "/proj/A/sub", "workspace": "/proj/A", "shell": "/bin/sh", "cols": 80, "rows": 24}),
    );
    assert_eq!(a.workspace_now().as_deref(), Some("/proj/A"), "opening a terminal in /proj/A switches the strip workspace to /proj/A");
    assert_eq!(a.ui.sidebar.cwd, "/proj/A/sub");
    assert_eq!(ids(&a), ["t_new"], "only t_new appears in terminal_strip(), never t_old from /proj/B");

    // Switching back to /proj/B restores t_old in /proj/B (and hides non-front t_new)
    a.ui.terminal.active = Some("t_old".into());
    a.ui.sidebar.workspace = Some("/proj/B".into());
    a.workspace_follow();
    assert_eq!(ids(&a), ["t_old"]);

    // OpenAndRun also syncs workspace cleanly
    a.on_terminal_async(
        TermJob::OpenAndRun { command: "./run.sh".into() },
        json!({"ok": 1, "tab": "t_run", "pid": 43, "cwd": "/proj/A", "workspace": "/proj/A", "shell": "/bin/sh", "cols": 80, "rows": 24}),
    );
    assert_eq!(a.workspace_now().as_deref(), Some("/proj/A"));
    assert_eq!(ids(&a), ["t_new", "t_run"], "only /proj/A terminals appear, never t_old from /proj/B");
}

#[test]
fn sync_focus_live_switches_active_tab_deduplicates_seq_and_steps_off_externally_archived_tab() {
    let went = |a: &crate::gui::App, target: &str| a.session == target || a.pending_show.as_ref().is_some_and(|(id, _)| id == target);
    let mut a = window(Some("/proj/A"), "one");
    a.ui.rows = vec![row("one", Some("/proj/A")), row("two", Some("/proj/B"))];

    // Live focus switches active tab and closes non-Login panel
    a.panel_open(crate::gui::panel::Step::Files);
    a.sync_focus(&json!({"focus": {"seq": 1, "session": "two"}}));
    assert!(went(&a, "two") && a.ui.focus_seq == 1 && a.ui.panel.is_none());
    a.pending_show = None;
    a.session = "one".into();

    // Same or older seq does not re-trigger
    a.sync_focus(&json!({"focus": {"seq": 1, "session": "two"}}));
    assert!(!went(&a, "two"));

    // Newer seq switches again; Login panel is never closed
    a.panel_open(crate::gui::panel::Step::Login);
    a.sync_focus(&json!({"focus": {"seq": 2, "session": "two"}}));
    assert!(!went(&a, "two") && a.ui.panel.is_some() && a.ui.focus_seq == 2);

    // Externally archived + tab_closed active session steps cleanly to open peer tab
    a.ui.panel = None;
    a.session = "one".into();
    a.ui.rows[0].tab_closed = true;
    a.ui.rows[0].held_by = crate::gui::ui::row::ARCHIVED.into();
    a.step_off_externally_archived();
    assert!(went(&a, "two"), "stepped off externally archived active tab to open peer");
}

#[test]
fn ui_status_keeps_opened_archived_card_and_steps_off_only_live_external_archive() {
    let went = |a: &crate::gui::App, target: &str| a.session == target || a.pending_show.as_ref().is_some_and(|(id, _)| id == target);
    let status_json = |one_archived: bool, focus: Value| {
        json!({
            "sessions": [
                {"session": "one", "provider": "agy", "state": "idle", "cwd": "/proj/A", "workspace": "/proj/A", "archived": one_archived, "tab_closed": one_archived},
                {"session": "two", "provider": "agy", "state": "idle", "cwd": "/proj/A", "workspace": "/proj/A", "archived": false, "tab_closed": false},
                {"session": "old", "provider": "agy", "state": "idle", "cwd": "/proj/A", "workspace": "/proj/A", "archived": true, "tab_closed": true},
            ],
            "focus": focus,
        })
        .to_string()
    };

    // Case 1: user clicked an archived card in Chats (`tab_opened_again` cleared local `tab_closed`, while `held_by` is still ARCHIVED).
    // Next host status still reports `archived: true, tab_closed: true`; GUI must keep the user on that archived card.
    let mut a = window(Some("/proj/A"), "old");
    let mut old = row("old", Some("/proj/A"));
    old.held_by = crate::gui::ui::row::ARCHIVED.into();
    old.tab_closed = false;
    a.ui.rows = vec![row("one", Some("/proj/A")), row("two", Some("/proj/A")), old];
    a.ui_status(&status_json(false, Value::Null));
    assert_eq!(a.session, "old");
    assert!(a.pending_show.is_none(), "opening an archived card must not be kicked off on next status poll");

    // Case 2: user opened an archived session before it appeared in `self.ui.rows` (`selected_row()` was None).
    let mut b = window(Some("/proj/A"), "old");
    b.ui.rows = vec![row("one", Some("/proj/A")), row("two", Some("/proj/A"))];
    b.ui_status(&status_json(false, Value::Null));
    assert_eq!(b.session, "old");
    assert!(b.pending_show.is_none(), "newly opened archived session must not be kicked off when first seen in status");

    // Case 3: user was viewing an active unarchived tab `one`, and an external CLI archived it (`archived: true, tab_closed: true`).
    let mut c = window(Some("/proj/A"), "one");
    c.ui.rows = vec![row("one", Some("/proj/A")), row("two", Some("/proj/A"))];
    c.ui_status(&status_json(true, Value::Null));
    assert!(went(&c, "two"), "active unarchived tab archived externally must step cleanly to open peer tab");

    // Case 4: `sync_focus` switches from unarchived `one` to archived `old` in the same status update; must land on `old`, not step off it.
    let mut d = window(Some("/proj/A"), "one");
    d.ui.rows = vec![row("one", Some("/proj/A")), row("two", Some("/proj/A"))];
    d.ui_status(&status_json(true, json!({"seq": 1, "session": "old"})));
    assert!(went(&d, "old"), "explicit focus onto an archived session must not be overridden by step_off_externally_archived");
}
