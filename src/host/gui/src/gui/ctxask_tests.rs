use super::*;

fn row(id: &str, provider: &str, used: u64, activity: &str, background: u32) -> Row {
    Row { session: id.into(), provider: provider.into(), state: "running".into(), activity: activity.into(), fill: Some((used, Some(1_050_000))), background, ..Default::default() }
}

fn offered(row: &Row) -> (String, Vec<(&'static str, bool)>) {
    let (said, choices) = question(row, 300_000);
    (said, choices.iter().map(|c| (c.key, c.best)).collect())
}

#[test]
fn the_question_comes_once_each_time_a_conversation_goes_over_and_memory_asks_nothing() {
    let (mut heavy, over) = (row("c_s1", "claude", 100_000, "idle", 0), row("c_s1", "claude", 301_000, "idle", 0));
    heavy.max_rss_kb = 4 << 20;
    assert!(!first_red(&heavy), "four GiB of memory are no question");
    assert!(!first_red(&row("c_s1", "claude", 250_000, "idle", 0)), "near the limit is not over it");
    assert!(first_red(&over) && !first_red(&over));
    first_red(&heavy);
    assert!(first_red(&over), "it was made shorter and has grown again");
}

#[test]
fn a_session_that_is_being_compacted_is_left_alone_until_its_program_says_another_figure() {
    COMPACTING.lock().unwrap().insert("c_s2".into(), 301_000);
    assert!(!may_ask(&row("c_s2", "agy", 301_000, "idle", 0)), "agy says the new figure with its next answer");
    assert!(!may_ask(&Row { fill: None, ..row("c_s2", "agy", 0, "idle", 0) }));
    assert!(may_ask(&row("c_s2", "agy", 330_000, "idle", 0)));
    let waits = Row { compaction: "waits".into(), ..row("c_s4", "agy", 340_000, "working", 0) };
    assert!(!may_ask(&waits), "it was asked for, and waits for the end of the turn, however the figure grows");
    assert!(!may_ask(&row("c_s4", "agy", 340_000, "idle", 0)), "done: the figure is the one before it");
    assert!(may_ask(&row("c_s4", "agy", 350_000, "idle", 0)));
    assert!(!may_ask(&Row { compacts_at: Some(267_000), ..row("c_s5", "claude", 301_000, "idle", 0) }), "the program does it by itself");
    assert!(!may_ask(&Row { compacts_awaited: true, ..row("c_s6", "claude", 301_000, "idle", 0) }), "not known yet whose point counts: a conversation that was opened again (M31-P07x)");
    let mut held = row("c_s3", "claude", 301_000, "idle", 0);
    held.held_by = "claude (pid 7)".into();
    assert!(!may_ask(&held), "its conversation is another program's to end");
}

#[test]
fn what_runs_in_the_background_or_a_turn_at_work_is_best_compacted_and_a_quiet_session_best_begun_anew() {
    let (said, choices) = offered(&row("c", "claude", 301_400, "idle", 0));
    assert_eq!(said, "This conversation holds 301k tokens; your limit is 300k.");
    assert_eq!(choices, [("C", false), ("E", true), ("1", false), ("2", false), ("3", false), ("X", false), ("N", false)]);
    assert_eq!(offered(&row("c", "claude", 301_400, "idle", 2)).1, [("C", true), ("E", false), ("1", false), ("2", false), ("3", false), ("X", false), ("N", false)]);
    assert_eq!(offered(&row("c", "agy", 301_400, "working", 0)).1, [("C", true), ("E", false), ("1", false), ("2", false), ("3", false), ("X", false), ("N", false)]);
    assert_eq!(offered(&row("c", "local", 301_400, "idle", 0)).1, [("E", true), ("1", false), ("2", false), ("3", false), ("X", false), ("N", false)], "a local model has no compaction");
    assert_eq!(offered(&row("c", "claude", 12_000, "idle", 0)).0, "This conversation holds 12k tokens, less than your limit of 300k.");
}

#[test]
fn a_compaction_that_waits_is_said_and_not_offered_again() {
    let (said, choices) = offered(&Row { compaction: "waits".into(), ..row("c", "claude", 301_000, "working", 0) });
    assert!(said.ends_with("It is compacted when this turn ends: you asked for it."), "{said}");
    assert_eq!(choices, [("E", false), ("1", false), ("2", false), ("3", false), ("X", false), ("N", false)]);
    let (said, choices) = offered(&Row { compacts_at: Some(267_000), ..row("c", "claude", 230_000, "idle", 0) });
    assert_eq!(said, "This conversation holds 230k tokens; its program compacts it by itself at 267k.");
    assert_eq!(choices[0].0, "C", "a click on the square offers it all the same");
}

#[test]
fn what_ends_with_the_program_is_said() {
    let means = |r: &Row, key: &str| question(r, 300_000).1.into_iter().find(|c| c.key == key).unwrap().means;
    assert!(means(&row("c", "claude", 301_000, "idle", 2), "E").ends_with("2 background tasks end with it."));
    assert!(means(&row("c", "claude", 301_000, "idle", 1), "X").ends_with("1 background task ends with it."));
    assert!(means(&row("c", "claude", 301_000, "idle", 0), "E").ends_with("Same name, folder and model."));
    assert!(means(&row("c", "agy", 301_000, "idle", 0), "E").ends_with("What it runs in the background ends with it."), "agy does not say how many there are");
    assert!(means(&row("c", "claude", 301_000, "working", 0), "E").ends_with("is cut and taken up again.") && means(&row("c", "claude", 301_000, "working", 0), "X").ends_with("is cut."));
    assert!(means(&row("c", "claude", 301_000, "working", 1), "C").contains("keep running"));
}

#[test]
fn what_claude_keeps_in_the_program_that_stays_is_said_and_no_more() {
    let means = |r: &Row, key: &str| question(r, 300_000).1.into_iter().find(|c| c.key == key).unwrap().means;
    let stays = |activity: &str, background: u32| Row { renewal: "stays".into(), ..row("c", "claude", 301_000, activity, background) };
    let best = |r: &Row| offered(r).1.into_iter().filter(|c| c.1).map(|c| c.0).collect::<Vec<_>>();
    // at rest everything goes on but a goal, and that is the way to take (card 60)
    for background in [0, 2] {
        let said = means(&stays("idle", background), "E");
        assert!(said.starts_with("The program stays: only its conversation is emptied") && said.ends_with("timers go on; a goal set with /goal does not."), "{said}");
        assert_eq!(best(&stays("idle", background)), ["E"]);
    }
    // in a turn the answer is cut, and what cannot go on is named
    let said = means(&stays("working", 1), "E");
    assert!(said.contains("is cut and taken up again.") && said.ends_with("A command that runs in this turn goes on, a call of an MCP tool is cut."), "{said}");
    assert_eq!(best(&stays("working", 1)), ["C"]);
    // the end of the session is the end of all of it
    assert!(means(&stays("idle", 2), "X").ends_with("2 background tasks end with it. If it has timers, they end with it."));
    assert!(means(&stays("idle", 0), "X").ends_with("opens it again. If it has timers, they end with it."));
    // the program has not said that it is empty: another press starts it again
    let late = Row { renewal: "late".into(), ..row("c", "claude", 301_000, "idle", 2) };
    assert!(offered(&late).0.ends_with("The program was asked to empty it and has not answered yet; that may still come."));
    let said = means(&late, "E");
    assert!(said.starts_with("The program starts again with an empty context") && said.ends_with("What it runs in the background and its timers end with it."), "{said}");
    assert_eq!(late.background_part(), " | BG: 2 | emptying not confirmed");
    // compacting is not offered then: it would be held back, and not sent when the word comes (M36-P02)
    for (activity, background, goes) in [("idle", 2, false), ("working", 0, false), ("idle", 0, true)] {
        let late = Row { renewal: "late".into(), ..row("c", "claude", 301_000, activity, background) };
        assert_eq!(offered(&late).1, [("E", goes), ("1", false), ("2", false), ("3", false), ("X", false), ("N", false)], "{activity} {background}");
    }
    // one that is off, and the other programs, are started again
    let off = Row { state: "disconnected".into(), ..row("c", "claude", 301_000, "idle", 0) };
    assert!(means(&off, "E").starts_with("The program starts again") && means(&row("c", "codex", 301_000, "idle", 1), "E").ends_with("1 background task ends with it."));
}

#[test]
fn agy_that_stays_goes_on_in_a_short_context_and_it_is_said_what_goes_on_and_what_is_lost() {
    let means = |r: &Row, key: &str| question(r, 300_000).1.into_iter().find(|c| c.key == key).unwrap().means;
    let is = |renewal: &str, activity: &str| Row { renewal: renewal.into(), ..row("c", "agy", 301_000, activity, 1) };
    let best = |r: &Row| offered(r).1.into_iter().filter(|c| c.1).map(|c| c.0).collect::<Vec<_>>();
    let said = means(&is("stays", "idle"), "E");
    for part in ["it goes on in a short context", "Background commands, timers, sub-agents, a swarm and a goal go on, with the same model and effort.", "Its list of steps is lost."] { assert!(said.contains(part), "{said}"); }
    assert!(!said.contains("empt") && !said.contains(" cut"), "{said}");
    assert_eq!(means(&is("stays", "working"), "E"), format!("{said} The step that runs is finished first."));
    assert_eq!((best(&is("stays", "idle")), best(&is("stays", "working"))), (vec!["E"], vec!["E"]), "nothing ends with it, also not the answer that is being written");
    assert!(means(&is("stays", "idle"), "X").contains("1 background task ends with it."));
    // it waits for the person, or for the program: another press starts the program again
    for (renewal, words, part) in [("answer", "after your answer to the open question.", " | BG: 1 | goes on after your answer"), ("late", "It finishes its step first, and the summary of a long conversation takes a while.", " | BG: 1 | is being shortened")] {
        let row = is(renewal, "idle");
        assert!(offered(&row).0.ends_with(words) && row.background_part() == part, "{} {}", offered(&row).0, row.background_part());
        assert!(means(&row, "E").starts_with("The program starts again with an empty context") && means(&row, "E").ends_with("What it runs in the background and its timers end with it."));
    }
    // it was tried and nothing was changed
    let failed = Row { not_shortened: true, ..is("stays", "idle") };
    assert!(offered(&failed).0.ends_with("It could not be shortened the last time.") && failed.background_part().ends_with(" | the context could not be shortened"));
    // one that holds nothing starts again, as before
    assert!(means(&is("", "idle"), "E").starts_with("The program starts again with an empty context"));
}

#[test]
fn the_question_lies_over_the_conversation_and_a_press_on_any_line_of_a_choice_takes_it() {
    let mut a = crate::gui::scroll_oracle::app(1.0, false);
    a.ui.rows = vec![row("session-s0", "claude", 301_000, "idle", 0)];
    a.session = "session-s0".into();
    a.ask_open(Act::Context);
    assert!(a.over_chat() && a.full_panel_view().is_none(), "the conversation stays in sight");
    let (heading, lines) = a.over_chat_lines().unwrap();
    assert_eq!(heading, "Reset session");
    a.context_pick_line(0);
    assert!(a.context_asked().is_some(), "the sentence is no choice");
    let at = lines.iter().position(|l| l.row == crate::gui::dashboard_ui::Row::Part("N".into())).unwrap();
    a.context_pick_line(at);
    assert!(a.context_asked().is_none() && !a.over_chat());
}

#[test]
fn every_program_but_its_own_is_offered_under_one_sentence_and_a_closed_session_has_nothing_to_end() {
    let labels = |r: &Row| question(r, 300_000).1.into_iter().filter(|c| c.key.parse::<u8>().is_ok()).map(|c| (c.key, c.label, c.over.is_some())).collect::<Vec<_>>();
    assert_eq!(labels(&row("c", "claude", 1, "idle", 0)), [("1", "Continue in Codex", true), ("2", "Continue in agy", false), ("3", "Continue in a local LLM", false)]);
    assert_eq!(labels(&row("c", "local", 1, "idle", 0)), [("1", "Continue in Claude", true), ("2", "Continue in Codex", false), ("3", "Continue in agy", false)]);
    let closed = Row { state: "disconnected".into(), ..row("c", "codex", 1, "idle", 0) };
    assert_eq!(offered(&closed).1.iter().map(|c| c.0).collect::<Vec<_>>(), ["E", "1", "2", "3", "N"]);
}

#[test]
fn a_local_model_is_chosen_in_the_steps_of_a_local_session_and_back_leads_to_the_dialog() {
    let mut a = crate::gui::scroll_oracle::app(1.0, false);
    a.ui.rows = vec![Row { generation: 4, ..row("session-s0", "claude", 1_000, "idle", 0) }];
    a.session = "session-s0".into();
    a.ask_open(Act::Context);
    a.context_key('3');
    let form = |a: &crate::gui::App| a.ui.panel.as_ref().and_then(|p| p.form.as_ref()).map(|f| (f.local, f.going_on.clone()));
    assert_eq!(form(&a), Some((true, Some(("session-s0".into(), 4)))));
    assert_eq!(a.form_title(a.ui.panel.as_ref().unwrap()), "Continue in a local LLM");
    a.wizard_back_for_tests();
    assert!(form(&a).is_none() && a.context_asked().is_some());
}

#[test]
fn exit_and_continue_dispatches_session_renew_and_handles_both_success_and_error_replies() {
    use crate::gui::panel::sendto::tests::fake_host;
    use lico_host::handoff::Scratch;
    let dir = Scratch::new("ctxask-async-renew");
    let (sock, host) = fake_host(
        &dir,
        vec![
            json!({"ok": 1, "generation": 5}),
            json!({"ok": 0, "error": "no_conversation_yet"}),
        ],
    );
    let mut a = crate::gui::scroll_oracle::app(1.0, false);
    a.socket = sock;
    a.ui.rows = vec![Row { generation: 4, ..row("session-s0", "claude", 310_000, "idle", 0) }];
    a.session = "session-s0".into();

    a.ask_open(Act::Context);
    a.context_pick("E");
    assert!(a.ui.panel.is_none());
    assert!(!a.ui.inflight.renew.contains("session-s0"));
    assert_eq!(a.ui.flash.as_deref(), Some("The session goes on in an empty context."));

    a.ask_open(Act::Context);
    a.context_pick("1");
    assert!(a.ui.panel.is_none());
    assert!(!a.ui.inflight.renew.contains("session-s0"));
    assert_eq!(a.ui.flash.as_deref(), Some("Not done: nothing was said in this session yet."));

    assert_eq!(
        host.join().unwrap(),
        vec![
            json!({"op": "session.renew", "session": "session-s0", "generation": 4}),
            json!({"op": "session.renew", "session": "session-s0", "generation": 4, "kind": "codex"}),
        ]
    );
}

#[test]
fn folder_missing_on_renew_opens_migrate_in_renew_mode_without_ctrl_r_flash() {
    use crate::gui::migrate_ui::{MigrateMode, MigrateStage};
    use crate::gui::panel::Step;
    use lico_gui_primitives::lang::{self, Lang};
    use lico_host::handoff::Scratch;

    let scratch = Scratch::new("ctxask-folder-missing");
    let existing_sidebar = scratch.0.join("existing_sidebar");
    let existing_saved = scratch.0.join("existing_saved");
    let missing_dir = scratch.0.join("deleted_inhouse_data");
    std::fs::create_dir_all(&existing_sidebar).unwrap();
    std::fs::create_dir_all(&existing_saved).unwrap();
    let sidebar_s = existing_sidebar.to_string_lossy().into_owned();
    let saved_s = existing_saved.to_string_lossy().into_owned();
    let missing_s = missing_dir.to_string_lossy().into_owned();

    // 1. Same-program Exit and Continue (`!switch_new`) opens Step::Migrate in MigrateMode::Renew
    //    and prefills existing local sidebar.cwd instead of the deleted session folder.
    let mut a = crate::gui::scroll_oracle::app(1.0, false);
    a.session = "session-s0".into();
    a.ui.sidebar.global_scope = false;
    a.ui.sidebar.cwd = sidebar_s.clone();
    a.ui.saved_cwd = saved_s.clone();
    a.ui.rows = vec![Row { state: "disconnected".into(), generation: 4, cwd: missing_s.clone(), ..row("session-s0", "agy", 310_000, "idle", 0) }];

    a.on_session_renew_done("session-s0".into(), 4, true, false, json!({"ok": 0, "error": "folder_missing"}));
    assert_eq!(a.ui.panel.as_ref().map(|p| p.step), Some(Step::Migrate));
    assert_eq!(a.migrate_ref().map(|m| (m.stage, m.mode)), Some((MigrateStage::AskDir, MigrateMode::Renew)));
    assert_eq!(a.ed.text(), sidebar_s, "prefills existing local sidebar dir");
    let flash = a.ui.flash.as_deref().unwrap_or("");
    assert_eq!(flash, "That folder is gone - choose a new folder to continue this session.");
    assert!(!flash.contains("Ctrl+R"), "must never show misleading Ctrl+R hint: {flash}");

    // 2. When sidebar.cwd equals the deleted dir, falls back to existing saved_cwd; when neither exists, leaves input empty.
    a.panel_close();
    a.ui.sidebar.cwd = missing_s.clone();
    a.on_session_renew_done("session-s0".into(), 4, true, false, json!({"ok": 0, "error": "folder_missing"}));
    assert_eq!(a.ed.text(), saved_s, "falls back to existing saved_cwd when sidebar points at missing dir");

    a.panel_close();
    a.ui.saved_cwd = missing_s.clone();
    a.on_session_renew_done("session-s0".into(), 4, true, false, json!({"ok": 0, "error": "folder_missing"}));
    assert_eq!(a.ed.text(), "", "never prefills the deleted folder when no existing folder is known");

    // 3. Cross-program `switch_new` opens Step::Migrate in MigrateMode::Auto with accurate flash.
    a.panel_close();
    a.ui.sidebar.cwd = sidebar_s.clone();
    a.on_session_renew_done("session-s0".into(), 4, false, true, json!({"ok": 0, "error": "folder_missing"}));
    assert_eq!(a.migrate_ref().map(|m| (m.stage, m.mode)), Some((MigrateStage::AskDir, MigrateMode::Auto)));
    assert_eq!(a.ui.flash.as_deref(), Some("That folder is gone - move the session to an existing folder first."));

    // 4. Ineligible session (worktree or SSH) does not open Step::Migrate and shows accurate non-Ctrl+R flash.
    a.panel_close();
    a.ui.rows[0].ssh_host = "gpu-box".into();
    a.on_session_renew_done("session-s0".into(), 4, true, false, json!({"ok": 0, "error": "folder_missing"}));
    assert!(a.ui.panel.is_none());
    let ineligible_flash = a.ui.flash.as_deref().unwrap_or("");
    assert_eq!(ineligible_flash, "Not done: that folder is gone. Use Move to folder... after restoring or picking a folder.");
    assert!(!ineligible_flash.contains("Ctrl+R"));

    // 5. Korean translations cover all 3 new recovery messages.
    let _ko = lang::scoped(Lang::Korean);
    for msg in [
        "That folder is gone - choose a new folder to continue this session.",
        "That folder is gone - move the session to an existing folder first.",
        "Not done: that folder is gone. Use Move to folder... after restoring or picking a folder.",
    ] {
        assert!(lang::say(msg).chars().any(|c| ('가'..='힣').contains(&c)), "missing Korean for {msg}");
    }
}
