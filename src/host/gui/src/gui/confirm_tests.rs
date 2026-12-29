//! Renaming, closing and deleting without a host: what each asks, that nothing is done before the answer, and that the box and the
//! draft of the session come out the way they went in. (The host's side is in `tests/stage/tests/all/talks/life/lifecycle.rs`; the host here does not
//! answer, which is also how a refusal and a lost host are shown.)

use super::super::super::menu::Cmd;
use super::super::super::scroll_oracle::app;
use super::super::super::ui::Row;
use super::*;

const HALF: &str = "HALFTYPEDNAME";

/// The session `session-s0` is open with `my draft` in its box; the host says what `state` and `activity` are.
fn open(state: &str, activity: &str, cwd: &str) -> App {
    let mut app = app(1.0, false);
    app.ui.rows = vec![Row { session: "session-s0".into(), provider: "claude".into(), state: state.into(), activity: activity.into(), generation: 3, cwd: cwd.into(), name: "api".into(), ..Default::default() }];
    app.ui.numbered = vec!["session-s0".into()];
    app.ed.put("my draft");
    app
}

fn step(app: &App) -> Option<Step> {
    app.ui.panel.as_ref().map(|p| p.step)
}

fn notice(app: &App) -> String {
    app.ui.panel.as_ref().map(|p| p.notice.clone()).unwrap_or_default()
}

#[test]
fn the_rename_line_takes_the_box_and_always_gives_the_draft_back_and_a_half_typed_name_is_never_a_draft() {
    let mut app = open("running", "idle", "/work/api");
    app.run_cmd(Cmd::Rename);
    assert!(step(&app) == Some(Step::Rename) && app.text_mode());
    assert_eq!(app.ed.text(), "api", "the line starts with the present name");
    app.ed.put(HALF);
    app.panel_close();
    assert_eq!(app.ed.text(), "my draft");
    // leaving the view with the line open, and opening another panel from it
    app.run_cmd(Cmd::Rename);
    app.ed.put(HALF);
    app.hide();
    assert!(app.ui.panel.is_none() && app.session.is_empty() && app.ed.text() == "");
    app.ed.resume("session-s0");
    assert_eq!(app.ed.text(), "my draft", "{HALF} is not a draft");
    app.session = "session-s0".into();
    app.run_cmd(Cmd::Rename);
    app.run_cmd(Cmd::NewSession);
    app.panel_close();
    assert_eq!(app.ed.text(), "my draft");
    for shown in [app.editor_json().to_string(), app.shown_input()] {
        assert!(!shown.contains(HALF), "{shown}");
    }
}

#[test]
fn a_name_the_host_would_refuse_stays_on_the_line_with_the_reason_and_nothing_is_sent() {
    let mut app = open("running", "idle", "");
    app.run_cmd(Cmd::Rename);
    app.ed.clear();
    app.rename_submit(&"n".repeat(61));
    assert!(notice(&app).contains("at most 60 characters") && app.ed.text().len() == 61, "{}", notice(&app));
    app.ed.clear();
    app.rename_submit("\u{3164}\u{2800}"); // N1: a name that shows nothing is refused by the host, with the reason
    assert!(notice(&app).contains("shows nothing") && app.ed.text().len() == 6, "{}", notice(&app));
    app.ed.clear();
    app.rename_submit("api2"); // a good name, but the host does not answer: it stays to be tried again
    assert!(notice(&app).contains("the host did not answer") && app.ed.text() == "api2" && step(&app) == Some(Step::Rename), "{}", notice(&app));
}

#[test]
fn a_delete_and_the_stopping_of_a_working_turn_ask_first_and_n_changes_nothing() {
    let mut app = open("running", "working", "/work/api");
    app.run_cmd(Cmd::Delete);
    let (title, body) = app.panel_view().unwrap();
    assert!(title == "Delete session" && body.iter().any(|l| l.contains("The folder /work/api is not touched")) && body.iter().any(|l| l.contains("A turn is running")), "{body:?}");
    app.confirm_key('x');
    assert_eq!(step(&app), Some(Step::Confirm), "any other key leaves the question open");
    app.confirm_key('n');
    assert!(app.ui.panel.is_none() && app.ed.text() == "my draft" && app.ui.rows.len() == 1 && app.session == "session-s0");
    app.run_cmd(Cmd::Close); // working: asked about, not done
    assert_eq!(app.panel_view().unwrap().0, "Close session");
    app.panel_close();
    (app.ui.rows[0].activity, app.ui.rows[0].approvals) = ("idle".into(), vec![(7, "run: ls".into())]); // idle but a request waits for a person: closing asks too
    app.run_cmd(Cmd::Close);
    assert_eq!(app.panel_view().unwrap().0, "Close session");
    app.panel_close();
    app.ui.rows[0].cwd.clear(); // a scratch session says that its workspace goes with it
    app.run_cmd(Cmd::Delete);
    assert!(app.panel_view().unwrap().1.iter().any(|l| l.contains("scratch workspace")));
}

#[test]
fn a_yes_the_host_does_not_carry_out_leaves_the_session_the_list_and_the_draft_as_they_were_and_says_so() {
    let mut app = open("running", "working", "/work/api");
    app.run_cmd(Cmd::Delete);
    app.confirm_key('y');
    assert!(step(&app) == Some(Step::Confirm) && notice(&app).contains("Not done: the host did not answer"), "{}", notice(&app));
    assert!(app.ui.rows.len() == 1 && app.ui.numbered.len() == 1 && app.session == "session-s0");
    app.panel_close();
    assert_eq!(app.ed.text(), "my draft");
    app.ui.rows[0].activity = "idle".into(); // an idle session is closed at once, without a question
    app.run_cmd(Cmd::Close);
    assert!(app.ui.panel.is_none() && app.ui.flash.as_deref().is_some_and(|f| f.starts_with("Close session: the host did not answer")), "{:?}", app.ui.flash);
}

#[test]
fn the_menu_says_why_an_action_cannot_be_asked_for_now() {
    let reason = |app: &App, label: &str| app.all_entries(1).into_iter().find(|e| e.label == label).map(|e| e.reason);
    let mut app = open("disconnected", "", "");
    assert_eq!((reason(&app, "Close session"), reason(&app, "Rename session"), reason(&app, "Delete session")), (Some(Some("the session is already closed")), Some(None), Some(None)));
    app.ui.rows[0].state = "running".into();
    assert_eq!(reason(&app, "Close session"), Some(None));
    app.ui.rows.clear();
    assert_eq!(reason(&app, "Delete session"), Some(Some("no session is open")));
    app.ui.rows.push(Row { session: "session-s0".into(), state: "running".into(), ..Default::default() });
    app.ui.panel = None;
    app.run_cmd(Cmd::Rename);
    assert_eq!(reason(&app, "Close session"), Some(Some("close the open panel first")));
}

#[test]
fn a_second_click_on_the_open_row_soon_after_the_first_asks_for_a_name_and_a_click_on_another_row_does_not() {
    let mut app = open("running", "idle", "");
    app.row_click("session-s0".into());
    assert!(app.ui.panel.is_none());
    app.row_click("session-s0".into());
    assert_eq!(step(&app), Some(Step::Rename));
    app.panel_close();
    app.ui.clicked = Some((std::time::Instant::now() - DOUBLE_CLICK * 2, "session-s0".into()));
    app.row_click("session-s0".into()); // too late: a first click again
    assert!(app.ui.panel.is_none());
}

#[test]
fn a_deleted_session_leaves_the_screen_the_list_the_draft_and_the_bookkeeping_and_another_session_keeps_its_own() {
    let mut app = open("running", "idle", "");
    app.ui.rows.push(Row { session: "other".into(), provider: "claude".into(), state: "running".into(), ..Default::default() });
    app.ui.numbered.push("other".into());
    app.ed.clear();
    app.ed.put("draft of the other");
    app.ed.park("other", "");
    app.ed.put("draft of the deleted"); // the box belongs to the open session again
    app.pending_inputs.insert("gui-1".into(), ("session-s0".into(), "late".into()));
    app.pending_inputs.insert("gui-2".into(), ("other".into(), "kept".into()));
    app.run_cmd(Cmd::Delete);
    app.session_gone("session-s0");
    assert!(app.ui.panel.is_none() && app.session.is_empty() && app.ed.text() == "", "the screen is the start screen");
    assert_eq!((app.ui.rows.len(), app.ui.numbered.len(), app.pending_inputs.len()), (1, 1, 1));
    app.ed.resume("session-s0");
    assert_eq!(app.ed.text(), "", "no draft is left for it");
    app.ed.resume("other");
    assert_eq!(app.ed.text(), "draft of the other");
}

#[test]
fn a_close_the_host_refuses_for_want_of_a_conversation_is_said_in_the_windows_words() {
    assert_eq!(why("no_conversation_yet"), "this session has no conversation to come back to yet");
    assert_eq!(why("bad_request"), "Lico could not carry that out as it was asked"); // a malformed request is no longer taken for it
}

#[test]
fn closing_or_deleting_a_worktree_session_asks_keep_or_remove_and_dirty_worktree_warns_explicitly() {
    let mut app = open("running", "idle", "/work/wt");
    app.ui.rows[0].worktree_branch = "feat/demo".into();
    app.ui.rows[0].worktree_repo = "/work/repo".into();
    app.ui.rows[0].worktree_exists = true;

    app.run_cmd(Cmd::Close); // even idle worktree sessions ask K / R / N
    let (title, body) = app.panel_view().unwrap();
    assert_eq!(title, "Close worktree session");
    assert!(body.iter().any(|l| l.contains("main repository /work/repo is not touched")) && body.iter().any(|l| l.contains("branch 'feat/demo' stays")), "{body:?}");
    assert!(body.iter().any(|l| l.starts_with("K  ")) && body.iter().any(|l| l.starts_with("R  ")), "{body:?}");

    app.ui.panel.as_mut().unwrap().ask.as_mut().unwrap().dirty_confirm = true;
    let (dtitle, dbody) = app.panel_view().unwrap();
    assert_eq!(dtitle, "Uncommitted changes in worktree");
    assert!(dbody.iter().any(|l| l.starts_with("D  ")) && dbody.iter().any(|l| l.starts_with("K  ")), "{dbody:?}");
    app.confirm_key('n');
    assert!(app.ui.panel.is_none() && app.ed.text() == "my draft");
}

#[test]
fn clicking_a_row_while_about_or_rename_is_open_closes_the_panel_enters_that_session_and_never_leaks_panel_text() {
    let mut app = open("running", "idle", "/work/api");
    app.session = "session-s0".into();
    app.ui.rows.push(Row { session: "session-s1".into(), provider: "claude".into(), state: "running".into(), activity: "idle".into(), generation: 1, cwd: "/work/web".into(), name: "web".into(), ..Default::default() });
    app.ui.numbered.push("session-s1".into());

    // 1) Open About Lico, then click the already-selected session-s0 -> About closes and session-s0 is shown with its draft intact.
    app.run_cmd(Cmd::About);
    assert_eq!(step(&app), Some(Step::About));
    app.row_click("session-s0".into());
    assert!(app.ui.panel.is_none() && app.session == "session-s0" && app.ed.text() == "my draft");

    // 2) Open About Lico again, then click session-s1 -> About closes and session-s1 is queued/entered immediately.
    app.run_cmd(Cmd::About);
    app.row_click("session-s1".into());
    assert!(app.ui.panel.is_none() && app.pending_show == Some(("session-s1".into(), None)));

    // 3) Open Rename on session-s0, type HALF, then click session-s1 -> Rename closes cleanly, restores session-s0's draft before switching, and never leaks HALF.
    app.pending_show = None;
    assert_eq!(app.ed.text(), "my draft");
    app.run_cmd(Cmd::Rename);
    app.ed.put(HALF);
    app.row_click("session-s1".into());
    assert!(app.ui.panel.is_none() && app.pending_show == Some(("session-s1".into(), None)));
    assert_eq!(app.ed.text(), "my draft", "{HALF} must never leak into drafts");
}

#[test]
fn the_question_of_a_chat_kept_on_another_computer_names_it_and_whom_the_deletion_reaches_and_every_other_question_reads_as_before() {
    let asked = |provider: &str, ssh_host: &str, activity: &str| {
        let mut app = open("running", activity, "/srv/work");
        (app.ui.rows[0].provider, app.ui.rows[0].ssh_host) = (provider.into(), ssh_host.into());
        app.run_cmd(Cmd::Delete);
        app.panel_view().unwrap().1
    };
    const END: [&str; 4] = ["The folder /srv/work is not touched.", "", "Y  delete it", "N  keep it"];
    let with = |first: &[&str]| first.iter().chain(END.iter()).map(|l| l.to_string()).collect::<Vec<_>>();
    // a Local LLM chat whose work is done on another computer: its record is in the home of that computer
    let there = "Its conversation is kept on gpu-box. It is removed there, for every computer that opened it.";
    assert_eq!(asked("local", "gpu-box", "idle"), with(&["Delete \"api\"? This cannot be undone.", "Its process, if any, is stopped first.", there]));
    assert_eq!(asked("local", "gpu-box", "working"), with(&["Delete \"api\"? This cannot be undone.", "A turn is running: it is stopped first.", there]));
    // a Local LLM chat of this computer, and a program over ssh that keeps its conversation itself: as before
    let before = with(&["Delete \"api\"? This cannot be undone.", "Its process, if any, is stopped first. Its record is removed for good."]);
    assert_eq!((asked("local", "", "idle"), asked("claude", "gpu-box", "idle"), asked("codex", "", "idle")), (before.clone(), before.clone(), before));
    // the other questions of such a chat say nothing new
    let mut app = open("running", "idle", "/srv/work");
    (app.ui.rows[0].provider, app.ui.rows[0].ssh_host) = ("local".into(), "gpu-box".into());
    app.run_cmd(Cmd::Rename);
    assert!(app.panel_view().unwrap().1.iter().all(|l| !l.contains("gpu-box")) && app.ui.panel.as_ref().unwrap().ask.as_ref().unwrap().detail.is_empty());
}

#[test]
fn a_refused_deletion_says_who_has_the_chat_open_and_a_deletion_whose_record_stays_says_where_and_why() {
    assert_eq!(why("record_held"), "another Lico has this conversation open right now; close it there, or try again in a minute");
    assert_eq!(deleted(&json!({"ok": 1, "session": "session-s0"})), "Session deleted.");
    assert_eq!(deleted(&json!({"ok": 1, "session": "session-s0", "kept_there": {"ssh_host": "gpu-box", "error": "ssh_unreachable"}})), "Session deleted here. Its conversation stays on gpu-box: that computer did not answer.");
    assert_eq!(deleted(&json!({"ok": 1, "session": "session-s0", "kept_there": {"ssh_host": "gpu-box", "error": "remote_unsupported"}})), "Session deleted here. Its conversation stays on gpu-box: that computer cannot run the small program Lico needs there (Linux on Intel, AMD or ARM).");
    // the question stays open with the reason when the host refuses (here: no host answers at all)
    let mut app = open("disconnected", "idle", "/srv/work");
    (app.ui.rows[0].provider, app.ui.rows[0].ssh_host) = ("local".into(), "gpu-box".into());
    app.run_cmd(Cmd::Delete);
    app.confirm_key('y');
    assert!(step(&app) == Some(Step::Confirm) && notice(&app).starts_with("Not done: ") && app.ui.rows.len() == 1, "{}", notice(&app));
}

#[test]
fn after_a_deletion_the_card_of_a_removed_conversation_is_gone_and_the_card_of_one_that_stays_names_no_tab_with_no_list_asked_for() {
    use super::super::super::sidebar_chats::ChatEntry;
    let card = |name: &str, open: Option<&str>| ChatEntry {
        provider: "local".into(),
        provider_session: name.into(),
        account: None,
        account_label: None,
        ssh_host: Some("gpu-box".into()),
        cwd: None,
        global: false,
        title: name.into(),
        updated_at: 0,
        open_session: open.map(str::to_string),
        open_state: open.map(|_| "disconnected".to_string()),
        running_elsewhere: false,
        subagents: 0,
        deleted: false, archived: false,
    };
    let mut app = open("disconnected", "idle", "/srv/work");
    let shown = |app: &App| app.ui.sidebar.chats.items.iter().map(|it| (it.provider_session.clone(), it.open_session.clone(), it.open_state.clone())).collect::<Vec<_>>();
    let open_in = |id: &str| Some(id.to_string());
    app.ui.sidebar.chats.items = vec![card("one", Some("s1")), card("two", Some("s2")), card("three", None)];
    app.ui.sidebar.chats.total = 3;
    let asked = app.ui.sidebar.chats.load_count;
    app.chats_forget("s1", false); // its conversation stays on its computer: the card stays and can be opened again
    assert_eq!(shown(&app), [("one".into(), None, None), ("two".into(), open_in("s2"), Some("disconnected".into())), ("three".into(), None, None)]);
    assert_eq!(app.ui.sidebar.chats.total, 3);
    app.chats_forget("s2", true); // its conversation is removed there: there is nothing to open
    assert_eq!(shown(&app), [("one".into(), None, None), ("three".into(), None, None)]);
    assert_eq!((app.ui.sidebar.chats.total, app.ui.sidebar.chats.load_count, app.ui.sidebar.chats.loading), (2, asked, false));
    let mut late = vec![card("one", Some("s1")), card("four", Some("s4"))]; // a list that was asked for before the deletion
    app.ui.sidebar.chats.leave_the_gone(&mut late);
    assert_eq!(late.iter().map(|it| (it.open_session.is_some(), it.open_state.is_some())).collect::<Vec<_>>(), [(false, false), (true, true)], "it does not bring the tab back");
    app.chats_forget("s9", true); // a session of no card changes nothing
    assert_eq!((shown(&app).len(), app.ui.sidebar.chats.total), (2, 2));
}

#[test]
fn archive_confirmation_cancels_cleanly_on_n_and_sends_force_true_on_y() {
    use super::super::sendto::tests::fake_host;
    use lico_host::handoff::Scratch;

    let mut app = open("running", "working", "/work/demo");
    app.archive_confirm_open("agy".into(), "conv-1".into(), "worker-1".into());
    assert_eq!(step(&app), Some(Step::Confirm));
    let (title, body) = app.panel_view().unwrap();
    assert_eq!(title, "Archive session");
    assert!(body.iter().any(|l| l == "Stop the work of \"worker-1\" and archive it?"), "{body:?}");
    assert!(body.iter().any(|l| l == "Y  stop and archive") && body.iter().any(|l| l == "N  keep it running"), "{body:?}");

    // N cancels cleanly and restores the parked draft.
    app.confirm_key('n');
    assert!(app.ui.panel.is_none() && app.ed.text() == "my draft");

    // Y when host is unreachable keeps the confirmation open with notice.
    app.archive_confirm_open("agy".into(), "conv-1".into(), "worker-1".into());
    app.confirm_key('y');
    assert!(step(&app) == Some(Step::Confirm) && notice(&app).contains("Not done: the host did not answer"), "{}", notice(&app));

    // Y when host succeeds sends session.archive with force=true, closes panel, and sets flash.
    let dir = Scratch::new("confirm-archive-force");
    let (socket, host) = fake_host(&dir, vec![json!({"ok": 1, "provider": "agy", "provider_session": "conv-1", "archived": true})]);
    app.socket = socket;
    app.confirm_key('y');
    assert!(app.ui.panel.is_none() && app.ed.text() == "my draft");
    assert_eq!(app.ui.flash.as_deref(), Some("Archived: a click opens it to be read, and nothing is started."));
    let asked = host.join().unwrap();
    assert_eq!(asked, vec![json!({"op": "session.archive", "provider": "agy", "provider_session": "conv-1", "archived": true, "force": true})]);
}
