//! `M25-P28e`: the window of the word search of the whole machine: what a hit says and what is made of it, the lines of the screen and what each stands for, the request that is sent, the pages, the keys,
//! the click, and what a refusal says (the host here is a few lines that answer; the host's side is in `ipc/find_words_tests.rs` and `tests/stage/tests/all/talks/chats/words.rs`).

use serde_json::{json, Value};
use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::super::menu::Cmd;
use super::super::panel::sendto::tests::fake_host;
use super::super::scroll_oracle::app;
use super::super::ui::Row as UiRow;
use super::*;
use lico_host::handoff::Scratch;

pub(super) const NOW: u64 = 1_800_000_000;
pub(super) const GROUND: u32 = 0xFF12_3456;

pub(super) fn of_sort(handle: &str, sort: &str, gone: bool, parent: Option<&str>) -> Value {
    let mut found = hit_json(handle, "A title", Some("/work/proj"), Some("agent: alpha"));
    (found["sort"], found["gone"], found["parent"]) = (json!(sort), json!(gone), json!(parent));
    found
}

pub(super) fn hit_json(handle: &str, title: &str, folder: Option<&str>, said: Option<&str>) -> Value {
    json!({"handle": handle, "program": handle.split(':').next().unwrap(), "at": NOW - 7200, "title": title, "folder": folder, "account": null, "session": null, "said": said})
}

pub(super) fn page(hits: Vec<Value>, matched: u64, next: Option<&str>) -> Value {
    json!({"ok": 1, "words": ["alpha"], "cut": [], "text": "alpha", "hits": hits, "matched": matched, "looked": hits.len(), "next": next, "history": {}})
}

pub(super) fn open_window(socket: &str) -> App {
    let mut a = app(1.0, false);
    a.socket = socket.into();
    a.ui.fixed_now = Some(NOW);
    a.words_toggle();
    a
}

pub(super) fn words(a: &App) -> &Words {
    a.words_ref().expect("the window is open")
}

pub(super) fn body(a: &App) -> Vec<String> {
    a.panel_view().expect("the window is open").1
}

pub(super) fn hit(handle: &str, folder: Option<&str>, said: Option<&str>) -> Hit {
    Hit::from_json(&hit_json(handle, "A title", folder, said)).unwrap()
}

// the hit

#[test]
fn a_hit_needs_a_handle_and_an_empty_folder_or_saying_is_none() {
    assert_eq!(Hit::from_json(&json!({"title": "no handle"})), None);
    assert_eq!(Hit::from_json(&json!({"handle": "", "title": "empty handle"})), None);
    let h = Hit::from_json(&json!({"handle": "claude:a", "program": "claude", "at": 5, "title": "T", "folder": "", "said": ""})).unwrap();
    assert_eq!((h.folder, h.said, h.account, h.session, h.at), (None, None, None, None, 5));
}

#[test]
fn the_account_and_the_open_session_the_host_names_are_carried_to_the_card() {
    let named = json!({"handle": "codex:abc-1@codex_initial", "program": "codex", "at": 9, "title": "T", "account": "codex_initial", "session": "session-s4"});
    let h = Hit::from_json(&named).unwrap();
    assert_eq!((h.account.as_deref(), h.session.as_deref()), (Some("codex_initial"), Some("session-s4")));
    let e = h.entry();
    assert_eq!((e.account.as_deref(), e.open_session.as_deref(), e.provider_session.as_str()), (Some("codex_initial"), Some("session-s4"), "abc-1"));
}

#[test]
fn a_title_and_a_saying_are_on_one_line_and_cut_at_the_window_bound_and_the_folder_is_kept_whole() {
    let long = "word ".repeat(60);
    let folder = format!("/work/{}", "d".repeat(300));
    let h = Hit::from_json(&json!({"handle": "claude:a", "title": format!("a\nb\t{long}"), "said": long, "folder": folder})).unwrap();
    assert!(h.title.starts_with("a b word") && h.title.ends_with("..."), "{}", h.title);
    assert_eq!(h.title.chars().count(), SHOWN + 3);
    assert_eq!(h.said.as_deref().map(|s| s.chars().count()), Some(SHOWN + 3));
    assert_eq!(h.folder.as_deref(), Some(folder.as_str()), "the folder is what the conversation opens in: it is cut only where it is drawn");
}

#[test]
fn a_hit_is_the_card_a_click_on_chats_would_open() {
    let mut h = hit("codex:abc-1", Some("/work/proj"), None);
    h.session = Some("session-s4".into());
    h.account = Some("codex_initial".into());
    let e = h.entry();
    assert_eq!((e.provider.as_str(), e.provider_session.as_str(), e.cwd.as_deref()), ("codex", "abc-1", Some("/work/proj")));
    assert_eq!((e.open_session.as_deref(), e.account.as_deref(), e.updated_at, e.title.as_str()), (Some("session-s4"), Some("codex_initial"), NOW - 7200, "A title"));
    assert!(!e.global && !e.deleted && !e.running_elsewhere && e.ssh_host.is_none());
}

#[test]
fn the_account_in_a_handle_is_not_part_of_the_session_id() {
    assert_eq!(hit("claude:abc@claude_work", None, None).entry().provider_session, "abc");
    assert_eq!(hit("claude:abc", None, None).entry().provider_session, "abc");
}

#[test]
fn a_folder_the_host_hid_a_secret_in_is_no_folder_to_open_in() {
    let h = hit("claude:a", Some("/work/password=<hidden>/proj"), None);
    assert_eq!(h.entry().cwd, None);
    assert_eq!(hit("claude:a", Some("/work/proj"), None).entry().cwd.as_deref(), Some("/work/proj"));
}

#[test]
fn a_long_folder_keeps_its_end_and_a_short_one_is_whole() {
    assert_eq!(folder_shown("/work/proj"), "/work/proj");
    let long = format!("/{}/project", "d".repeat(150));
    let shown = folder_shown(&long);
    assert_eq!(shown.chars().count(), 80);
    assert!(shown.starts_with("...") && shown.ends_with("/project"), "{shown}");
}

#[test]
fn each_word_of_the_host_has_a_sentence_and_an_unknown_one_is_told_as_it_is() {
    for (word, part) in [("bad_request", "one to eight words"), ("busy", "busy"), ("record_not_found", "gone"), ("host_timeout", "did not answer"), ("host_unreachable", "did not answer")] {
        assert!(refusal(word).contains(part), "{word}: {}", refusal(word));
    }
    assert_eq!(refusal("weird"), "Not searched: something went wrong (weird).");
}

// the lines

/// The lines under the line of the sorts, which is the first of every screen of this machine.
pub(super) fn rows_of(w: &Words) -> Vec<(String, Row)> {
    let mut rows = w.rows(NOW);
    assert_eq!(rows.remove(0), ("  [ All ]  Main  Between agents  Sub-agents".to_string(), Row::Sorts));
    rows
}

#[test]
fn before_a_first_search_the_screen_says_what_to_do() {
    let rows = rows_of(&Words::default());
    assert!(rows[0].0.starts_with("Type the words you look for"), "{rows:?}");
    assert!(rows.iter().all(|r| r.1 == Row::Nothing));
}

#[test]
fn while_the_host_is_asked_the_screen_says_so_and_nothing_else() {
    let w = Words { pending: 3, hits: vec![hit("claude:a", None, None)], trail: vec![None], ..Default::default() };
    assert_eq!(rows_of(&w), [("Looking...".to_string(), Row::Nothing)]);
}

#[test]
fn a_search_with_no_hit_says_which_words_have_none() {
    let w = Words { asked: "alpha beta".into(), trail: vec![None], ..Default::default() };
    assert_eq!(rows_of(&w), [("Nothing has all of \"alpha beta\".".to_string(), Row::Nothing)]);
}

#[test]
fn a_failure_is_the_one_sentence_and_hides_the_hits() {
    let w = Words { failure: Some(refusal("busy")), trail: vec![None], ..Default::default() };
    assert_eq!(rows_of(&w), [(refusal("busy"), Row::Nothing)]);
}

#[test]
fn a_hit_is_a_line_of_age_program_and_title_then_its_folder_then_its_saying_and_each_line_clicks_the_hit() {
    let w = Words {
        asked: "alpha".into(),
        trail: vec![None],
        matched: 2,
        hits: vec![hit("claude:a", Some("/work/one"), None), hit("codex:b", Some("/work/two"), Some("the alpha was said")), hit("claude:c", None, None)],
        ..Default::default()
    };
    let rows = rows_of(&w);
    let text: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(text[0], "\"alpha\"   2 found");
    assert_eq!(text[1], "    2h  Claude  A title");
    assert_eq!(text[2], "        /work/one");
    assert_eq!(text[3], "    2h  Codex  A title");
    assert_eq!(text[4], "        /work/two");
    assert_eq!(text[5], "        \"the alpha was said\"");
    assert_eq!(text[6], "    2h  Claude  A title", "a hit with no folder is one line");
    let hits: Vec<Row> = rows.iter().map(|r| r.1).collect();
    assert_eq!(hits[1..7], [Row::Hit(0), Row::Hit(0), Row::Hit(1), Row::Hit(1), Row::Hit(1), Row::Hit(2)]);
    assert!(text.last().unwrap().starts_with("Down  choose a line"), "{text:?}");
}

#[test]
fn a_count_with_a_page_to_go_on_to_is_a_count_so_far_and_never_the_total() {
    let heading = |page: usize, next: Option<&str>| {
        let w = Words { asked: "alpha".into(), trail: vec![None; page], matched: 13, hits: vec![hit("claude:a", None, None)], next: next.map(str::to_string), ..Default::default() };
        rows_of(&w)[0].0.clone()
    };
    assert_eq!(heading(1, None), "\"alpha\"   13 found", "the whole list was looked at: the count is the total");
    assert_eq!(heading(1, Some("claude:a")), "\"alpha\"   13 found so far");
    assert_eq!(heading(2, None), "Page 2   \"alpha\"   13 left");
    assert_eq!(heading(3, Some("claude:a")), "Page 3   \"alpha\"   13 more so far");
}

#[test]
fn the_line_the_arrows_are_on_is_marked() {
    let w = Words { trail: vec![None], hits: vec![hit("claude:a", None, None), hit("claude:b", None, None)], focus: Some(1), ..Default::default() };
    let rows = rows_of(&w);
    assert!(rows[1].0.starts_with("  "), "{:?}", rows[1]);
    assert!(rows[2].0.starts_with("> "), "{:?}", rows[2]);
}

#[test]
fn more_and_back_are_lines_only_when_there_is_a_page_to_go_to() {
    let first = Words { trail: vec![None], hits: vec![hit("claude:a", None, None)], next: Some("claude:a".into()), ..Default::default() };
    let rows = rows_of(&first);
    assert!(rows.iter().any(|r| r.1 == Row::More) && rows.iter().all(|r| r.1 != Row::Back));
    let second = Words { trail: vec![None, Some("claude:a".into())], hits: vec![hit("claude:b", None, None)], ..Default::default() };
    let rows = rows_of(&second);
    assert!(rows.iter().any(|r| r.1 == Row::Back) && rows.iter().all(|r| r.1 != Row::More), "the last page has no More");
    assert!(rows[0].0.starts_with("Page 2"), "{:?}", rows[0]);
}

#[test]
fn a_page_the_host_stopped_early_says_that_more_goes_on_from_where_it_stopped() {
    let w = Words { trail: vec![None], hits: vec![hit("claude:a", None, None)], cut: true, next: Some("claude:a".into()), ..Default::default() };
    assert!(rows_of(&w).iter().any(|r| r.0.starts_with("The host stopped reading here")));
    let w = Words { cut: false, ..w };
    assert!(rows_of(&w).iter().all(|r| !r.0.starts_with("The host stopped reading here")));
}

#[test]
fn a_cut_with_no_page_to_go_on_from_does_not_promise_more_and_says_the_answer_may_be_short() {
    let with_hits = Words { trail: vec![None], hits: vec![hit("claude:a", None, None)], cut: true, ..Default::default() };
    let rows = rows_of(&with_hits);
    assert!(rows.iter().all(|r| !r.0.contains("More goes on") && r.1 != Row::More), "{rows:?}");
    assert!(rows.iter().any(|r| r.0.starts_with("The host could not read everything in time")), "{rows:?}");
    let nothing = Words { asked: "alpha".into(), trail: vec![None], cut: true, ..Default::default() };
    assert_eq!(
        rows_of(&nothing),
        [("Nothing found for \"alpha\", but the host could not read everything in time: ask again in a minute.".to_string(), Row::Nothing)],
        "a late answer is not 'nothing has all of': the host did not look everywhere"
    );
    let at_a_page = Words { next: Some("claude:z".into()), ..nothing };
    let rows = rows_of(&at_a_page);
    assert!(rows[0].0.starts_with("Nothing so far has all of") && rows[1].0.starts_with("The host stopped reading here") && rows.iter().any(|r| r.1 == Row::More), "{rows:?}");
}

#[test]
fn a_search_made_without_the_index_says_so_and_not_that_the_time_ran_out() {
    let said = |rows: &[(String, Row)]| rows.iter().filter(|r| r.0 == INDEX_NOT_READY).count();
    let late = |rows: &[(String, Row)]| rows.iter().any(|r| r.0.contains("could not read everything in time"));
    let with_hits = Words { trail: vec![None], asked: "alpha".into(), hits: vec![hit("claude:a", None, None)], cut: true, index_state: IndexState::NotReady, ..Default::default() };
    let rows = rows_of(&with_hits);
    assert_eq!((said(&rows), late(&rows)), (1, false), "{rows:?}");
    let nothing = Words { hits: vec![], ..with_hits.clone() };
    assert_eq!(
        rows_of(&nothing),
        [("Nothing found for \"alpha\" yet.".to_string(), Row::Nothing), (INDEX_NOT_READY.to_string(), Row::Nothing)],
        "no hit and no index is not 'nothing has all of', and not 'ask again in a minute' either"
    );
    let at_a_page = Words { next: Some("claude:a".into()), ..with_hits };
    let rows = rows_of(&at_a_page);
    assert!(said(&rows) == 1 && rows.iter().any(|r| r.0.starts_with("The host stopped reading here")), "both reasons are told: {rows:?}");
}

#[test]
fn the_sentence_about_the_index_is_told_only_when_something_was_left_unread() {
    let all_read = Words { trail: vec![None], hits: vec![hit("claude:a", None, None)], cut: false, index_state: IndexState::NotReady, ..Default::default() };
    assert!(rows_of(&all_read).iter().all(|r| r.0 != INDEX_NOT_READY), "a machine with few conversations is read whole, with or without the index");
    let ready = Words { cut: true, index_state: IndexState::Ready, ..all_read };
    assert!(rows_of(&ready).iter().all(|r| r.0 != INDEX_NOT_READY), "a time cut with the index ready is a time cut");
}

#[test]
fn the_state_of_the_index_in_the_answer_decides_whether_the_window_says_it_is_not_ready() {
    let cut = json!(["chats: the newest 40 were read, the older ones by title only"]);
    let mut a = app(1.0, false);
    a.words_toggle();
    for (history, expected) in [
        (json!({"state": "building", "ready": false}), IndexState::NotReady),
        (json!({"state": "building"}), IndexState::NotReady),
        (json!({"state": "none", "ready": false}), IndexState::NotReady),
        (json!({"state": "none"}), IndexState::NotReady),
        (json!({"state": "building", "ready": true, "covered": 50}), IndexState::Updating),
        (json!({"state": "partial", "ready": true, "late": 2}), IndexState::Updating),
        (json!({"state": "fresh", "ready": true}), IndexState::Ready),
        (json!({"state": "partial", "ready": true}), IndexState::Ready),
        (json!({}), IndexState::Ready),
        (Value::Null, IndexState::Ready),
    ] {
        let mut reply = page(vec![hit_json("claude:a", "One", None, None)], 1, None);
        (reply["cut"], reply["history"]) = (cut.clone(), history.clone());
        a.on_words_async(0, reply);
        assert_eq!(words(&a).index_state, expected, "{history}");
    }
    let mut reply = page(vec![], 0, None);
    (reply["cut"], reply["history"]) = (json!(["time"]), Value::Null);
    a.on_words_async(0, reply);
    assert!(words(&a).cut && words(&a).index_state == IndexState::Ready, "a late answer carries no index state");
}

#[test]
fn a_refusal_forgets_that_the_last_answer_was_made_without_the_index() {
    let mut a = app(1.0, false);
    a.words_toggle();
    let mut reply = page(vec![hit_json("claude:a", "One", None, None)], 1, None);
    (reply["cut"], reply["history"]) = (json!(["chats: the newest 40 were read, the older ones by title only"]), json!({"state": "none"}));
    a.on_words_async(0, reply);
    assert_eq!(words(&a).index_state, IndexState::NotReady);
    a.on_words_async(0, json!({"ok": 0, "error": "busy"}));
    assert_eq!(words(&a).index_state, IndexState::Ready);
    assert!(words(&a).hits.is_empty());
}

// the window with a host that answers from a script

#[test]
fn the_sixth_button_opens_the_screen_and_the_same_button_hides_it_keeping_its_tab_until_closed() {
    let mut a = app(1.0, false);
    a.words_toggle();
    assert_eq!(a.ui.panel.as_ref().map(|p| p.step), Some(Step::Words));
    assert!(a.words_tab_open() && a.words_tab_active());
    assert!(a.text_mode(), "the words are typed on the input line");
    assert_eq!(a.panel_view().unwrap().0, "Search words");
    a.words_toggle();
    assert!(a.ui.panel.is_none() && a.words_tab_open() && !a.words_tab_active());
    a.words_tab_close();
    assert!(!a.words_tab_open());
}

#[test]
fn the_screen_is_a_command_with_no_menu_line() {
    assert_eq!(super::super::menu::place_of(Cmd::Words), super::super::menu::Place::Key);
}

#[test]
fn enter_asks_the_host_for_the_first_page_of_the_words_typed_and_shows_the_hits() {
    let dir = Scratch::new("words-ask");
    let reply = page(vec![hit_json("claude:a", "Alpha one", Some("/work/one"), None), hit_json("codex:b", "Beta", Some("/work/two"), Some("alpha in a saying"))], 2, None);
    let (socket, host) = fake_host(&dir, vec![reply]);
    let mut a = open_window(&socket);
    a.words_ask("alpha beta");
    assert_eq!(host.join().unwrap(), [json!({"op": "find.words", "query": "alpha beta", "limit": 6})], "no `after` on the first page");
    let w = words(&a);
    assert_eq!((w.asked.as_str(), w.matched, w.pending, w.trail.len(), w.hits.len(), w.next.clone()), ("alpha beta", 2, 0, 1, 2, None));
    assert_eq!(w.hits[1].said.as_deref(), Some("alpha in a saying"));
    let lines = body(&a);
    assert!(lines.iter().any(|l| l.contains("Claude  Alpha one")) && lines.iter().any(|l| l.contains("/work/two")), "{lines:?}");
}

#[test]
fn more_asks_the_page_after_the_last_hit_and_back_asks_the_first_again() {
    let dir = Scratch::new("words-pages");
    let first = page(vec![hit_json("claude:a", "One", None, None)], 2, Some("claude:a"));
    let second = page(vec![hit_json("claude:b", "Two", None, None)], 1, None);
    let (socket, host) = fake_host(&dir, vec![first.clone(), second, first]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    assert!(a.words_press(&Key::Named(NamedKey::PageDown), false));
    assert_eq!((words(&a).trail.len(), words(&a).hits[0].handle.as_str()), (2, "claude:b"));
    assert!(a.words_press(&Key::Named(NamedKey::PageUp), false));
    assert_eq!((words(&a).trail.len(), words(&a).hits[0].handle.as_str()), (1, "claude:a"));
    let asked = host.join().unwrap();
    assert_eq!(asked[1], json!({"op": "find.words", "query": "alpha", "limit": 6, "after": "claude:a"}));
    assert_eq!(asked[2], json!({"op": "find.words", "query": "alpha", "limit": 6}), "back is the first page again: no `after`");
}

#[test]
fn a_page_down_on_the_last_page_and_a_page_up_on_the_first_ask_nothing() {
    let dir = Scratch::new("words-ends");
    let (socket, host) = fake_host(&dir, vec![page(vec![hit_json("claude:a", "One", None, None)], 1, None)]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    a.words_press(&Key::Named(NamedKey::PageDown), false);
    a.words_press(&Key::Named(NamedKey::PageUp), false);
    assert_eq!(host.join().unwrap().len(), 1);
}

#[test]
fn a_new_search_starts_at_the_first_page_again() {
    let dir = Scratch::new("words-new");
    let first = page(vec![hit_json("claude:a", "One", None, None)], 2, Some("claude:a"));
    let (socket, host) = fake_host(&dir, vec![first.clone(), first.clone(), first]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    a.words_press(&Key::Named(NamedKey::PageDown), false);
    a.words_ask("gamma");
    let asked = host.join().unwrap();
    assert_eq!(asked[2], json!({"op": "find.words", "query": "gamma", "limit": 6}));
    assert_eq!(words(&a).trail.len(), 1);
}

#[test]
fn a_refusal_of_the_host_is_a_sentence_and_takes_the_hits_off_the_screen() {
    let dir = Scratch::new("words-refused");
    let (socket, host) = fake_host(&dir, vec![page(vec![hit_json("claude:a", "One", None, None)], 1, None), json!({"ok": 0, "error": "busy"})]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    a.words_ask("beta");
    host.join().unwrap();
    let w = words(&a);
    assert_eq!((w.hits.len(), w.matched, w.failure.as_deref()), (0, 0, Some(refusal("busy").as_str())));
    assert_eq!(body(&a)[1], refusal("busy"), "under the line of the sorts");
}

#[test]
fn a_host_that_does_not_answer_is_a_sentence_too() {
    let mut a = app(1.0, false);
    a.socket = "/nonexistent/lico-words.sock".into();
    a.words_toggle();
    a.words_ask("alpha");
    assert_eq!(words(&a).failure.as_deref(), Some(refusal("host_unreachable").as_str()), "{:?}", words(&a));
}

#[test]
fn an_unsolicited_or_stale_answer_is_dropped() {
    let mut a = app(1.0, false);
    a.on_words_async(1, page(vec![hit_json("claude:a", "One", None, None)], 1, None));
    assert!(a.ui.panel.is_none());
    assert!(a.ui.words.get(&None).is_none(), "no request 1 was ever in flight");
    a.words_toggle();
    a.ui.words.current_mut().pending = 2;
    a.on_words_async(1, page(vec![hit_json("claude:a", "One", None, None)], 1, None));
    assert!(words(&a).hits.is_empty() && words(&a).pending == 2, "stale request 1 must not clobber in-flight request 2");
}

#[test]
fn a_hit_the_host_names_without_a_handle_is_left_out_and_a_cut_page_says_so() {
    let mut a = app(1.0, false);
    a.words_toggle();
    let mut reply = page(vec![hit_json("claude:a", "One", None, None), json!({"title": "no handle"})], 2, Some("claude:a"));
    reply["cut"] = json!(["time"]);
    a.on_words_async(0, reply);
    let w = words(&a);
    assert_eq!((w.hits.len(), w.cut, w.next.as_deref()), (1, true, Some("claude:a")));
}

// the keys

pub(super) fn shown_hits(a: &mut App, n: usize) {
    let hits: Vec<Value> = (0..n).map(|i| hit_json(&format!("claude:h{i}"), &format!("Title {i}"), None, None)).collect();
    a.words_toggle();
    a.on_words_async(0, page(hits, n as u64, None));
    a.words_mut().unwrap().trail = vec![None];
}

#[test]
fn down_goes_from_the_input_line_onto_the_hits_one_at_a_time_and_stops_at_the_last() {
    let mut a = app(1.0, false);
    shown_hits(&mut a, 3);
    assert_eq!(words(&a).focus, None);
    for expect in [0, 1, 2, 2] {
        assert!(a.words_press(&Key::Named(NamedKey::ArrowDown), false));
        assert_eq!(words(&a).focus, Some(expect));
    }
}

#[test]
fn up_goes_back_and_from_the_first_hit_to_the_input_line() {
    let mut a = app(1.0, false);
    shown_hits(&mut a, 3);
    assert!(!a.words_press(&Key::Named(NamedKey::ArrowUp), false), "on the input line Up is not taken");
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    assert!(a.words_press(&Key::Named(NamedKey::ArrowUp), false));
    assert_eq!(words(&a).focus, Some(0));
    assert!(a.words_press(&Key::Named(NamedKey::ArrowUp), false));
    assert_eq!(words(&a).focus, None);
}

#[test]
fn with_no_hit_the_arrow_and_enter_are_not_taken_so_enter_searches() {
    let mut a = app(1.0, false);
    a.words_toggle();
    assert!(!a.words_press(&Key::Named(NamedKey::ArrowDown), false));
    assert!(!a.words_press(&Key::Named(NamedKey::Enter), false), "Enter on the input line is the panel's: it searches");
}

#[test]
fn a_letter_while_the_arrows_are_on_a_hit_takes_the_keys_back_to_the_input_line_and_is_left_for_it() {
    let mut a = app(1.0, false);
    shown_hits(&mut a, 2);
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    assert!(!a.words_press(&Key::Character("x".into()), false), "the letter itself goes to the input line");
    assert_eq!(words(&a).focus, None);
    assert!(!a.words_press(&Key::Character("x".into()), false), "with the keys on the input line nothing changes");
}

#[test]
fn other_keys_are_not_taken_and_neither_is_anything_when_another_screen_is_open() {
    let mut a = app(1.0, false);
    shown_hits(&mut a, 2);
    assert!(!a.words_press(&Key::Named(NamedKey::Tab), false));
    a.ui.panel.as_mut().unwrap().step = Step::Rename;
    assert!(!a.words_press(&Key::Named(NamedKey::PageDown), false));
    let mut b = app(1.0, false);
    assert!(!b.words_press(&Key::Named(NamedKey::ArrowDown), false), "no screen at all");
}

#[test]
fn space_and_backspace_while_the_arrows_are_on_a_hit_go_to_the_input_line_too() {
    for key in [NamedKey::Space, NamedKey::Backspace] {
        let mut a = app(1.0, false);
        shown_hits(&mut a, 2);
        a.words_press(&Key::Named(NamedKey::ArrowDown), false);
        assert!(!a.words_press(&Key::Named(key), false), "{key:?} is for the input line");
        assert_eq!(words(&a).focus, None, "{key:?}");
    }
}

/// The window after a search, with words on the input line and the keys on the line of the sorts or on the second hit, which cannot be opened and says so.
pub(super) fn keys_away(on_sorts: bool) -> App {
    let mut a = app(1.0, false);
    shown_hits(&mut a, 2);
    a.ed.set("alpha".into());
    let w = a.words_mut().unwrap();
    (w.on_sorts, w.focus, w.stuck) = (on_sorts, (!on_sorts).then_some(1), (!on_sorts).then_some(1));
    a
}

pub(super) fn keys_are_on_the_input_line(a: &mut App) {
    assert_eq!((words(a).on_sorts, words(a).focus, words(a).stuck), (false, None, None));
    assert!(!a.words_press(&Key::Named(NamedKey::ArrowLeft), false), "Left moves in the words");
    assert!(!a.words_press(&Key::Named(NamedKey::Enter), false), "Enter searches, and opens no hit");
    assert_eq!(words(a).sort, None);
}

#[test]
fn home_end_and_delete_are_for_the_input_line_and_take_the_keys_there() {
    for on_sorts in [true, false] {
        for key in [NamedKey::Home, NamedKey::End, NamedKey::Delete] {
            let mut a = keys_away(on_sorts);
            a.dirty = false;
            assert!(!a.words_press(&Key::Named(key), false), "{key:?} is for the input line");
            assert!(a.dirty, "{key:?}: the mark is drawn anew, also when the input line has nothing to do");
            keys_are_on_the_input_line(&mut a);
        }
    }
}

#[test]
fn pasted_text_takes_the_keys_back_to_the_input_line_and_a_paste_of_nothing_does_not() {
    for on_sorts in [true, false] {
        let mut a = keys_away(on_sorts);
        for nothing in [Ok("\n".to_string()), Err("timeout")] {
            a.on_paste(nothing);
            assert_eq!((words(&a).on_sorts, words(&a).focus, a.ed.text()), (on_sorts, (!on_sorts).then_some(1), "alpha"));
        }
        a.on_paste(Ok(" beta".into()));
        assert_eq!(a.ed.text(), "alpha beta");
        keys_are_on_the_input_line(&mut a);
    }
}

#[test]
fn a_press_of_the_mouse_in_the_input_line_takes_the_keys_there_and_one_beside_it_does_not() {
    for on_sorts in [true, false] {
        let mut a = keys_away(on_sorts);
        let (width, height) = (1000, 500);
        let mut buf = vec![GROUND; width * height];
        assert!(a.compose(&mut buf, width, height, 0).is_some());
        let r = a.ed.rect.expect("the input line is on the screen");
        assert!(!a.ed_mouse_press(r[0] + 1.0, r[1] - 40.0));
        assert_eq!((words(&a).on_sorts, words(&a).focus), (on_sorts, (!on_sorts).then_some(1)));
        assert!(a.ed_mouse_press((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5));
        keys_are_on_the_input_line(&mut a);
    }
}

#[test]
fn a_key_with_control_or_alt_held_is_not_the_screens() {
    for mods in [ModifiersState::CONTROL, ModifiersState::ALT] {
        let mut a = app(1.0, false);
        shown_hits(&mut a, 2);
        a.ui.mods = mods;
        assert!(!a.words_press(&Key::Named(NamedKey::ArrowDown), false), "{mods:?}");
        assert_eq!(words(&a).focus, None);
        assert!(!a.words_press(&Key::Named(NamedKey::PageDown), false), "{mods:?}");
    }
}

#[test]
fn a_held_enter_opens_nothing() {
    let mut a = app(1.0, false);
    shown_hits(&mut a, 2);
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    assert!(a.words_press(&Key::Named(NamedKey::Enter), true), "the key is the screen's, so the input line does not take it");
    assert!(a.ui.panel.is_some(), "but a repeat of it opens no conversation");
}

// opening a hit

#[test]
fn enter_on_a_hit_closes_the_screen_and_asks_the_host_to_resume_that_conversation_in_its_folder() {
    let dir = Scratch::new("words-open");
    let (socket, host) = super::sorts_tests::stoppable_host(&dir, vec![page(vec![hit_json("codex:abc-1", "Alpha", Some("/work/proj"), None)], 1, None), json!({"ok": 0, "error": "unknown"}), json!({"ok": 0, "error": "unknown"}), json!({"ok": 0, "error": "unknown"})]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    assert!(a.words_press(&Key::Named(NamedKey::Enter), false));
    assert!(a.ui.panel.is_none(), "the screen is gone");
    let asked = host.finish();
    let create = asked.iter().find(|r| r["op"] == "session.create").unwrap_or_else(|| panic!("no session.create in {asked:?}"));
    assert_eq!((create["kind"].as_str(), create["resume_id"].as_str(), create["cwd"].as_str(), create["via"].as_str()), (Some("codex"), Some("abc-1"), Some("/work/proj"), Some("gui:search")));
}

#[test]
fn a_hit_that_is_open_in_a_session_switches_to_it() {
    let dir = Scratch::new("words-switch");
    let mut shown = hit_json("claude:abc", "Alpha", Some("/work/proj"), None);
    shown["session"] = json!("session-s1");
    let (socket, _host) = fake_host(&dir, vec![page(vec![shown], 1, None)]);
    let mut a = open_window(&socket);
    a.ui.rows = vec![UiRow { session: "session-s1".into(), provider: "claude".into(), state: "running".into(), generation: 1, ..Default::default() }];
    a.words_ask("alpha");
    let line = body(&a).iter().position(|l| l.contains("Claude  Alpha")).expect("the hit is on the screen");
    assert!(a.words_click(line));
    assert!(a.ui.panel.is_none());
    assert_eq!(a.ui.flash.as_deref(), Some("Switched to open session."));
}

#[test]
fn a_conversation_whose_record_is_gone_is_shown_in_the_tab_that_holds_it_and_nothing_is_resumed_or_begun() {
    for (state, sort) in [("running", "main"), ("disconnected", "main"), ("disconnected", "between"), ("disconnected", "sub")] {
        let dir = Scratch::new("words-held");
        let mut held = of_sort("claude:abc", sort, true, None);
        held["session"] = json!("session-s1");
        let (socket, host) = fake_host(&dir, vec![page(vec![held], 1, None)]);
        let mut a = open_window(&socket);
        a.ui.rows = vec![UiRow { session: "session-s1".into(), provider: "claude".into(), state: state.into(), generation: 1, tab_closed: true, ..Default::default() }];
        a.words_ask("alpha");
        a.words_press(&Key::Named(NamedKey::ArrowDown), false);
        assert!(a.words_press(&Key::Named(NamedKey::Enter), false));
        assert!(a.ui.panel.is_none(), "{state} {sort}");
        assert_eq!(a.pending_show, Some(("session-s1".to_string(), None)), "{state} {sort}: its tab is in front");
        assert!(!a.ui.rows[0].tab_closed, "a tab that was dismissed is one again");
        assert_eq!(a.ui.flash.as_deref(), Some("Switched to open session."), "{state} {sort}: and the session is not resumed");
        assert_eq!(host.join().unwrap().len(), 1, "{state} {sort}: no session is asked for");
    }
}

#[test]
fn when_the_session_that_held_a_gone_conversation_went_after_the_search_the_screen_says_that_it_cannot_be_opened() {
    let dir = Scratch::new("words-held-no-more");
    let mut held = of_sort("claude:abc", "main", true, None);
    held["session"] = json!("session-s1");
    let (socket, host) = fake_host(&dir, vec![page(vec![held], 1, None)]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    a.words_press(&Key::Named(NamedKey::Enter), false);
    assert!(a.pending_show.is_none() && body(&a).iter().any(|l| l == RECORD_GONE), "{:?}", body(&a));
    assert_eq!(host.join().unwrap().len(), 1);
}

#[test]
fn a_click_on_a_line_of_no_hit_is_not_taken_and_a_click_on_more_turns_the_page() {
    let dir = Scratch::new("words-click");
    let first = page(vec![hit_json("claude:a", "One", None, None)], 2, Some("claude:a"));
    let (socket, host) = fake_host(&dir, vec![first, page(vec![hit_json("claude:b", "Two", None, None)], 1, None)]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    assert!(!a.words_click(1), "the heading is no button");
    assert!(!a.words_click(99), "nor is a line past the end");
    let more = a.ui.panel.as_ref().map(|_| words(&a).rows(NOW)).unwrap().iter().position(|r| r.1 == Row::More).expect("a More line");
    assert!(a.words_click(more));
    assert_eq!(words(&a).hits[0].handle, "claude:b");
    assert_eq!(host.join().unwrap().len(), 2);
}

#[test]
fn the_dump_of_the_window_tells_whether_the_answer_was_made_without_the_index() {
    let mut a = app(1.0, false);
    a.words_toggle();
    for (history, unindexed, updating) in [
        (json!({"state": "none", "ready": false}), true, false),
        (json!({"state": "building", "ready": false}), true, false),
        (json!({"state": "building", "ready": true, "covered": 40}), false, true),
        (json!({"state": "fresh", "ready": true}), false, false),
    ] {
        let mut reply = page(vec![hit_json("claude:a", "One", None, None)], 1, None);
        (reply["cut"], reply["history"]) = (json!(["chats: the newest 40 were read, the older ones by title only"]), history.clone());
        a.on_words_async(0, reply);
        assert_eq!((a.words_json()["unindexed"].clone(), a.words_json()["updating"].clone()), (json!(unindexed), json!(updating)), "{history}");
    }
}

#[test]
fn the_dump_of_the_window_tells_what_was_asked_and_where_the_keys_are() {
    let mut a = app(1.0, false);
    assert_eq!(a.words_json(), Value::Null, "no screen");
    shown_hits(&mut a, 2);
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    let j = a.words_json();
    assert_eq!((j["page"].clone(), j["focus"].clone(), j["pending"].clone(), j["hits"][1]["handle"].clone()), (json!(1), json!(0), json!(false), json!("claude:h1")));
}

// the board

#[test]
fn every_line_has_a_look_and_a_hit_is_a_row_with_its_folder_and_saying_dim_under_it() {
    let w = Words {
        asked: "alpha".into(),
        matched: 2,
        next: Some("n".into()),
        trail: vec![None, Some("a".into())],
        hits: vec![hit("claude:a", Some("/work/one"), Some("alpha said")), hit("codex:b", None, None)],
        focus: Some(1),
        ..Default::default()
    };
    let (rows, mut looks) = (w.rows(NOW), w.looks(NOW));
    assert_eq!(rows.len(), looks.len(), "one look for each line of the text");
    assert!(matches!(looks.remove(0), Look::Tabs(tabs) if tabs.len() == 4), "the sorts are tabs");
    let kinds: Vec<&str> = looks.iter().map(|l| match l { Look::Plain => "plain", Look::Row { .. } => "row", Look::Said(_) => "said", Look::Pager { .. } => "pager", _ => "other" }).collect();
    assert_eq!(kinds[1..], ["row", "said", "said", "row", "pager", "pager", "plain", "plain"], "{kinds:?} {rows:?}");
    let Look::Row { cells, focused, .. } = &looks[1] else { panic!() };
    assert_eq!((cells[0].as_str(), cells[1].as_str(), *focused), ("Claude", "A title", false));
    assert!(matches!(&looks[4], Look::Row { focused: true, .. }), "the hit the arrows are on is the ringed row");
    assert!(matches!(&looks[2], Look::Said(f) if f == "/work/one") && matches!(&looks[3], Look::Said(s) if s == "\"alpha said\""));
}

// another computer (M30-P03)

pub(super) fn kept_hit() -> Value {
    let mut found = hit_json("local:s00000000000000aa", "Numbers", Some("/srv/work"), Some("person: the kiwi number"));
    found["ssh_host"] = json!("gpu-box");
    found
}

#[test]
fn with_a_folder_of_another_computer_on_the_left_the_words_are_asked_of_that_computer_and_the_screen_says_where() {
    let dir = Scratch::new("words-there");
    let (socket, host) = fake_host(&dir, vec![page(vec![kept_hit()], 2, Some("local:s00000000000000aa")), page(vec![], 0, None)]);
    let mut a = app(1.0, false);
    (a.socket, a.ui.fixed_now, a.ui.sidebar.ssh_host) = (socket, Some(NOW), Some("gpu-box".into()));
    a.words_toggle();
    assert!(body(&a).iter().any(|l| l.contains("the chats kept on gpu-box (Local LLM, Claude, Codex)")) && !body(&a).iter().any(|l| l.contains("on this machine")), "{:?}", body(&a));
    a.words_ask("kiwi");
    let lines = body(&a);
    assert!(lines.iter().any(|l| l.contains("\"kiwi\"   2 found so far in the chats kept on gpu-box")) && lines.iter().any(|l| l.contains("Local LLM  Numbers")), "{lines:?}");
    let drawn = words(&a).looks(NOW);
    assert!(drawn.iter().any(|l| matches!(l, Look::Row { cells, .. } if cells[0] == "Local" && cells[1] == "Numbers")), "the narrow first cell of the drawn line holds a whole word");
    let e = words(&a).hits[0].entry();
    assert_eq!((e.provider.as_str(), e.provider_session.as_str(), e.ssh_host.as_deref(), e.cwd.as_deref()), ("local", "s00000000000000aa", Some("gpu-box"), Some("/srv/work")), "what the card of such a chat is opened by");
    // a conversation Claude Code wrote there (M30-P09): the hit carries the account it is held under, and opens as the card of the Chats tab does
    let theirs = json!({"handle": "claude:aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee@acc-far", "program": "claude", "at": NOW - 60, "title": "Release plan", "folder": "/srv/work", "account": "acc-far", "session": null, "said": "agent: The mango is ripe.", "ssh_host": "gpu-box"});
    let e = Hit::from_json(&theirs).unwrap().entry();
    assert_eq!((e.provider.as_str(), e.provider_session.as_str(), e.account.as_deref(), e.ssh_host.as_deref(), e.cwd.as_deref(), e.open_session), ("claude", "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee", Some("acc-far"), Some("gpu-box"), Some("/srv/work"), None));
    assert_eq!(a.words_json()["there"], json!("gpu-box"));
    a.ui.sidebar.ssh_host = None; // the left side goes elsewhere: a page goes on where its search began
    assert!(a.words_press(&Key::Named(NamedKey::PageDown), false));
    let asked = host.join().unwrap();
    assert_eq!(asked, [json!({"op": "find.words", "query": "kiwi", "limit": 6, "ssh_host": "gpu-box"}), json!({"op": "find.words", "query": "kiwi", "limit": 6, "after": "local:s00000000000000aa", "ssh_host": "gpu-box"})]);
    assert!(body(&a).iter().any(|l| l.contains("Nothing has all of \"kiwi\" in the chats kept on gpu-box.")), "{:?}", body(&a));
}

#[test]
fn a_new_search_is_of_the_computer_the_left_side_shows_then_and_a_computer_that_cannot_search_says_why() {
    let dir = Scratch::new("words-there-refused");
    let (socket, host) = fake_host(&dir, vec![json!({"ok": 0, "error": "ssh_unreachable"}), page(vec![], 0, None)]);
    let mut a = app(1.0, false);
    (a.socket, a.ui.fixed_now, a.ui.sidebar.ssh_host) = (socket, Some(NOW), Some("gpu-box".into()));
    a.words_toggle();
    a.words_ask("kiwi");
    assert_eq!(words(&a).failure.as_deref(), Some("That computer cannot be reached now."));
    a.ui.sidebar.ssh_host = None;
    a.words_ask("kiwi");
    assert_eq!(host.join().unwrap()[1], json!({"op": "find.words", "query": "kiwi", "limit": 6}), "this machine again: no computer is named");
    assert_eq!((words(&a).there.clone(), words(&a).failure.clone()), (None, None));
    assert!(body(&a).iter().any(|l| l == "Nothing has all of \"kiwi\"."), "{:?}", body(&a));
    // a page that the bound of one call ended before a hit: the place is said there too, and More goes on
    let early = Words { there: Some("gpu-box".into()), asked: "kiwi".into(), trail: vec![None], cut: true, next: Some("local:s00000000000000aa".into()), ..Default::default() };
    let rows: Vec<String> = early.rows(NOW).into_iter().map(|r| r.0).collect();
    assert!(rows.iter().any(|l| l == "Nothing so far has all of \"kiwi\" in the chats kept on gpu-box.") && rows.iter().any(|l| l.contains("More >")), "{rows:?}");
    for code in ["remote_unsupported", "record_refused", "remote_failed"] {
        assert!(refusal(code).starts_with("Th") && !refusal(code).contains(code), "{code}: a sentence, not the word of the host");
    }
}
