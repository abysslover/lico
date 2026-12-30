//! `M25-P19b`: the window's side of continuing a conversation in another program: what the menu offers and says, the screen of two pictures and its keys, the request it sends, the words of the
//! strip, and what a refusal says. (The host's side is in `ipc/continued_tests.rs` and `tests/stage/tests/all/talks/goes_on`, the whole way through the window in `continue_window.rs` there; the host here
//! is a few lines that answer.)

use serde_json::json;
use winit::keyboard::{Key, NamedKey};

use super::super::controls::Action;
use super::super::menu::Cmd;
use super::super::panel::sendto::tests::fake_host;
use super::super::scroll_oracle::app;
use super::super::ui::Row;
use super::*;
use lico_host::handoff::Scratch;

fn row(id: &str, provider: &str, state: &str) -> Row {
    Row { session: id.into(), name: format!("name-{id}"), provider: provider.into(), state: state.into(), generation: 1, ..Default::default() }
}

/// `session-s0` (Claude) is open; `session-s1` is a terminal and `session-s2` an agy session.
fn three() -> App {
    let mut a = app(1.0, false);
    a.ui.rows = vec![row("session-s0", "claude", "running"), row("session-s1", "terminal", "running"), row("session-s2", "agy", "running")];
    a.ui.numbered = ["session-s0", "session-s1", "session-s2"].map(String::from).to_vec();
    a.session = "session-s0".into();
    a
}

fn made(new: &str, verdict: Option<bool>, at: u64) -> Made {
    Made { new: new.into(), from: "session-s0".into(), kind: "codex", at, verdict, outside: false }
}

fn tile_providers(a: &App) -> Vec<&'static str> {
    a.continue_tile_set().unwrap_or_default().into_iter().map(|t| t.0).collect()
}

#[test]
fn the_other_two_programs_are_offered_in_the_order_of_the_new_session_pictures() {
    assert_eq!(others("claude"), ["agy", "codex"]);
    assert_eq!(others("agy"), ["claude", "codex"]);
    assert_eq!(others("codex"), ["claude", "agy"]);
    assert_eq!(others("terminal"), ["claude", "agy", "codex"], "a program that is none of the three is no source: the host refuses it, the pictures do not pretend");
}

#[test]
fn only_a_claude_codex_or_agy_session_can_be_continued_and_the_reason_is_the_one_the_owner_confirmed() {
    for provider in ["claude", "codex", "agy"] {
        assert_eq!(reason_of(provider), None, "{provider}");
    }
    for provider in ["terminal", "local", "browser", ""] {
        assert_eq!(reason_of(provider), Some("only a Claude, Codex or agy session can be continued"), "{provider}");
    }
    assert_eq!(NOTHING, "this session has nothing recorded yet");
    let mut a = three();
    assert_eq!(a.continue_reason(), None);
    a.session = "session-s1".into();
    assert_eq!(a.continue_reason(), Some(ONLY), "a terminal");
    a.ui.rows.clear();
    assert_eq!(a.continue_reason(), Some("no session is open"));
    assert_eq!(a.continue_reason_for("session-gone"), Some(NOTHING), "a session the window does not list has nothing of Lico's recorded");
}

#[test]
fn the_strip_says_reading_until_the_host_has_written_its_line_then_continued_or_not_read_and_gives_up_when_the_host_has() {
    assert_eq!(sentence(&made("n", None, 100), 100), Some("Reading..."));
    assert_eq!(sentence(&made("n", None, 100), 100 + WAIT_SECONDS - 1), Some("Reading..."));
    assert_eq!(sentence(&made("n", None, 100), 100 + WAIT_SECONDS), None, "the host waited that long and wrote nothing: nothing is made up");
    assert_eq!(sentence(&made("n", Some(true), 100), 100 + WAIT_SECONDS * 5), Some("Continued"));
    assert_eq!(sentence(&made("n", Some(false), 100), 100), Some("Not read"));
}

#[test]
fn the_host_s_verdict_line_sets_the_words_of_the_open_continuation_and_of_nothing_else() {
    let mut a = three();
    a.session = "session-s9".into();
    a.ui.continued = vec![made("session-s9", None, 0), made("session-s8", None, 0)];
    a.continue_note("[turn started]");
    a.continue_note("[agent] [continued yes]");
    a.continue_note("[continued yes] and more");
    assert_eq!(a.ui.continued.iter().map(|m| m.verdict).collect::<Vec<_>>(), [None, None], "only the host's own line, whole");
    a.continue_note("[continued no]");
    assert_eq!(a.ui.continued.iter().map(|m| m.verdict).collect::<Vec<_>>(), [Some(false), None], "the open session's, not the other continuation's");
    a.continue_note("[continued yes]");
    assert_eq!(a.ui.continued[0].verdict, Some(true));
    a.session = "session-s5".into();
    a.continue_note("[continued no]");
    assert_eq!(a.ui.continued[0].verdict, Some(true), "a session that is no continuation of this window has nothing to say");
}

#[test]
fn the_screen_opens_with_the_two_other_pictures_the_keys_move_and_escape_closes_it() {
    let mut a = three();
    a.continue_ask();
    assert_eq!(a.ui.panel.as_ref().map(|p| p.step), Some(Step::Continue));
    assert_eq!(tile_providers(&a), ["agy", "codex"]);
    assert_eq!(a.continue_tile_set().unwrap().iter().map(|t| t.1).collect::<Vec<_>>(), [true, false], "the keys start on the first");
    let (title, lines) = a.continue_view(a.ui.panel.as_ref().unwrap());
    assert_eq!(title, "Continue in");
    assert_eq!(lines.len(), TILE_LINES + 2);
    assert_eq!(lines[TILE_LINES], "agy", "the name of the picture the keys are on");
    a.ui.panel.as_mut().unwrap().cont.as_mut().unwrap().focus = 1;
    assert_eq!(a.continue_view(a.ui.panel.as_ref().unwrap()).1[TILE_LINES], "Codex");
    assert_eq!(a.wizard_tiles().map(|t| t.iter().map(|t| (t.provider, t.focused)).collect::<Vec<_>>()), Some(vec![("agy", false), ("codex", true)]), "the wizard's painter draws these pictures");
    assert_eq!(a.wizard_tile_lines(), TILE_LINES, "and keeps the room for them");
}

#[test]
fn a_session_that_cannot_be_continued_opens_no_screen_and_the_bottom_line_says_why() {
    let mut a = three();
    a.session = "session-s1".into();
    a.continue_ask();
    assert!(a.ui.panel.is_none());
    assert_eq!(a.ui.flash.as_deref(), Some("Continue in: only a Claude, Codex or agy session can be continued"));
    a.continue_open("session-gone");
    assert_eq!(a.ui.flash.as_deref(), Some("Continue in: this session has nothing recorded yet"));
}

#[test]
fn a_picture_sends_the_request_with_the_old_session_and_the_program_and_the_new_session_is_remembered_and_shown() {
    let dir = Scratch::new("continue-go");
    let (path, host) = fake_host(&dir, vec![json!({"ok": 1, "session": "session-s7", "generation": 1, "from": "session-s0", "kind": "codex", "path": "/work/f.txt", "records": 4, "left_out": 0, "pending": true, "again": false})]);
    let mut a = three();
    a.socket = path;
    a.continue_ask();
    assert!(a.continue_touch(1), "the second picture is Codex");
    assert_eq!(host.join().unwrap(), [json!({"op": "session.continue", "session": "session-s0", "kind": "codex"})]);
    assert!(a.ui.panel.is_none(), "the screen is closed");
    assert_eq!(a.ui.continued, [Made { new: "session-s7".into(), from: "session-s0".into(), kind: "codex", at: a.ui.continued[0].at, verdict: None, outside: false }]);
    assert_eq!(a.pending_show, Some(("session-s7".to_string(), None)), "the new session is the one shown (a window that is not up yet remembers it)");
    a.session = "session-s7".into();
    a.ui.rows.push(row("session-s7", "codex", "running"));
    assert_eq!(a.continue_words().as_deref(), Some("Reading..."));
}

#[test]
fn a_touch_when_the_screen_is_not_open_is_not_this_screen_s() {
    let mut a = three();
    assert!(!a.continue_touch(0));
    assert!(a.ui.continued.is_empty());
}

#[test]
fn a_refusal_of_the_host_is_said_in_the_bottom_lines_words_and_makes_nothing() {
    let dir = Scratch::new("continue-no");
    let (path, host) = fake_host(&dir, vec![json!({"ok": 0, "error": "no_conversation_yet"})]);
    let mut a = three();
    a.socket = path;
    a.continue_ask();
    a.continue_touch(0);
    assert_eq!(host.join().unwrap().len(), 1);
    assert_eq!(a.ui.flash.as_deref(), Some("Continue in: this session has nothing recorded yet"));
    assert!(a.ui.continued.is_empty() && a.ui.panel.is_none() && a.session == "session-s0", "nothing was made and the open session is as it was");
    for (code, words) in [("option_unavailable", ONLY), ("busy", "the host is busy with other continuations; try again"), ("host_unreachable", "the host did not answer in time"), ("odd", "something went wrong (odd)")] {
        assert_eq!(refusal(code), words, "{code}");
    }
}

#[test]
fn send_again_is_offered_only_for_a_continuation_that_was_not_read_and_sends_the_same_to_the_same_session() {
    let mut a = three();
    a.session = "session-s7".into();
    a.ui.rows.push(row("session-s7", "codex", "running"));
    assert_eq!(a.again_reason(), Some(NOT_READ), "not a continuation");
    a.ui.continued = vec![made("session-s7", None, 0)];
    assert_eq!(a.again_reason(), Some(NOT_READ), "still reading");
    a.ui.continued[0].verdict = Some(true);
    assert_eq!(a.again_reason(), Some(NOT_READ), "it was read");
    a.ui.continued[0].verdict = Some(false);
    assert_eq!(a.again_reason(), None);
    assert!(a.menu_entries(1).iter().any(|e| e.cmd == Cmd::SendAgain && e.label == "Send again" && e.reason.is_none()));
    let dir = Scratch::new("continue-again");
    let (path, host) = fake_host(&dir, vec![json!({"ok": 1, "session": "session-s7", "generation": 1, "from": "session-s0", "kind": "codex", "path": "/work/g.txt", "records": 4, "left_out": 0, "pending": true, "again": true})]);
    a.socket = path;
    a.continue_again();
    assert_eq!(host.join().unwrap(), [json!({"op": "session.continue", "session": "session-s0", "kind": "codex", "again": "session-s7"})]);
    assert_eq!(a.ui.continued.len(), 1, "the same continuation, not a second");
    assert_eq!(a.ui.continued[0].verdict, None, "and it waits for the host's new line");
    assert_eq!(a.continue_words().as_deref(), Some("Reading..."));
}

#[test]
fn the_session_menu_has_continue_in_and_send_again_with_the_reasons_when_they_cannot_act() {
    let mut a = three();
    let line = |a: &App, cmd: Cmd| a.menu_entries(1).into_iter().find(|e| e.cmd == cmd).map(|e| (e.label, e.reason));
    assert_eq!(line(&a, Cmd::ContinueIn), Some(("Continue in...".to_string(), None)));
    assert_eq!(line(&a, Cmd::SendAgain), Some(("Send again".to_string(), Some(NOT_READ))));
    a.session = "session-s1".into();
    assert_eq!(line(&a, Cmd::ContinueIn).and_then(|l| l.1), Some(ONLY));
}

#[test]
fn a_right_click_on_a_chats_card_of_an_agent_opens_a_menu_whose_first_line_opens_the_screen_for_its_session() {
    let mut a = three();
    a.session = "session-s1".into(); // a terminal is open: the chat's own menu has no say here
    let entry = |provider: &str, open: Option<&str>| crate::gui::sidebar_chats::ChatEntry {
        provider: provider.into(), provider_session: "c1".into(), account: None, account_label: None, ssh_host: None, cwd: None, global: false, title: "t".into(), updated_at: 1,
        open_session: open.map(String::from), open_state: None, running_elsewhere: false, subagents: 0, deleted: false, archived: false,
    };
    a.ui.sidebar.chats.items = vec![entry("claude", Some("session-s0")), entry("browser", None), entry("codex", None)];
    for i in 0..3 {
        a.ui.controls.target([10.0, 10.0 + 60.0 * i as f32, 200.0, 60.0 + 60.0 * i as f32], Action::SidebarChatEntry(a.ui.sidebar.chats.items[i].key()));
    }
    let right_at = |a: &mut App, y: f64| {
        a.ui.mouse = (50.0, y);
        a.chatmenu_button(winit::event::ElementState::Pressed, winit::event::MouseButton::Right)
    };
    assert!(right_at(&mut a, 30.0));
    let menu = a.ui.chatmenu.as_ref().expect("the menu");
    assert_eq!(menu.items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["Continue in...", "Archive (ends its program)"], "its program runs: the line says what archiving does to it");
    a.chatmenu_run(0);
    assert_eq!(a.ui.panel.as_ref().and_then(|p| p.cont.as_ref()).map(|c| (c.from.as_str(), c.provider.as_str())), Some(("session-s0", "claude")));
    a.panel_close();
    assert!(!right_at(&mut a, 90.0) && a.ui.chatmenu.is_none(), "a remembered page is no conversation");
    assert!(right_at(&mut a, 150.0), "a conversation that is not open in Lico still has the menu");
    a.chatmenu_run(0);
    let screen = a.ui.panel.as_ref().and_then(|p| p.cont.as_ref()).expect("the screen opens for a conversation that began outside Lico");
    assert_eq!((screen.from.as_str(), screen.provider.as_str()), ("c1", "codex"));
    assert_eq!(screen.outside, Some(Outside { program: "codex".into(), id: "c1".into(), account: None }));
    assert_eq!(tile_providers(&a), ["claude", "agy"], "the other two programs");
}

#[test]
fn a_conversation_of_a_card_is_sent_by_program_number_and_account_and_the_new_session_cannot_be_sent_again() {
    let dir = Scratch::new("continue-outside");
    let (path, host) = fake_host(&dir, vec![json!({"ok": 1, "session": "session-s7", "generation": 1, "from": "c1", "kind": "claude", "path": "/work/f.txt", "records": 4, "left_out": 0, "pending": true, "again": false, "outside": true})]);
    let mut a = three();
    a.socket = path;
    a.continue_open_outside(Ok(Outside { program: "codex".into(), id: "c1".into(), account: Some("native-codex".into()) }));
    assert!(a.continue_touch(0), "the first picture is Claude");
    assert_eq!(host.join().unwrap(), [json!({"op": "session.continue", "conversation": {"program": "codex", "id": "c1", "account": "native-codex"}, "kind": "claude"})]);
    assert_eq!(a.ui.continued.iter().map(|m| (m.new.as_str(), m.from.as_str(), m.kind, m.outside)).collect::<Vec<_>>(), [("session-s7", "c1", "claude", true)]);
    a.session = "session-s7".into();
    a.ui.rows.push(row("session-s7", "claude", "running"));
    a.ui.continued[0].verdict = Some(false);
    assert_eq!(a.continue_words().as_deref(), Some("Not read"));
    assert_eq!(a.again_reason(), Some(OUTSIDE_AGAIN), "no session of Lico stands behind it: the card is the way to ask again");
    a.continue_again();
    assert_eq!(a.ui.flash.as_deref(), Some("Send again: a conversation from outside Lico is continued again from its card"));
}

#[test]
fn a_conversation_that_cannot_be_read_here_opens_no_screen_and_the_bottom_line_says_why() {
    let mut a = three();
    a.continue_open_outside(Err(ELSEWHERE));
    assert!(a.ui.panel.is_none());
    assert_eq!(a.ui.flash.as_deref(), Some("Continue in: a conversation on another machine cannot be read here"));
    for (code, words) in [
        ("record_not_found", "the record of this conversation is gone"),
        ("record_ambiguous", "more than one record has this number"),
        ("record_unreadable", "the record of this conversation cannot be read"),
        ("too_large", "the record of this conversation is too large to read"),
        ("unknown_record_version", "this conversation was written by a version of the program that Lico has not been tried with"),
        ("record_compressed", "the record of this conversation is compressed in a way Lico does not decode"),
        ("unknown_account", "the account of this conversation is gone"),
    ] {
        assert_eq!(refusal(code), words, "{code}");
    }
}

#[test]
fn a_card_on_another_machine_or_with_a_gone_record_has_the_menu_and_says_why_it_cannot_go_on() {
    let mut a = three();
    a.session = "session-s1".into();
    let entry = |ssh: Option<&str>, deleted: bool| crate::gui::sidebar_chats::ChatEntry {
        provider: "claude".into(), provider_session: "c1".into(), account: Some("a1".into()), account_label: None, ssh_host: ssh.map(String::from), cwd: None, global: false, title: "t".into(), updated_at: 1,
        open_session: None, open_state: None, running_elsewhere: false, subagents: 0, deleted, archived: false,
    };
    a.ui.sidebar.chats.items = vec![entry(Some("gpu-box"), false), entry(None, true), entry(None, false)];
    for i in 0..3 {
        a.ui.controls.target([10.0, 10.0 + 60.0 * i as f32, 200.0, 60.0 + 60.0 * i as f32], Action::SidebarChatEntry(a.ui.sidebar.chats.items[i].key()));
    }
    for (y, words) in [(30.0, Some("Continue in: a conversation on another machine cannot be read here")), (90.0, Some("Continue in: the record of this conversation is gone")), (150.0, None)] {
        a.ui.mouse = (50.0, y);
        assert!(a.chatmenu_button(winit::event::ElementState::Pressed, winit::event::MouseButton::Right));
        a.chatmenu_run(0);
        assert_eq!(a.ui.flash.take().as_deref(), words, "y={y}");
        assert_eq!(a.ui.panel.is_some(), words.is_none());
        a.panel_close();
    }
}

#[test]
fn the_keys_of_the_screen_move_stop_at_the_ends_pick_and_a_held_key_or_a_digit_with_no_picture_picks_nothing() {
    let named = Key::Named;
    let ch = |s: &str| Key::Character(s.into());
    assert_eq!(press_of(&named(NamedKey::ArrowRight), false, 0, 2), Press::Move(1));
    assert_eq!(press_of(&named(NamedKey::ArrowRight), false, 1, 2), Press::Move(1), "it stops at the last picture");
    assert_eq!(press_of(&named(NamedKey::ArrowDown), false, 1, 2), Press::Move(1));
    assert_eq!(press_of(&named(NamedKey::ArrowLeft), false, 0, 2), Press::Move(0), "and at the first");
    assert_eq!(press_of(&named(NamedKey::ArrowUp), false, 1, 2), Press::Move(0));
    assert_eq!(press_of(&named(NamedKey::Tab), false, 1, 2), Press::Move(0), "Tab goes round");
    assert_eq!(press_of(&named(NamedKey::Enter), false, 1, 2), Press::Pick(1));
    assert_eq!(press_of(&named(NamedKey::Space), false, 0, 2), Press::Pick(0));
    assert_eq!(press_of(&named(NamedKey::Enter), true, 1, 2), Press::Held, "a held Enter is not a second press");
    assert_eq!(press_of(&ch("2"), false, 0, 2), Press::Pick(1));
    assert_eq!(press_of(&ch("1"), true, 0, 2), Press::Held);
    assert_eq!(press_of(&ch("3"), false, 0, 2), Press::Held, "a digit with no picture is taken and does nothing");
    assert_eq!(press_of(&ch("0"), false, 0, 2), Press::Other);
    assert_eq!(press_of(&ch("x"), false, 0, 2), Press::Other);
    assert_eq!(press_of(&named(NamedKey::Escape), false, 0, 2), Press::Other, "Esc is the panel's own");
}

#[test]
fn a_session_that_has_ended_says_no_reading_but_keeps_what_the_host_saw_and_the_strip_carries_the_words() {
    let mut a = three();
    a.session = "session-s7".into();
    a.ui.rows.push(row("session-s7", "codex", "running"));
    a.ui.continued = vec![made("session-s7", None, a.clock_now())];
    assert_eq!(a.notice_list(), ["Reading..."], "the words are in the strip's list");
    for ended in ["exited", "disconnected"] {
        a.ui.rows.last_mut().unwrap().state = ended.into();
        assert_eq!(a.continue_words(), None, "{ended}: nothing is read any more, and nothing is made up");
        a.ui.continued[0].verdict = Some(true);
        assert_eq!(a.continue_words().as_deref(), Some("Continued"), "{ended}: what the host saw stays");
        a.ui.continued[0].verdict = None;
    }
}

#[test]
fn a_touch_on_the_screen_goes_to_the_screen_alone_and_its_pictures_are_the_enabled_ones() {
    let dir = Scratch::new("continue-wizard");
    let (path, host) = fake_host(&dir, vec![json!({"ok": 1, "session": "session-s7", "generation": 1, "from": "session-s0", "kind": "agy", "path": "/work/h.txt", "records": 4, "left_out": 0, "pending": true, "again": false})]);
    let mut a = three();
    a.socket = path;
    a.continue_ask();
    assert!(a.wizard_tiles().unwrap().iter().all(|t| t.enabled), "the pictures are painted as ones that can be touched");
    a.wizard_touch(0);
    assert_eq!(host.join().unwrap(), [json!({"op": "session.continue", "session": "session-s0", "kind": "agy"})], "one request, and nothing of the New session screen");
    assert!(a.ui.panel.is_none(), "the screen is closed and no form of New session took its place");
    assert_eq!(a.ui.continued.len(), 1);
}
