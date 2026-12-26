//! The terminal tab without a host (`M23-P03`): what the window does with the host's answers (`terminal.list`, `terminal.open`, `terminal.watch`), what it keeps of them, and what it
//! queues for the shell.

use lico_gui_primitives::icons::Icon;
use serde_json::{json, Value};

use super::keys::{Held, Lico, Logical, NamedKey};
use super::paint::{header, status_row, strip, tab_agent, tab_entries, text_request, to_json};
use super::screen::{Screen, Sel};
use super::view::{self, ScrollDelta, StartContext, TTab, TermHost, TermJob, TermState};

#[derive(Default)]
struct MockHost {
    term: TermState,
    socket: String,
    flash: Option<String>,
    dirty: bool,
    obscured: bool,
    overlay_open: bool,
    preedit: String,
    browser_active: bool,
    copy_ok: bool,
    copied: Vec<String>,
    pastes: Vec<&'static [u8]>,
    calls: Vec<(Value, u64, TermJob)>,
    watches: Vec<(Value, String, u64)>,
    cleared_view: bool,
}

impl MockHost {
    fn new() -> Self {
        Self { copy_ok: true, ..Default::default() }
    }
}

impl TermHost for MockHost {
    fn term(&self) -> &TermState { &self.term }
    fn term_mut(&mut self) -> &mut TermState { &mut self.term }
    fn socket(&self) -> &str { &self.socket }
    fn spawn_call(&mut self, request: Value, timeout_s: u64, job: TermJob) {
        self.calls.push((request, timeout_s, job));
    }
    fn spawn_watch(&mut self, request: Value, tab: String, gen: u64) {
        self.watches.push((request, tab, gen));
    }
    fn copy_text(&mut self, text: String) -> bool {
        if self.copy_ok {
            self.copied.push(text);
        }
        self.copy_ok
    }
    fn start_paste(&mut self, selection: &'static [u8]) {
        self.pastes.push(selection);
    }
    fn set_flash(&mut self, msg: Option<String>) {
        self.flash = msg;
    }
    fn set_dirty(&mut self) {
        self.dirty = true;
    }
    fn obscured(&self) -> bool {
        self.obscured
    }
    fn overlay_open(&self) -> bool {
        self.overlay_open
    }
    fn preedit(&self) -> &str {
        &self.preedit
    }
    fn on_activate(&mut self) {
        self.browser_active = false;
    }
    fn on_drop(&mut self, clear_view: bool) {
        if clear_view {
            self.cleared_view = true;
        }
        self.dirty = true;
    }
    fn with_pane_cue(&self, h: String, _tab_id: &str) -> String {
        h
    }
}

fn listed(rows: &[(&str, &str)]) -> Value {
    json!({"ok": 1, "terminals": rows.iter().map(|(tab, cwd)| json!({"tab": tab, "cwd": cwd, "shell": "/bin/sh", "pid": 7, "title": "", "cols": 80, "rows": 24, "running": true, "exit": null, "started": 1})).collect::<Vec<_>>(), "max_terminals": 8})
}

fn screen(tab: &str, seq: u64, lines: &[&str]) -> Value {
    json!({"ok": 1, "tab": tab, "seq": seq, "cols": 80, "rows": 24, "title": "", "cursor": [0, 0], "modes": {}, "scroll": 0, "top": 0, "total": 24,
           "lines": lines.iter().map(|t| json!([[t, -1, -1, 0]])).collect::<Vec<_>>(), "wrapped": [], "bells": 0, "running": true, "exit": null})
}

fn opened(tab: &str, cwd: &str) -> Value {
    json!({"ok": 1, "tab": tab, "pid": 7, "cwd": cwd, "shell": "/bin/sh", "cols": 80, "rows": 24})
}

/// A host with one terminal shown (`t1`, generation 1: the one a watch has to carry to be taken).
fn shown() -> MockHost {
    let mut a = MockHost::new();
    view::on_async(&mut a, TermJob::Open, opened("t1", "/work/one"));
    a
}

fn watch(a: &mut MockHost, gen: u64, reply: Value) {
    view::on_async(a, TermJob::Watch { tab: "t1".into(), gen }, reply);
}

fn tab(a: &MockHost) -> &TTab {
    &a.term.tabs[0]
}

#[test]
fn the_hosts_list_is_adopted_tab_by_tab_without_showing_any_of_them() {
    let mut a = MockHost::new();
    view::on_async(&mut a, TermJob::List, listed(&[("t1", "/work/one"), ("t2", "/work/two")]));
    assert_eq!(a.term.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2"]);
    assert!(a.term.listed && a.term.active.is_none() && !view::active(&a), "adopting is not showing");
    view::on_async(&mut a, TermJob::List, listed(&[("t1", "/elsewhere"), ("t3", "/work/three")]));
    assert_eq!(a.term.tabs.iter().map(|t| (t.id.as_str(), t.cwd.as_str())).collect::<Vec<_>>(), [("t1", "/work/one"), ("t2", "/work/two"), ("t3", "/work/three")], "a tab already known is not replaced, a new one is added");
    view::on_async(&mut a, TermJob::List, json!({"ok": 0, "error": "host_unreachable"}));
    assert_eq!(a.term.tabs.len(), 3, "a list that fails changes nothing");
}

#[test]
fn an_opened_terminal_is_shown_with_its_header_and_the_row_of_keys() {
    let a = shown();
    assert_eq!(a.term.active.as_deref(), Some("t1"));
    assert!(view::active(&a) && !a.browser_active);
    let h = header(&a).unwrap();
    assert!(h.contains("terminal") && h.contains("/work/one") && h.contains("not fenced"), "{h}");
    assert!(status_row(&a).contains("Ctrl+Shift+C copy") && status_row(&a).contains("Ctrl+Shift+W close") && status_row(&a).chars().count() < 100, "{}", status_row(&a));
    assert!(tab(&a).gen >= 1 && tab(&a).rearm && !tab(&a).watching, "the shown tab is to ask for its screen after the next paint");
    assert_eq!(tab_entries(&a), [("t1".to_string(), "one".to_string(), true)]);
}

#[test]
fn a_refused_open_says_why_in_the_words_of_the_window() {
    let mut a = MockHost::new();
    view::on_async(&mut a, TermJob::Open, json!({"ok": 0, "error": "tab_limit"}));
    assert_eq!(a.flash.as_deref(), Some("eight terminals are open: close one first"));
    assert!(a.term.tabs.is_empty() && !view::active(&a));
    view::on_async(&mut a, TermJob::Open, json!({"ok": 0, "error": "folder_missing"}));
    assert!(a.flash.as_deref().unwrap().contains("that folder is not there any more"), "{:?}", a.flash);
}

#[test]
fn the_screen_of_a_watch_is_kept_when_it_is_of_the_current_generation_and_dropped_when_it_is_not() {
    let mut a = shown();
    let gen = tab(&a).gen;
    watch(&mut a, gen, screen("t1", 5, &["hello", "world"]));
    assert_eq!((tab(&a).seq, tab(&a).ask), (5, 5), "the next watch asks for what comes after 5");
    assert_eq!(&tab(&a).screen.plain_lines()[..2], ["hello", "world"]);
    assert!(tab(&a).rearm, "a live screen is watched again after its paint");
    watch(&mut a, gen + 7, screen("t1", 9, &["stale"]));
    assert_eq!(tab(&a).seq, 5, "the answer of a watch that was replaced is not taken");
    watch(&mut a, gen, json!({"ok": 0, "error": "host_unreachable"}));
    assert_eq!(tab(&a).seq, 5, "a failed watch keeps the last screen");
    watch(&mut a, gen, json!({"ok": 1, "tab": "t1"}));
    assert_eq!(tab(&a).seq, 5, "an answer with no change number is refused");
}

#[test]
fn a_view_scrolled_back_asks_for_no_live_screen_and_typing_brings_it_back() {
    let mut a = shown();
    let gen = tab(&a).gen;
    let mut reply = screen("t1", 6, &["old"]);
    (reply["scroll"], reply["total"], reply["top"]) = (json!(10), json!(100), json!(66));
    watch(&mut a, gen, reply);
    assert_eq!((tab(&a).scroll, tab(&a).screen.top), (10, 66));
    assert!(!tab(&a).rearm, "no live watch while the view is back: it is a still picture");
    assert!(status_row(&a).contains("history: 10 lines up"), "{}", status_row(&a));
    let before = tab(&a).gen;
    assert!(view::commit(&mut a, "x", false), "typing is the shell's");
    assert_eq!(tab(&a).scroll, 0, "typing returns to the live screen");
    assert!(tab(&a).gen > before && tab(&a).rearm && tab(&a).ask == 0, "and asks at once for it, with a generation of its own");
}

#[test]
fn the_wheel_and_the_history_keys_move_by_rows_and_stay_inside_what_the_host_has() {
    let mut a = shown();
    let gen = tab(&a).gen;
    let mut reply = screen("t1", 6, &["x"]);
    (reply["total"], reply["top"]) = (json!(60), json!(36));
    watch(&mut a, gen, reply);
    view::scroll_by(&mut a, 10);
    assert_eq!(tab(&a).scroll, 10);
    assert!(tab(&a).rearm && !tab(&a).watching && tab(&a).ask == 0, "a scroll asks at its own offset, at once");
    view::scroll_by(&mut a, 500);
    assert_eq!(tab(&a).scroll, 36, "no further than the first line the host has (60 lines, 24 on the screen)");
    view::scroll_by(&mut a, -1000);
    assert_eq!(tab(&a).scroll, 0, "and no further than the live screen");
}

#[test]
fn a_tab_the_host_no_longer_has_is_dropped_and_the_view_goes_to_the_next_or_to_the_first_screen() {
    let mut a = shown();
    view::on_async(&mut a, TermJob::Open, opened("t2", "/work/two"));
    assert_eq!(a.term.active.as_deref(), Some("t2"));
    let gen2 = a.term.tabs[1].gen;
    view::on_async(&mut a, TermJob::Watch { tab: "t2".into(), gen: gen2 }, json!({"ok": 0, "error": "unknown_tab"}));
    assert_eq!(a.term.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1"]);
    assert_eq!(a.term.active.as_deref(), Some("t1"), "the other terminal is shown");
    let gen = tab(&a).gen;
    watch(&mut a, gen, json!({"ok": 0, "error": "unknown_tab"}));
    assert!(a.term.tabs.is_empty() && a.term.active.is_none() && !view::active(&a), "the last one gone: the first screen");
}

#[test]
fn what_is_typed_waits_for_the_shell_in_order_and_is_joined_while_one_request_is_out() {
    let mut a = shown();
    assert!(view::commit(&mut a, "\u{d55c}\u{ae00}", false), "a committed Korean text is the shell's");
    assert!(view::commit(&mut a, "ab\ncd\u{7}", false), "control characters are not typed");
    let queued: Vec<(String, Vec<u8>)> = a.term.queue.iter().cloned().collect();
    assert_eq!(queued, [("t1".to_string(), "\u{d55c}\u{ae00}abcd".as_bytes().to_vec())], "one tab's text is joined, in order");
    a.term.queue.clear();
    view::on_async(&mut a, TermJob::Input, json!({"ok": 0, "error": "terminal_ended"}));
    assert!(!a.term.input_inflight && a.term.queue.is_empty());
}

/// The reply of a watch that says the shell has ended with `exit`.
fn ended(a: &mut MockHost, exit: Value) {
    let gen = tab(a).gen;
    let mut reply = screen("t1", 4, &["bye"]);
    (reply["running"], reply["exit"]) = (json!(false), exit);
    watch(a, gen, reply);
}

#[test]
fn a_shell_that_ended_takes_its_tab_with_it_and_says_how_only_when_it_did_not_end_well() {
    let mut a = shown();
    a.flash = Some("kept".into());
    ended(&mut a, json!(0));
    assert!(a.term.tabs.is_empty() && !view::active(&a), "an exit 0 closes the tab by itself");
    assert_eq!(a.flash.as_deref(), Some("kept"), "and says nothing: what was on the line stays");

    let mut b = shown();
    ended(&mut b, json!(3));
    assert!(b.term.tabs.is_empty() && !view::active(&b));
    assert_eq!(b.flash.as_deref(), Some("The terminal's shell ended (exit 3)."), "a failure is told");

    let mut c = shown();
    ended(&mut c, Value::Null);
    assert!(c.term.tabs.is_empty());
    assert_eq!(c.flash.as_deref(), Some("The terminal's shell ended."), "an end by a signal has no code");
}

#[test]
fn the_end_of_one_of_two_shells_leaves_the_other_tab_in_front() {
    let mut a = shown();
    view::on_async(&mut a, TermJob::List, listed(&[("t1", "/w"), ("t2", "/w")]));
    ended(&mut a, json!(0));
    let ids: Vec<&str> = a.term.tabs.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["t2"], "only the tab of the ended shell goes");
}

#[test]
fn a_shell_that_ended_while_no_window_looked_is_not_adopted() {
    let mut a = MockHost::new();
    let mut reply = listed(&[("t1", "/w"), ("t2", "/w")]);
    reply["terminals"][0]["running"] = json!(false);
    view::on_async(&mut a, TermJob::List, reply);
    let ids: Vec<&str> = a.term.tabs.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["t2"], "a running shell is adopted as a tab, an ended one is not");
}

#[test]
fn a_paste_is_wrapped_as_the_program_asked_and_cut_into_pieces_the_host_takes() {
    let mut a = shown();
    let gen = tab(&a).gen;
    let mut reply = screen("t1", 3, &["$"]);
    reply["modes"] = json!({"bracketed_paste": true});
    watch(&mut a, gen, reply);
    assert!(view::paste(&mut a, &Ok("a\nb".into())));
    assert_eq!(a.term.queue.front().map(|(_, b)| b.clone()), Some(b"\x1b[200~a\nb\x1b[201~".to_vec()), "bracketed: the line break is kept inside the brackets");
    a.term.queue.clear();
    let mut plain = shown();
    assert!(view::paste(&mut plain, &Ok("a\nb\x1b[31m".into())));
    assert_eq!(plain.term.queue.front().map(|(_, b)| b.clone()), Some(b"a\rb[31m".to_vec()), "plain: line breaks are returns and no escape reaches the shell");
    let mut big = shown();
    assert!(view::paste(&mut big, &Ok("x".repeat(100_000))));
    let sizes: Vec<usize> = big.term.queue.iter().map(|(_, b)| b.len()).collect();
    assert!(sizes.len() >= 3 && sizes.iter().all(|n| *n <= 64 * 1024) && sizes.iter().sum::<usize>() == 100_000, "{sizes:?}");
    assert!(view::paste(&mut plain, &Err("timeout")), "a paste that failed is still the terminal's");
    assert_eq!(plain.flash.as_deref(), Some("Nothing to paste."));
}

#[test]
fn a_session_a_call_room_or_a_panel_in_front_hides_the_terminal_and_the_keys_are_not_its() {
    let mut a = shown();
    assert!(view::active(&a));
    a.obscured = true;
    assert!(!view::active(&a) && !view::commit(&mut a, "x", false), "an obscuring view is shown: the terminal is not");
    assert!(!view::paste(&mut a, &Ok("x".into())), "and paste is not the terminal's while obscured");
    a.obscured = false;
    assert!(view::active(&a), "(the tab is still there when the obscuring view goes)");
}

#[test]
fn the_state_a_test_reads_says_what_the_window_holds() {
    let mut a = shown();
    let gen = tab(&a).gen;
    watch(&mut a, gen, screen("t1", 2, &["one", "two"]));
    let j = to_json(&a);
    assert_eq!((j["active"].clone(), j["shown"].clone(), j["listed"].clone()), (json!("t1"), json!(true), json!(false)));
    assert_eq!(j["tabs"][0]["id"], "t1");
    assert_eq!((j["tabs"][0]["seq"].clone(), j["tabs"][0]["running"].clone(), j["tabs"][0]["cols"].clone()), (json!(2), json!(true), json!(80)));
    assert_eq!(j["lines"][0], "one");
    assert!(j["header"].as_str().unwrap().contains("terminal"));
}

#[test]
fn another_view_taking_the_window_takes_the_terminal_out_of_it() {
    let mut a = shown();
    a.term.active = None;
    a.browser_active = true;
    assert!(a.browser_active && !view::active(&a), "a browser tab shown: the terminal is not (one page at a time)");
    view::on_async(&mut a, TermJob::List, listed(&[("t1", "/work/one")]));
    let id = a.term.tabs[0].id.clone();
    view::activate(&mut a, &id);
    assert!(view::active(&a) && !a.browser_active, "and the other way round");
}

fn held(ctrl: bool, shift: bool) -> Held {
    Held { ctrl, shift, alt: false, logo: false }
}

fn plain() -> Held {
    held(false, false)
}

fn queued(a: &MockHost) -> Vec<(String, Vec<u8>)> {
    a.term.queue.iter().cloned().collect()
}

/// The shown tab told that its screen holds `total` lines, the one on view starting at `top`, with the program's `modes`.
fn holding(a: &mut MockHost, total: u64, top: u64, modes: Value) {
    let gen = tab(a).gen;
    let mut reply = screen("t1", 5, &["$"]);
    (reply["total"], reply["top"], reply["modes"]) = (json!(total), json!(top), modes);
    watch(a, gen, reply);
}

/// Where the grid is painted: 80 x 24 cells of 10 x 20 pixels from the corner.
fn grid_at(a: &mut MockHost) {
    a.term.rect = [0, 0, 800, 480];
    a.term.cell = (10.0, 20.0);
    a.term.grid = (80, 24);
}

#[test]
fn a_key_is_the_shells_unless_a_menu_or_a_composition_has_it() {
    let mut a = shown();
    assert!(view::handle_key(&mut a, Logical::Char("l"), Some("l"), plain(), false));
    assert_eq!(queued(&a), [("t1".to_string(), b"l".to_vec())]);
    a.term.queue.clear();
    a.preedit = "\u{d55c}".into();
    assert!(view::handle_key(&mut a, Logical::Char("x"), Some("x"), plain(), false), "a composition owns the keys: they are taken");
    assert!(a.term.queue.is_empty(), "and none of them reaches the shell");
    a.preedit.clear();
    a.overlay_open = true;
    assert!(!view::handle_key(&mut a, Logical::Char("x"), Some("x"), plain(), false), "an open dropdown has the keys first");
    assert!(a.term.queue.is_empty());
    a.overlay_open = false;
    assert!(!view::handle_key(&mut a, Logical::Char("x"), Some("x"), Held { logo: true, ..plain() }, false), "the logo key goes on to the window");
    assert!(a.term.queue.is_empty());
}

#[test]
fn the_keys_that_are_licos_act_once_the_history_keys_repeat_and_a_page_is_a_screen_less_a_row() {
    let mut a = shown();
    holding(&mut a, 200, 176, json!({}));
    let pgup = Logical::Named(NamedKey::PageUp);
    assert!(view::handle_key(&mut a, pgup, None, held(false, true), false));
    assert_eq!(tab(&a).scroll, 23, "a page back is the 24 rows of the screen less one, so that a line of what was read stays");
    assert!(view::handle_key(&mut a, pgup, None, held(false, true), true), "held down it goes on");
    assert_eq!(tab(&a).scroll, 46);
    assert!(view::handle_key(&mut a, Logical::Char("w"), Some("W"), held(true, true), true), "the key is Lico's even when it repeats");
    assert_eq!(a.term.tabs.len(), 1, "but a held Ctrl+Shift+W closes nothing");
    assert!(view::handle_key(&mut a, Logical::Char("w"), Some("W"), held(true, true), false));
    assert!(a.term.tabs.is_empty(), "pressed once it closes the tab");
}

#[test]
fn what_waits_for_another_tab_is_not_joined_and_an_error_of_a_dead_tab_empties_the_wait() {
    let mut a = shown();
    a.term.queue.push_back(("t0".into(), b"a".to_vec()));
    a.term.input_inflight = true;
    assert!(view::commit(&mut a, "b", false));
    assert_eq!(queued(&a), [("t0".to_string(), b"a".to_vec()), ("t1".to_string(), b"b".to_vec())], "text for one tab is never put on the end of another's");
    view::on_async(&mut a, TermJob::Input, json!({"ok": 0, "error": "terminal_ended"}));
    assert!(a.term.queue.is_empty() && !a.term.input_inflight, "a shell that ended takes nothing more: the wait is emptied");
    a.term.queue.push_back(("t1".into(), b"c".to_vec()));
    a.term.input_inflight = true;
    view::on_async(&mut a, TermJob::Input, json!({"ok": 0, "error": "host_unreachable"}));
    assert_eq!(queued(&a), [("t1".to_string(), b"c".to_vec())], "another error keeps what the person typed");
}

#[test]
fn copy_with_nothing_selected_says_so_and_a_point_is_nothing() {
    let mut a = shown();
    view::lico(&mut a, Lico::Copy, "t1");
    assert_eq!(a.flash.as_deref(), Some("Nothing selected: drag over the text first."));
    a.flash = None;
    a.term.sel = Some(Sel { anchor: (3, 2), focus: (3, 2) });
    view::lico(&mut a, Lico::Copy, "t1");
    assert_eq!(a.flash.as_deref(), Some("Nothing selected: drag over the text first."), "a click is a point, not a selection");
}

#[test]
fn a_selection_is_kept_by_absolute_lines_follows_the_drag_and_a_click_that_did_not_move_selects_nothing() {
    let mut a = shown();
    holding(&mut a, 74, 50, json!({}));
    grid_at(&mut a);
    assert!(view::mouse_button(&mut a, (25.0, 45.0), true));
    let sel = a.term.sel.unwrap();
    assert_eq!((sel.anchor, sel.focus), ((52, 2), (52, 2)), "the line is the screen's first line (50) and the row: it stays on its text when the screen scrolls");
    view::drag(&mut a, (95.0, 85.0));
    assert_eq!(a.term.sel.unwrap().focus, (54, 9), "the far end follows the pointer");
    assert!(view::mouse_button(&mut a, (95.0, 85.0), false) && a.term.sel.is_some() && !a.term.dragging, "a drag stays selected when the button is let go");
    assert!(view::mouse_button(&mut a, (25.0, 45.0), true) && view::mouse_button(&mut a, (25.0, 45.0), false));
    assert!(a.term.sel.is_none(), "a click that did not move selects nothing");
    assert!(!view::mouse_button(&mut a, (900.0, 45.0), true), "a press outside the grid is not the terminal's");
}

#[test]
fn the_wheel_moves_the_history_three_lines_a_step_and_on_the_alternate_screen_it_is_the_arrow_keys() {
    let mut a = shown();
    holding(&mut a, 100, 76, json!({}));
    grid_at(&mut a);
    assert!(view::wheel(&mut a, (25.0, 45.0), ScrollDelta::LineDelta(1.0)));
    assert_eq!(tab(&a).scroll, 3, "a step of the wheel is three lines back");
    assert!(!view::wheel(&mut a, (900.0, 45.0), ScrollDelta::LineDelta(1.0)), "outside the grid the wheel is not the terminal's");

    let mut b = shown();
    holding(&mut b, 24, 0, json!({"alt_screen": true}));
    grid_at(&mut b);
    assert!(view::wheel(&mut b, (25.0, 45.0), ScrollDelta::LineDelta(1.0)));
    assert_eq!(queued(&b), [("t1".to_string(), b"\x1b[A\x1b[A\x1b[A".to_vec())], "a pager or an editor gets the arrow keys: up for a step up");
    b.term.queue.clear();
    assert!(view::wheel(&mut b, (25.0, 45.0), ScrollDelta::LineDelta(-1.0)));
    assert_eq!(queued(&b), [("t1".to_string(), b"\x1b[B\x1b[B\x1b[B".to_vec())], "and down for a step down");
    assert_eq!(b.term.tabs[0].scroll, 0, "the history did not move");
}

#[test]
fn a_program_that_asked_for_the_mouse_gets_the_wheel_itself_and_not_the_arrow_keys() {
    for alt in [true, false] {
        let mut a = shown();
        holding(&mut a, 24, 0, json!({"alt_screen": alt, "mouse": "any", "mouse_sgr": true}));
        grid_at(&mut a);
        assert!(view::wheel(&mut a, (25.0, 45.0), ScrollDelta::LineDelta(2.0)));
        let sent = String::from_utf8(queued(&a)[0].1.clone()).unwrap();
        assert_eq!((sent.matches("\x1b[<64;").count(), sent.matches('\x1b').count()), (2, 2), "one report a step: {sent:?}");
        a.term.queue.clear();
        assert!(view::wheel(&mut a, (25.0, 45.0), ScrollDelta::LineDelta(-1.0)));
        assert!(queued(&a)[0].1.starts_with(b"\x1b[<65;"));
    }
    let mut c = shown();
    holding(&mut c, 24, 0, json!({"alt_screen": true, "mouse": "any", "mouse_sgr": true}));
    c.term.tabs[0].screen.agent = Some("codex");
    grid_at(&mut c);
    assert!(view::wheel(&mut c, (25.0, 45.0), ScrollDelta::LineDelta(1.0)));
    assert_eq!(String::from_utf8(queued(&c)[0].1.clone()).unwrap().matches("\x1b[<64;").count(), 3, "Codex moves a line for each report: a step is three lines there too");
    let mut b = shown();
    holding(&mut b, 100, 40, json!({"mouse": "press", "mouse_sgr": true}));
    b.term.tabs[0].scroll = 36;
    grid_at(&mut b);
    assert!(view::wheel(&mut b, (25.0, 45.0), ScrollDelta::LineDelta(-1.0)));
    assert!(queued(&b).is_empty(), "while the person looks back in the history the wheel moves there");
}

#[test]
fn a_terminal_starts_in_the_folder_on_the_left_else_the_sessions_else_the_last_one_kept_else_at_home() {
    let (here, elsewhere) = (std::env::temp_dir(), std::env::current_dir().unwrap());
    let (here, elsewhere) = (here.to_str().unwrap().to_string(), elsewhere.to_str().unwrap().to_string());
    let mut ctx = StartContext::default();
    assert_eq!(view::start_dir(&ctx), None, "no session and no folder: the host's home");
    ctx.saved_cwd = &elsewhere;
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(elsewhere.as_str()), "no session and Directories shows none: the last folder kept");
    ctx.saved_cwd = "/no/such/folder/here";
    assert_eq!(view::start_dir(&ctx), None, "a folder this machine has not: the home");
    ctx.saved_cwd = &elsewhere;
    ctx.session_cwd = Some(&here);
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(here.as_str()), "a session in front and Directories shows none: the session's own folder");
    ctx.session_cwd = Some("");
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(elsewhere.as_str()), "a session with no folder: the last folder kept");
    ctx.session_cwd = Some(&here);
    ctx.session_ssh = Some("box");
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(elsewhere.as_str()), "a session on an ssh host has a folder of another machine: not used");
}

#[test]
fn the_folder_directories_shows_is_the_start_folder_and_it_wins_over_the_last_one_kept_and_over_the_session_in_front() {
    let (shown_dir, kept) = (std::env::temp_dir(), std::env::current_dir().unwrap());
    let (shown_dir, kept) = (shown_dir.to_str().unwrap().to_string(), kept.to_str().unwrap().to_string());
    assert_ne!(shown_dir, kept, "the two folders of this test differ");
    let mut ctx = StartContext { sidebar_cwd: &shown_dir, ..Default::default() };
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(shown_dir.as_str()), "nothing kept, nothing in front: the folder Directories shows, not the home");
    ctx.saved_cwd = &kept;
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(shown_dir.as_str()), "the folder the person moved to, not the one kept from before");
    ctx.sidebar_cwd = "/no/such/folder/here";
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(kept.as_str()), "a shown folder this machine has not: the last one kept");
    ctx.sidebar_cwd = &shown_dir;
    ctx.sidebar_ssh = Some("box");
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(kept.as_str()), "Directories on an ssh host shows a folder of another machine: not used");
    ctx.sidebar_ssh = None;
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(shown_dir.as_str()), "the Home scope still lists a folder: the one on the left counts");
    ctx.sidebar_cwd = "";
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(kept.as_str()), "the Home scope with nothing listed: the last one kept");
    ctx.sidebar_cwd = &shown_dir;
    ctx.sidebar_unreachable = true;
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(kept.as_str()), "a listing that failed is not a folder to start in");
    ctx.sidebar_unreachable = false;
    ctx.session_cwd = Some(&kept);
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(shown_dir.as_str()), "the folder on the left decides, also with a session in front");
    ctx.sidebar_cwd = "";
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(kept.as_str()), "the Home scope with nothing listed: the session in front's");
    ctx.sidebar_cwd = &shown_dir;
    ctx.sidebar_ssh = Some("box");
    assert_eq!(view::start_dir(&ctx).as_deref(), Some(kept.as_str()), "the left is on another machine: the session in front's");
}

#[test]
fn the_text_of_a_selection_is_asked_for_from_its_first_end_to_its_last_whichever_way_it_was_dragged() {
    let left_to_right = Sel { anchor: (52, 2), focus: (54, 9) };
    let right_to_left = Sel { anchor: (54, 9), focus: (52, 2) };
    let want = json!({"op": "terminal.text", "tab": "t1", "from": [52, 2], "to": [54, 9]});
    assert_eq!(text_request("t1", left_to_right), want);
    assert_eq!(text_request("t1", right_to_left), want, "a drag from the right to the left asks for the same text");
    let same_line = Sel { anchor: (7, 12), focus: (7, 3) };
    assert_eq!(text_request("t2", same_line), json!({"op": "terminal.text", "tab": "t2", "from": [7, 3], "to": [7, 12]}), "on one line the columns are ordered too");
}

// ---------------------------------------------------------------------------------------------------------------------------------- the agent in the foreground (M23-P04a)

#[test]
fn a_screen_names_its_agent_only_when_it_is_one_of_the_three_the_host_names() {
    let with = |agent: Value| {
        let mut v = screen("t1", 1, &["x"]);
        v["agent"] = agent;
        Screen::parse(&v).unwrap().agent
    };
    assert_eq!([with(json!("claude")), with(json!("codex")), with(json!("agy"))], [Some("claude"), Some("codex"), Some("agy")]);
    for other in [json!("vim"), json!("Claude"), json!(""), json!(7), json!(null), json!(["agy"])] {
        assert_eq!(with(other.clone()), None, "{other}");
    }
    assert_eq!(Screen::parse(&screen("t1", 1, &["x"])).unwrap().agent, None, "an answer with no word says none");
}

#[test]
fn a_tab_has_the_agent_the_list_and_then_the_latest_watch_told_and_a_plain_tab_keeps_its_caption() {
    let mut a = MockHost::new();
    let mut rows = listed(&[("t1", "/work/one"), ("t2", "/work/two")]);
    rows["terminals"][0]["agent"] = json!("agy");
    rows["terminals"][1]["agent"] = json!("vim");
    view::on_async(&mut a, TermJob::List, rows);
    assert_eq!([tab_agent(&a.term, "t1"), tab_agent(&a.term, "t2"), tab_agent(&a.term, "t9")], [Some("agy"), None, None], "the list's word, only one of the three, and an unknown tab has none");
    view::activate(&mut a, "t1");
    let gen = tab(&a).gen;
    let mut claude = screen("t1", 2, &["x"]);
    claude["agent"] = json!("claude");
    watch(&mut a, gen, claude);
    assert_eq!(tab_agent(&a.term, "t1"), Some("claude"));
    assert_eq!(strip(&a)[..2], [("t1".to_string(), "one".to_string(), true, Icon::Claude), ("t2".to_string(), "two".to_string(), false, Icon::Terminal)], "the picture of the agent in the first, of a terminal in the second: no text says terminal (M29-P22)");
    watch(&mut a, gen, screen("t1", 3, &["x"]));
    assert_eq!(tab_agent(&a.term, "t1"), None, "the program ended");
    assert_eq!(tab_entries(&a)[0].1, "one");
    assert_eq!(strip(&a)[0], ("t1".to_string(), "one".to_string(), true, Icon::Terminal), "a plain terminal has the picture of a terminal again");
    assert_eq!(to_json(&a)["tabs"][0]["picture"], "terminal", "and the state says the picture by its name");
}

#[test]
fn terminal_start_target_follows_remote_ssh_sidebar_or_selected_non_local_session() {
    let ctx1 = StartContext { sidebar_ssh: Some("box"), sidebar_cwd: "/remote/work", ..Default::default() };
    assert_eq!(view::start_target(&ctx1), (Some("box".into()), Some("/remote/work".into())));

    let ctx2 = StartContext { sidebar_ssh: Some("box"), sidebar_unreachable: true, sidebar_cwd: "/remote/work", session_ssh: Some("box2"), session_provider: Some("claude"), session_cwd: Some("/remote/c"), ..Default::default() };
    assert_eq!(view::start_target(&ctx2), (Some("box2".into()), Some("/remote/c".into())));

    let ctx3 = StartContext { session_ssh: Some("box2"), session_provider: Some("local"), saved_cwd: "/no/such/folder/here", ..Default::default() };
    assert_eq!(view::start_target(&ctx3), (None, view::start_dir(&ctx3)));
}
