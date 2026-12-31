//! Host-coupled tests for block-fold click interactions and times gutter / stamps wiring on `App`.

mod block_fold_click {
    use crate::gui::block_fold::{State, MAX_FOLDED};
    use crate::gui::blocks::{kind_of, Kind};
    use crate::gui::menu::{group_of, place_of, Cmd, Place};
    use crate::gui::panel::Step;
    use crate::gui::scroll_oracle::app;
    use crate::gui::App;
    use serde_json::json;

    const W: usize = 1600;
    const H: usize = 800;

    struct Window {
        app: App,
        buf: Vec<u32>,
    }

    impl Window {
        fn new(lines: &[&str]) -> Window {
            Window::with_start(lines, true) // the tests of the click are of `M24-P11c`: every block open to begin with
        }

        /// A window of the conversation as the setting `fold_answers` has it: `start_open` is true when it is off.
        fn with_start(lines: &[&str], start_open: bool) -> Window {
            let mut app = app(1.0, false);
            app.ui.block_fold.start_open = start_open;
            for (i, text) in lines.iter().enumerate() {
                app.push_line(10 + i as i64, text.to_string());
            }
            let mut w = Window { app, buf: vec![0; W * H] };
            w.frame();
            w
        }

        fn frame(&mut self) {
            assert!(self.app.compose(&mut self.buf, W, H, 0).is_some(), "nothing was drawn");
        }

        /// The point in the middle of the line with the raw index `raw`.
        fn at(&self, raw: usize) -> (f32, f32) {
            let line = self.app.ui.hit_lines.iter().find(|l| l.2 == raw).unwrap_or_else(|| panic!("line {raw} is not on the screen: {:?}", self.app.ui.hit_lines));
            (self.app.effective_list_w(1.0) as f32 + 300.0, (line.0 + line.1) / 2.0)
        }

        /// A stationary click on the line, then the frame that follows it.
        fn click(&mut self, raw: usize) {
            let (x, y) = self.at(raw);
            self.app.main_mouse_press(x, y);
            self.app.main_mouse_release();
            self.frame();
        }

        fn shown(&self) -> Vec<String> {
            self.app.shown_lines_dump()
        }
    }

    const CONVERSATION: [&str; 5] = [">> hello there", "Reply line one", "Reply line two", "Reply line three", ">> thanks"];

    #[test]
    fn a_click_selects_the_whole_block_and_copies_nothing() {
        let mut w = Window::new(&CONVERSATION);
        w.click(2);
        assert_eq!(w.app.ui.sel, Some((1, 3)), "the reply from its first line to its last, though the click was on the middle one");
        assert_eq!(w.shown().len(), 5, "nothing is folded by a first click");
        assert_eq!(w.app.selection_text().as_deref(), Some("Reply line one\nReply line two\nReply line three"));
        assert_eq!(w.app.ui.copied, 0, "a click selects, it does not copy");
    }

    #[test]
    fn a_second_click_folds_the_block_and_a_third_opens_it() {
        let mut w = Window::new(&CONVERSATION);
        w.click(2);
        w.click(2);
        assert_eq!(w.shown(), [">> hello there", "▸ Reply line one  / 3 lines", ">> thanks"]);
        assert_eq!(w.app.ui.sel, Some((1, 1)), "the block is the selection still, as one line");
        assert_eq!(w.app.selection_text().as_deref(), Some("Reply line one\nReply line two\nReply line three"), "a folded block that is selected is copied whole (M25-P09), not as the one line that stands for it");
        w.click(1);
        assert_eq!(w.shown(), CONVERSATION, "a click on the folded line opens the block");
        assert_eq!(w.app.ui.sel, Some((1, 3)), "and the whole block is selected again");
        w.click(3);
        assert_eq!(w.shown().len(), 3, "and so on, for as long as the person clicks");
    }

    #[test]
    fn a_short_line_is_selected_and_stays_open() {
        let mut w = Window::new(&CONVERSATION);
        w.click(0);
        assert_eq!(w.app.ui.sel, Some((0, 0)));
        w.click(0);
        assert_eq!((w.app.ui.sel, w.shown().len()), (Some((0, 0)), 5), "a line of one short row has nothing to fold");
        assert!(w.app.ui.block_fold.folded.is_empty());
    }

    #[test]
    fn a_click_on_another_block_moves_the_selection_and_folds_nothing() {
        let mut w = Window::new(&CONVERSATION);
        w.click(2);
        w.click(4);
        assert_eq!(w.app.ui.sel, Some((4, 4)));
        assert_eq!(w.shown().len(), 5);
        w.click(1);
        assert_eq!(w.app.ui.sel, Some((1, 3)), "the reply is selected again, not folded: it was not the selection");
        assert_eq!(w.shown().len(), 5);
    }

    #[test]
    fn the_press_alone_remembers_what_was_selected_and_a_drag_selects_char_range() {
        let mut w = Window::new(&CONVERSATION);
        w.click(2);
        let (x, y) = w.at(2);
        w.app.main_mouse_press(x, y);
        assert_eq!(w.app.ui.block_fold.before, Some((1, 3)), "the selection before the button went down");
        assert_eq!(w.app.ui.sel, Some((1, 3)), "press alone must not flash a premature single-line selection");
        assert!(w.app.ui.tx_sel.is_none());
        let (x3, y3) = w.at(3);
        w.app.main_mouse_drag(x3, y3);
        assert_eq!(w.app.ui.sel, None, "drag replaces whole-block selection with character selection");
        assert_eq!(w.app.ui.block_fold.before, None, "drag disarms block fold");
        assert_eq!(w.app.ui.tx_sel.map(|r| r.raw_span()), Some((2, 3)), "a drag selects the spanned lines by character");
        assert!(w.app.ui.block_fold.folded.is_empty());
    }

    #[test]
    fn a_selection_that_was_made_backwards_counts_as_the_block_when_it_is_the_block() {
        let mut w = Window::new(&CONVERSATION);
        w.app.ui.sel = Some((3, 1));
        let (x, y) = w.at(2);
        w.app.main_mouse_press(x, y);
        assert_eq!(w.app.ui.block_fold.before, Some((1, 3)), "the lower index first");
    }

    #[test]
    fn a_card_of_a_command_keeps_its_one_click() {
        let mut w = Window::new(&["Answer", "$ ls", "a.txt", "[exit 0]", "Done"]);
        w.app.ui.chat_detail = true;
        w.app.ui.composed = None;
        w.frame();
        assert_eq!(w.shown().iter().filter(|l| l.starts_with('▸')).count(), 1, "the card is folded to begin with");
        w.click(1);
        assert!(w.shown().iter().any(|l| l.starts_with('▾')), "one click opens it: {:?}", w.shown());
        assert_eq!(w.app.ui.sel, None, "as it always did");
        assert!(w.app.ui.block_fold.folded.is_empty());
    }

    #[test]
    fn the_block_click_is_not_for_a_note_or_a_card() {
        let w = Window::new(&["Answer", "[error] boom", "$ ls", "a.txt", "[exit 0]", "Done"]);
        let mut app = w.app;
        assert!(!app.try_block_click(1), "a note");
        assert!(!app.try_block_click(2), "the head of a card");
        assert!(!app.try_block_click(3), "its output");
        assert!(app.try_block_click(0), "the agent's reply");
        assert!(app.try_block_click(5), "and the one after the card");
    }

    #[test]
    fn a_note_is_one_line_and_keeps_the_line_click() {
        let mut w = Window::new(&["Answer", "[error] boom", "Done"]);
        w.click(1);
        assert_eq!(w.app.ui.sel, Some((1, 1)));
        w.click(1);
        assert_eq!((w.app.ui.sel, w.shown().len()), (Some((1, 1)), 3));
    }

    #[test]
    fn the_click_is_left_alone_where_a_block_has_no_meaning() {
        let mut w = Window::new(&CONVERSATION);
        w.app.ui.show_events = true;
        assert!(!w.app.try_block_click(2), "in the view of the internal events");
        w.app.ui.show_events = false;
        w.app.session.clear();
        assert!(!w.app.try_block_click(2), "with no session");
        w.app.session = "session-s0".into();
        assert!(!w.app.try_block_click(99), "a line the transcript does not hold");
        w.app.panel_open(Step::Label);
        assert!(!w.app.try_block_click(2), "in a panel");
        assert!(w.app.ui.block_fold.folded.is_empty());
    }

    #[test]
    fn a_toggle_drops_the_frame_that_was_kept_and_marks_the_window_for_a_frame() {
        let mut w = Window::new(&CONVERSATION);
        w.click(2);
        let (x, y) = w.at(2);
        w.app.dirty = false;
        w.app.main_mouse_press(x, y);
        w.app.main_mouse_release();
        assert!(w.app.ui.composed.is_none(), "what the buffer holds is not what the next frame needs");
        assert!(w.app.dirty);
    }

    #[test]
    fn a_reply_that_grows_after_it_was_folded_grows_the_count() {
        let mut w = Window::new(&[">> question", "Reply line one", "Reply line two", "Reply line three"]);
        w.click(2);
        w.click(2);
        assert_eq!(w.shown(), [">> question", "▸ Reply line one  / 3 lines"]);
        w.app.push_line(20, "Reply line four".into());
        w.frame();
        assert_eq!(w.shown(), [">> question", "▸ Reply line one  / 4 lines"]);
    }

    #[test]
    fn the_set_of_folded_blocks_starts_again_when_it_is_full() {
        let mut w = Window::new(&CONVERSATION);
        for n in 0..MAX_FOLDED as i64 {
            w.app.ui.block_fold.folded.insert(("session-s0".into(), 1_000 + n));
        }
        w.click(2);
        w.click(2);
        assert_eq!(w.app.ui.block_fold.folded.len(), 1, "the old keys went, the new one is there");
        assert_eq!(w.shown().len(), 3);
    }

    #[test]
    fn the_time_of_a_folded_block_is_the_time_of_its_first_line() {
        let mut w = Window::new(&CONVERSATION);
        w.click(2);
        w.click(2);
        let line = w.app.ui.hit_lines.iter().find(|l| l.2 == 1).expect("the pill is on the screen");
        assert_eq!(w.app.view.as_ref().and_then(|v| v.lines.get(line.2)).map(|l| l.0), Some(11), "the seq under the pill is the first line's");
        assert_eq!(kind_of(line.3), Kind::Response);
    }

    #[test]
    fn a_conversation_begins_with_the_answer_folded_a_click_selects_it_and_the_next_opens_it_and_a_later_answer_begins_folded_as_well() {
        let mut w = Window::with_start(&CONVERSATION, false);
        assert_eq!(w.shown(), [">> hello there", "▸ Reply line one  / 3 lines", ">> thanks"], "the person's lines are open, the reply is one line");
        w.click(1);
        assert_eq!(w.app.ui.sel, Some((1, 1)), "the first click selects the folded line");
        assert_eq!(w.app.selection_text().as_deref(), Some("Reply line one\nReply line two\nReply line three"), "and what it copies is the answer");
        assert!(w.app.ui.block_fold.folded.is_empty(), "and turns nothing over");
        w.click(1);
        assert_eq!(w.shown(), CONVERSATION, "the second click opens the answer");
        assert_eq!(w.app.ui.block_fold.folded.len(), 1, "the key says: the other way round than it began");
        w.click(2);
        assert_eq!(w.shown().len(), 3, "the opened answer is the selection, so a click on it folds it again");
        assert!(w.app.ui.block_fold.folded.is_empty(), "back as it began: the key is gone");
        for (n, text) in [">> and again", "Second reply one", "Second reply two"].iter().enumerate() {
            w.app.push_line(20 + n as i64, text.to_string());
        }
        w.frame();
        assert_eq!(w.shown().last().map(String::as_str), Some("▸ Second reply one  / 2 lines"), "an answer that comes in later begins folded");
        assert_eq!(w.shown()[3], ">> and again", "and what the person wrote is open");
    }

    #[test]
    fn the_menu_says_the_setting_and_a_press_asks_the_host_and_changes_the_window_only_when_the_host_says_yes() {
        let mut a = app(1.0, false);
        let label = |a: &App| a.menu_entries(4).into_iter().find(|e| e.cmd == Cmd::ToggleFoldAnswers).map(|e| e.label);
        assert_eq!((place_of(Cmd::ToggleFoldAnswers), group_of(Cmd::ToggleFoldAnswers)), (Place::Hide, Some("Settings")), "More > Settings, with the other settings");
        a.ui.block_fold = State::default();
        assert_eq!(label(&a).as_deref(), Some("Start answers folded: off"), "off (expanded) is the default");
        a.toggle_fold_answers();
        assert!(a.ui.block_fold.start_open && a.ui.flash.as_deref() == Some("Could not change the setting."), "no host answered: nothing changed");
        let dir = lico_host::handoff::Scratch::new("foldset");
        let (path, host) = crate::gui::panel::sendto::tests::fake_host(&dir, vec![json!({"ok": 1, "settings": {"fold_answers": true}}), json!({"ok": 1, "settings": {}})]);
        a.socket = path;
        a.ui.block_fold.folded.insert(("s1".into(), 3));
        a.toggle_fold_answers();
        assert!(!a.ui.block_fold.start_open && a.ui.block_fold.folded.is_empty(), "on: answers begin folded, and what was turned over is not");
        assert_eq!(label(&a).as_deref(), Some("Start answers folded: on"));
        assert_eq!(a.ui.flash.as_deref(), Some("The answers of agents and peers begin folded: click one to open it."));
        a.toggle_fold_answers();
        assert!(a.ui.block_fold.start_open);
        assert_eq!(label(&a).as_deref(), Some("Start answers folded: off"));
        assert_eq!(a.ui.flash.as_deref(), Some("Every block of a conversation begins open."));
        assert_eq!(host.join().unwrap(), [json!({"op": "settings.set", "fold_answers": true}), json!({"op": "settings.set", "fold_answers": false})], "from off the next is on, from on the next is off");
    }

    #[test]
    fn the_window_knows_the_setting_from_the_hosts_settings_and_it_is_on_unless_the_host_says_false() {
        let mut a = app(1.0, false);
        a.ui.block_fold = State::default();
        a.sync_settings(&json!({"fold_answers": true}));
        assert!(!a.ui.block_fold.start_open);
        a.sync_settings(&json!({"fold_answers": false}));
        assert!(a.ui.block_fold.start_open);
        a.sync_settings(&json!({"fold_answers": true}));
        a.sync_settings(&json!({}));
        assert!(a.ui.block_fold.start_open, "a host that does not say is off (expanded): the default");
    }

    #[test]
    fn chat_verbosity_defaults_to_chat_hiding_tools_and_toggles_to_detail_left_of_theme() {
        let mut a = app(1.0, false);
        assert!(!a.ui.chat_detail, "chat only is the default");
        let btns = a.toolbar_entries();
        assert_eq!(btns.iter().map(|b| b.id).collect::<Vec<_>>(), ["accounts", "new_session", "new_browser", "new_terminal", "dashboard", "ncue", "dcue", "words", "call_tab", "voice", "fold_answers", "chat_verbosity", "theme"]);
        let fold = &btns[btns.len() - 3];
        let verb = &btns[btns.len() - 2];
        let thm = &btns[btns.len() - 1];
        assert!(fold.at_right && verb.at_right && thm.at_right && verb.icon == Some(crate::gui::ui::icons::Icon::ChatOnly));

        let mut buf = vec![0u32; 1280 * 720];
        assert!(a.compose(&mut buf, 1280, 720, 0).is_some());
        let fold_r = a.ui.toolbar_geom.rect_of("fold_answers").unwrap();
        let verb_r = a.ui.toolbar_geom.rect_of("chat_verbosity").unwrap();
        let theme_r = a.ui.toolbar_geom.rect_of("theme").unwrap();
        assert!(fold_r[2] < verb_r[0] && verb_r[2] < theme_r[0], "fold_answers, chat_verbosity, theme order left to right: {fold_r:?} {verb_r:?} {theme_r:?}");

        a.ui.block_fold.set_start_open(true);
        for (seq, line) in [
            (1, ">> pwd?"),
            (2, "[tool pane] done (type)"),
            (3, "> args: {\"action\":\"type\"}"),
            (4, "> result: {\"ok\":true}"),
            (5, "[waiting for the person]"),
            (6, "Checked."),
        ] {
            a.push_line(seq, line.to_string());
        }
        assert_eq!(a.shown_lines_dump(), [">> pwd?", "Checked."]);
        assert!(a.open_block_lines(0, 6).iter().all(|l| !l.contains("[tool pane]")));

        let dir = lico_host::handoff::Scratch::new("verbosity");
        let (path, host) = crate::gui::panel::sendto::tests::fake_host(&dir, vec![json!({"ok": 1, "settings": {"chat_verbosity": "detail"}}), json!({"ok": 1, "settings": {}})]);
        a.socket = path;
        a.toolbar_click("chat_verbosity");
        assert!(a.ui.chat_detail);
        assert_eq!(a.toolbar_entries()[btns.len() - 2].icon, Some(crate::gui::ui::icons::Icon::ChatDetail));
        let detail_lines = a.shown_lines_dump();
        assert!(detail_lines.iter().any(|l| l.contains("[tool pane] done (type)")));
        assert!(!detail_lines.iter().any(|l| l == "[waiting for the person]"));
        a.toolbar_click("chat_verbosity");
        assert!(!a.ui.chat_detail);
        assert_eq!(a.shown_lines_dump(), [">> pwd?", "Checked."]);
        assert_eq!(host.join().unwrap(), [json!({"op": "settings.set", "chat_verbosity": "detail"}), json!({"op": "settings.set", "chat_verbosity": "chat"})]);
    }

    #[test]
    fn the_bubble_says_that_internal_events_are_shown_and_ends_them_over_both_chat_views_and_with_a_panel_open() {
        use crate::gui::ui::icons::Icon;
        use lico_gui_primitives::lang::{say, scoped, Lang};
        let mut a = app(1.0, false);
        a.ui.block_fold.set_start_open(true);
        for (seq, line) in [(1, ">> pwd?"), (2, "[tool pane] done (type)"), (3, "> result: {\"ok\":true}"), (4, "Checked."), (5, "[turn completed]")] {
            a.push_line(seq, line.to_string());
        }
        for detail in [false, true] {
            a.ui.chat_detail = detail;
            let of = |a: &App| a.toolbar_entries().into_iter().find(|b| b.id == "chat_verbosity").map(|b| (b.label, b.cmd, b.icon, b.active)).unwrap();
            let (button, lines) = (of(&a), a.shown_lines_dump());
            assert!(button.1 == Cmd::ToggleChatVerbosity && button.3 == detail && !lines.iter().any(|l| l == "[turn completed]"));
            for panel in [false, true] {
                a.run_cmd(Cmd::ToggleEvents);
                assert!(a.shown_lines_dump().iter().any(|l| l == "[turn completed]"));
                assert_eq!(of(&a), ("Internal events: shown (click to hide)".to_string(), Cmd::ToggleEvents, Some(Icon::ChatEvents), true));
                let note = a.ui.flash.clone().unwrap();
                if panel {
                    a.panel_open(Step::Accounts);
                }
                a.ui.sel = Some((4, 4)); // the line of the turn's end, which nobody sees afterwards
                a.toolbar_click("chat_verbosity");
                assert!(!a.ui.show_events && a.ui.chat_detail == detail && a.ui.panel.is_some() == panel && a.ui.sel.is_none());
                let end = a.ui.flash.clone().unwrap();
                assert_eq!((of(&a), a.shown_lines_dump()), (button.clone(), lines.clone()), "one press, and the chat view is what it was");
                a.toolbar_click("chat_verbosity");
                assert_eq!(of(&a), button, "the second press of a double click belongs to the first");
                a.panel_close();
                let _korean = scoped(Lang::Korean);
                assert_eq!([say(&note), say("Internal events: shown (click to hide)"), say(&end)], ["오른쪽 위 말풍선을 누르면 내부 기록을 숨깁니다.", "내부 기록: 표시 중 (누르면 숨김)", "내부 기록을 숨겼습니다."]);
            }
        }
        assert!((0..5).flat_map(|menu| a.menu_entries(menu)).filter(|e| e.cmd == Cmd::ToggleEvents).all(|e| e.key.is_empty()), "no key does it");
        a.ui.clicked = Some((std::time::Instant::now() - std::time::Duration::from_secs(1), "chat_verbosity".into()));
        a.toolbar_click("chat_verbosity");
        assert!(!a.ui.chat_detail && a.ui.clicked.is_none(), "a press of its own changes the chat view again");
    }

    #[test]
    fn fold_answers_toolbar_icon_toggles_folded_and_expanded_beside_verbosity() {
        use crate::gui::ui::icons::Icon;
        let mut a = app(1.0, false);
        a.ui.block_fold = State::default();
        assert!(a.ui.block_fold.start_open, "answers begin expanded by default");
        let btn = a.toolbar_entries().into_iter().find(|b| b.id == "fold_answers").unwrap();
        assert_eq!((btn.icon, btn.active, btn.label.as_str()), (Some(Icon::Unfold), false, "Answers: expanded (all open)"));

        for (seq, line) in [(1, ">> q"), (2, "First reply line"), (3, "Second reply line")] {
            a.push_line(seq, line.to_string());
        }
        assert_eq!(a.shown_lines_dump(), [">> q", "First reply line", "Second reply line"]);

        let dir = lico_host::handoff::Scratch::new("foldbar");
        let (path, host) = crate::gui::panel::sendto::tests::fake_host(&dir, vec![json!({"ok": 1, "settings": {"fold_answers": true}}), json!({"ok": 1, "settings": {}})]);
        a.socket = path;
        a.toolbar_click("fold_answers");
        assert!(!a.ui.block_fold.start_open);
        let btn_fold = a.toolbar_entries().into_iter().find(|b| b.id == "fold_answers").unwrap();
        assert_eq!((btn_fold.icon, btn_fold.active, btn_fold.label.as_str()), (Some(Icon::Fold), true, "Answers: folded (click to open)"));
        assert_eq!(a.shown_lines_dump(), [">> q", "▸ First reply line  / 2 lines"]);

        a.toolbar_click("fold_answers");
        assert!(a.ui.block_fold.start_open);
        assert_eq!(a.shown_lines_dump(), [">> q", "First reply line", "Second reply line"]);
        assert_eq!(host.join().unwrap(), [json!({"op": "settings.set", "fold_answers": true}), json!({"op": "settings.set", "fold_answers": false})]);
    }
}

mod times_host {
    use crate::gui::blocks::{gutter_px, stamp_text};
    use crate::gui::controls::Controls;
    use crate::gui::fonts;
    use crate::gui::panel::Step;
    use crate::gui::scroll_oracle::app;
    use crate::gui::times::{GutterArea, GutterPainter, Times};
    use crate::gui::transcript::{ROLE_USER_BG, STYLE_USER};
    use cosmic_text::SwashCache;
    use serde_json::{json, Value};

    #[test]
    fn the_padding_counts_when_the_columns_are_counted() {
        let app = app(1.0, false);
        assert_eq!((app.times_gutter(602, 1.0).0 > 0, app.times_gutter(603, 1.0).0 > 0), (false, true), "70 columns of 8.5 pixels and the 8 of padding: 602 pixels are 69 columns, 603 are 70, the room the shortest form needs");
        assert_eq!((app.times_gutter(1205, 2.0).0 > 0, app.times_gutter(1206, 2.0).0 > 0), (false, true), "at scale 2 the padding and the column are twice as wide");
    }

    /// The first two lines of a session drawn into a window of `main_w` pixels at the right of a list: the state dump of the times.
    fn drawn_json(main_w: usize) -> (usize, Value) {
        let app = app(1.0, false);
        let (gutter, col_px) = app.times_gutter(main_w, 1.0);
        let mut times = Times::seeded("s", 0, 10, &[(0, 1_795_000_000)]);
        let mut fs = fonts::system(false);
        let mut swash = SwashCache::new();
        let mut controls = Controls::default();
        controls.begin(1.0, 14.0);
        let mut buf = vec![7u32; 2400 * 100];
        let hit = [(0.0, 18.0, 0usize, 0u16), (18.0, 36.0, 1, ROLE_USER_BG | STYLE_USER)];
        let mut painter = GutterPainter { controls: &mut controls, fs: &mut fs, swash: &mut swash };
        let area = GutterArea { width: 2400, height: 100, gutter, col_px, top_y: 0, hint_y: 100 };
        times.paint(&mut painter, &mut buf, area, &hit, &|raw| Some(raw as i64), &());
        let left = buf.chunks(2400).flat_map(|row| row.iter().enumerate().filter(|(_, &p)| p != 7).map(|(x, _)| x)).min();
        assert!(left.map_or(true, |x| x >= 2400 - gutter), "no pixel of a time is left of its gutter ({left:?}, gutter {gutter})");
        (gutter, times.json())
    }

    #[test]
    fn the_form_of_the_time_that_is_drawn_follows_the_width_of_the_window() {
        for (main_w, want) in [(2200, Some(("full", 19))), (697, Some(("full", 19))), (696, Some(("short", 14))), (654, Some(("short", 14))), (653, Some(("clock", 8))), (603, Some(("clock", 8))), (602, None)] {
            let (gutter, json) = drawn_json(main_w);
            let rows = json["drawn"].as_array().unwrap();
            match want {
                Some((word, chars)) => {
                    assert!(gutter > 0, "a gutter at {main_w}");
                    assert_eq!(json["form"], word, "the form at {main_w}");
                    assert_eq!(rows.len(), 2, "the first line and the person's line each carry a time at {main_w}");
                    assert!(rows.iter().all(|r| r[2].as_str().map(str::len) == Some(chars)), "every time has the {chars} characters of the {word} form: {rows:?}");
                }
                None => assert_eq!((gutter, json["form"].as_str(), rows.len()), (0, Some("none"), 0), "nothing at {main_w}"),
            }
        }
    }

    #[test]
    fn the_short_and_the_clock_forms_are_the_full_time_without_its_year_and_its_date() {
        let secs = 1_795_000_000;
        let full = stamp_text(secs, lico_util::time::utc_offset(secs as i64));
        for (main_w, from) in [(2200, 0), (696, 5), (603, 11)] {
            let (_, json) = drawn_json(main_w);
            assert_eq!(json["drawn"][0][2].as_str(), Some(&full[from..]), "at {main_w} the time is the full one from character {from}");
        }
    }

    #[test]
    fn the_gutter_is_kept_for_a_wide_session_transcript_only() {
        let wide = app(1.0, false);
        let (px, col) = wide.times_gutter(2200, 1.0);
        assert_eq!((col, px), (wide.char_w(), gutter_px(2200 - 8, wide.char_w())));
        assert!(px >= 21 * 8, "a window wide enough keeps the room");
        assert_eq!(wide.times_gutter(500, 1.0).0, 0, "a window with fewer than 70 columns keeps none");
        assert!(wide.times_gutter(800, 1.0).0 > 0, "93 columns keep the full form (the first rule wanted 101)");
        assert_eq!(wide.times_gutter(2200, 2.0).1, wide.char_w() * 2.0, "the column is as wide as the window draws it");
        let mut empty = app(1.0, false);
        empty.session.clear();
        assert_eq!(empty.times_gutter(2200, 1.0).0, 0, "no session, no transcript: the start lines have no times");
        let mut panel = app(1.0, false);
        panel.panel_open(Step::Label);
        assert_eq!(panel.times_gutter(2200, 1.0).0, 0, "a panel is no transcript");
    }

    #[test]
    fn the_answer_that_was_awaited_draws_the_window_again_and_any_other_does_not() {
        let mut app = app(1.0, false);
        let ask = app.ui.times.next("session-s0", Some((1, 4)), 0).expect("a request goes out");
        let value: Value = serde_json::from_str(&ask).unwrap();
        assert_eq!((app.dirty, value["op"].as_str()), (false, Some("stamps")));
        app.ui_stamps(&json!({"session": "session-s0", "from": 99, "until": 100, "stamps": []}).to_string());
        assert!(!app.dirty, "an answer to another question changes nothing");
        app.ui_stamps(&json!({"session": "session-s0", "from": 1, "until": 4, "stamps": [[1, 1_795_000_000u64]]}).to_string());
        assert!(app.dirty, "the times it brought are shown at the next frame");
    }
}
