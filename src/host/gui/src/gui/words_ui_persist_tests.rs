//! `M33-P32`: accurate index-state banners (not-ready vs updating/warming + one automatic re-query), unreadable conversation count, and persisted search state across session switches and background async completion.

use lico_gui_primitives::lang::{say, scoped, Lang};
use lico_host::handoff::Scratch;
use serde_json::{json, Value};
use winit::keyboard::{Key, NamedKey};

use super::super::panel::sendto::tests::fake_host;
use super::super::scroll_oracle::app;
use super::*;

const NOW: u64 = 1_800_000_000;

fn hit_json(handle: &str, title: &str) -> Value {
    json!({"handle": handle, "program": handle.split(':').next().unwrap(), "at": NOW - 3600, "title": title, "folder": "/work/proj", "account": null, "session": null, "said": null})
}

fn reply_with(hits: Vec<Value>, matched: u64, next: Option<&str>, cut: Value, history: Value, unreadable: u64) -> Value {
    json!({"ok": 1, "words": ["stage8"], "cut": cut, "text": "stage8", "hits": hits, "matched": matched, "looked": hits.len(), "next": next, "history": history, "unreadable": unreadable})
}

fn open_window(socket: &str) -> App {
    let mut a = app(1.0, false);
    a.socket = socket.into();
    a.ui.fixed_now = Some(NOW);
    a.words_toggle();
    a
}

fn body(a: &App) -> Vec<String> {
    a.panel_view().expect("search panel open").1
}

// 1. NotReady vs Updating vs Ready + unreadable counts

#[test]
fn updating_and_late_index_show_updating_banner_not_not_ready() {
    let cut = json!(["chats: the newest 40 were read, the older ones by title only"]);
    for history in [
        json!({"state": "building", "ready": true, "covered": 120, "late": 0}),
        json!({"state": "building", "covered": 120}),
        json!({"state": "partial", "ready": true, "covered": 120, "late": 3}),
        json!({"state": "fresh", "ready": true, "covered": 120, "late": 1}),
    ] {
        let mut a = app(1.0, false);
        a.ui.fixed_now = Some(NOW);
        a.words_toggle();
        a.words_mut().unwrap().asked = "stage8".into();
        a.words_mut().unwrap().trail = vec![None];
        a.on_words_async(0, reply_with(vec![], 0, None, cut.clone(), history.clone(), 0));
        let lines = body(&a);
        assert_eq!(lines[1..], ["Nothing found for \"stage8\" yet.", INDEX_UPDATING], "{history}: {lines:?}");
        assert!(lines.iter().all(|l| l != INDEX_NOT_READY), "{history}: must not show not-ready");
        assert_eq!(a.words_ref().unwrap().retry_at, Some(a.ui.ticks + RETRY_TICKS), "{history}");
    }
}

#[test]
fn updating_and_late_index_show_banner_and_auto_retry_even_when_cut_is_empty() {
    for history in [
        json!({"state": "building", "ready": true, "covered": 50, "late": 0}),
        json!({"state": "partial", "ready": true, "covered": 50, "late": 2}),
    ] {
        let dir = Scratch::new("words-updating-uncut");
        let first = reply_with(vec![], 0, None, json!([]), history.clone(), 0);
        let second = reply_with(vec![hit_json("claude:ok", "Found after update")], 1, None, json!([]), json!({"state": "fresh", "ready": true, "covered": 60}), 0);
        let (socket, host) = fake_host(&dir, vec![first, second]);
        let mut a = open_window(&socket);
        a.words_ask("stage8");
        assert_eq!(body(&a)[1..], ["Nothing found for \"stage8\" yet.", INDEX_UPDATING], "{history}");
        assert_eq!(a.words_ref().unwrap().retry_at, Some(RETRY_TICKS), "{history}");
        for _ in 0..RETRY_TICKS {
            a.ui.ticks += 1;
            a.words_tick();
        }
        assert_eq!(a.words_ref().unwrap().hits.len(), 1, "{history}");
        assert_eq!(a.words_ref().unwrap().index_state, IndexState::Ready, "{history}");
        assert_eq!(host.join().unwrap().len(), 2, "{history}");
    }
}

#[test]
fn genuinely_missing_index_shows_not_ready_and_does_not_auto_retry() {
    let cut = json!(["chats: the newest 40 were read, the older ones by title only"]);
    for history in [
        json!({"state": "none", "ready": false, "covered": 0, "late": 0}),
        json!({"state": "building", "ready": false, "covered": 0, "late": 0}),
    ] {
        let mut a = app(1.0, false);
        a.ui.fixed_now = Some(NOW);
        a.words_toggle();
        a.words_mut().unwrap().asked = "stage8".into();
        a.words_mut().unwrap().trail = vec![None];
        a.on_words_async(0, reply_with(vec![], 0, None, cut.clone(), history.clone(), 0));
        let lines = body(&a);
        assert_eq!(lines[1..], ["Nothing found for \"stage8\" yet.", INDEX_NOT_READY], "{history}: {lines:?}");
        assert_eq!(a.words_ref().unwrap().retry_at, None, "first-time missing index must not auto-retry");
    }
}

#[test]
fn updating_index_with_partial_hits_never_shows_time_cut_or_not_ready() {
    let w = Words {
        asked: "stage8".into(),
        trail: vec![None],
        matched: 1,
        hits: vec![Hit::from_json(&hit_json("claude:a", "Stage8 notes")).unwrap()],
        cut: true,
        index_state: IndexState::Updating,
        retry_at: Some(5),
        ..Default::default()
    };
    let lines: Vec<String> = w.rows(NOW).into_iter().map(|r| r.0).collect();
    assert!(lines.iter().any(|l| l == INDEX_UPDATING), "{lines:?}");
    assert!(lines.iter().all(|l| l != INDEX_NOT_READY && !l.contains("could not read everything in time")), "{lines:?}");
    let after_retry = Words { retry_at: None, retried: true, ..w };
    let lines_after: Vec<String> = after_retry.rows(NOW).into_iter().map(|r| r.0).collect();
    assert!(lines_after.iter().any(|l| l == INDEX_STILL_UPDATING), "{lines_after:?}");
}

#[test]
fn unreadable_count_is_shown_singular_and_plural_and_cleared_on_refusal() {
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(NOW);
    a.words_toggle();
    a.words_mut().unwrap().asked = "stage8".into();
    a.words_mut().unwrap().trail = vec![None];
    a.on_words_async(0, reply_with(vec![], 0, None, json!([]), json!({"state": "fresh", "ready": true}), 1));
    assert!(body(&a).iter().any(|l| l == "1 conversation could not be read."), "{:?}", body(&a));
    assert_eq!(a.words_json()["unreadable"], json!(1));
    a.on_words_async(0, reply_with(vec![hit_json("claude:a", "Stage8")], 1, None, json!([]), json!({"state": "fresh", "ready": true}), 14));
    assert!(body(&a).iter().any(|l| l == "14 conversations could not be read."), "{:?}", body(&a));
    assert_eq!(a.words_json()["unreadable"], json!(14));
    a.on_words_async(0, json!({"ok": 0, "error": "busy"}));
    assert_eq!(a.words_ref().unwrap().unreadable, 0);
    assert!(body(&a).iter().all(|l| !l.contains("could not be read")), "{:?}", body(&a));
}

#[test]
fn new_search_banners_and_unreadable_lines_translate_to_korean() {
    let _ko = scoped(Lang::Korean);
    for text in [INDEX_UPDATING, INDEX_STILL_UPDATING, "1 conversation could not be read.", "15 conversations could not be read."] {
        let translated = say(text);
        assert!(translated != text && translated.chars().any(|c| ('가'..='힣').contains(&c)), "{text} => {translated}");
        assert!(!translated.contains("conversation") && !translated.contains("index"), "{text} => {translated}");
    }
}

// 2. Automatic re-query once when updating/late

#[test]
fn updating_index_automatically_requeries_once_after_retry_ticks() {
    let dir = Scratch::new("words-auto-retry");
    let first = reply_with(vec![], 0, None, json!(["chats: the newest 40 were read, the older ones by title only"]), json!({"state": "building", "ready": true, "covered": 50}), 0);
    let second = reply_with(vec![hit_json("claude:a", "Stage8 found")], 1, None, json!([]), json!({"state": "fresh", "ready": true, "covered": 80}), 0);
    let (socket, host) = fake_host(&dir, vec![first, second]);
    let mut a = open_window(&socket);
    a.words_ask("stage8");
    assert!(a.words_ref().unwrap().hits.is_empty());
    assert_eq!(a.words_ref().unwrap().retry_at, Some(RETRY_TICKS));
    assert_eq!(a.words_json()["retry_scheduled"], json!(true));
    for _ in 0..RETRY_TICKS - 1 {
        a.ui.ticks += 1;
        a.words_tick();
        assert!(a.words_ref().unwrap().hits.is_empty(), "must not retry before RETRY_TICKS");
    }
    a.ui.ticks += 1;
    a.words_tick();
    assert_eq!(a.words_ref().unwrap().hits.len(), 1);
    assert_eq!(a.words_ref().unwrap().hits[0].handle, "claude:a");
    assert_eq!(a.words_ref().unwrap().index_state, IndexState::Ready);
    assert_eq!(a.words_ref().unwrap().retry_at, None);
    let asked = host.join().unwrap();
    assert_eq!(asked, [json!({"op": "find.words", "query": "stage8", "limit": 6}), json!({"op": "find.words", "query": "stage8", "limit": 6})]);
}

#[test]
fn auto_retry_runs_at_most_once_even_when_index_stays_updating() {
    let dir = Scratch::new("words-auto-retry-once");
    let updating = reply_with(vec![], 0, None, json!(["chats: time"]), json!({"state": "partial", "ready": true, "late": 2}), 0);
    let (socket, host) = fake_host(&dir, vec![updating.clone(), updating]);
    let mut a = open_window(&socket);
    a.words_ask("stage8");
    for _ in 0..(RETRY_TICKS * 4) {
        a.ui.ticks += 1;
        a.words_tick();
    }
    assert_eq!(host.join().unwrap().len(), 2, "initial query + exactly one automatic retry");
    assert!(a.words_ref().unwrap().retried && a.words_ref().unwrap().retry_at.is_none());
    assert!(body(&a).iter().any(|l| l == INDEX_STILL_UPDATING), "{:?}", body(&a));
}

#[test]
fn a_new_search_cancels_a_pending_auto_retry_from_the_previous_query() {
    let dir = Scratch::new("words-retry-cancel");
    let updating = reply_with(vec![], 0, None, json!(["chats: time"]), json!({"state": "building", "ready": true, "covered": 10}), 0);
    let fresh = reply_with(vec![hit_json("claude:b", "Beta")], 1, None, json!([]), json!({"state": "fresh", "ready": true, "covered": 10}), 0);
    let (socket, host) = fake_host(&dir, vec![updating, fresh]);
    let mut a = open_window(&socket);
    a.words_ask("stage8");
    assert!(a.words_ref().unwrap().retry_at.is_some());
    a.words_ask("beta");
    assert!(a.words_ref().unwrap().retry_at.is_none());
    for _ in 0..(RETRY_TICKS * 2) {
        a.ui.ticks += 1;
        a.words_tick();
    }
    let asked = host.join().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1]["query"], json!("beta"));
    assert_eq!(a.words_ref().unwrap().asked, "beta");
}

// 3. Persisted search state across session switches & background completion

#[test]
fn search_state_persists_query_results_page_focus_and_draft_across_session_switches() {
    let dir = Scratch::new("words-persist");
    let page1 = reply_with(vec![hit_json("claude:a", "First")], 3, Some("claude:a"), json!([]), json!({"state": "fresh", "ready": true}), 0);
    let page2 = reply_with(vec![hit_json("claude:b", "Second"), hit_json("codex:c", "Third")], 2, None, json!([]), json!({"state": "fresh", "ready": true}), 0);
    let (socket, host) = fake_host(&dir, vec![page1, page2]);
    let mut a = app(1.0, false);
    a.socket = socket;
    a.ui.fixed_now = Some(NOW);
    a.session = "session-s1".into();
    a.ed.put("session s1 draft");

    a.words_toggle();
    a.words_ask("stage8");
    assert!(a.words_press(&Key::Named(NamedKey::PageDown), false));
    assert!(a.words_press(&Key::Named(NamedKey::ArrowDown), false));
    assert!(a.words_press(&Key::Named(NamedKey::ArrowDown), false));
    assert_eq!(a.words_ref().unwrap().focus, Some(1));
    a.ed.set("stage9 draft".into());

    // Switch away to another session (hide closes the panel and parks session-s1's draft, never the search draft).
    a.hide();
    assert!(a.ui.panel.is_none());
    a.ed.resume("session-s1");
    assert_eq!(a.ed.text(), "session s1 draft", "session draft restored intact");
    a.ed.park("session-s1", "");
    a.session = "session-s2".into();
    a.ed.set("session s2 draft".into());

    // Reopen Search from session-s2: everything is right where we left it.
    a.words_toggle();
    let w = a.words_ref().unwrap();
    assert_eq!((w.asked.as_str(), w.trail.len(), w.hits.len(), w.hits[1].handle.as_str(), w.focus), ("stage8", 2, 2, "codex:c", Some(1)));
    assert_eq!(a.ed.text(), "stage9 draft", "unsubmitted search draft restored");

    // Closing Search restores session-s2's own draft.
    a.words_toggle();
    assert_eq!(a.ed.text(), "session s2 draft");
    assert_eq!(host.join().unwrap().len(), 2);
}

#[test]
fn in_flight_search_completes_into_persisted_state_while_panel_is_closed_or_another_panel_is_open() {
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(NOW);
    a.words_toggle();
    {
        let w = a.words_mut().unwrap();
        w.asked = "stage8".into();
        w.trail = vec![None];
        w.pending = 42;
    }
    // User closes Search and opens another panel before the host replies.
    a.panel_close();
    a.panel_open(Step::Rename);
    let reply = reply_with(vec![hit_json("claude:bg", "Background hit")], 1, None, json!([]), json!({"state": "fresh", "ready": true}), 2);
    a.on_words_async(42, reply);

    // Reopening Search shows the completed result immediately.
    a.words_toggle();
    let w = a.words_ref().unwrap();
    assert_eq!((w.pending, w.asked.as_str(), w.matched, w.hits.len(), w.unreadable), (0, "stage8", 1, 1, 2));
    assert_eq!(w.hits[0].handle, "claude:bg");
}

#[test]
fn auto_retry_also_runs_while_search_panel_is_closed_so_fresh_results_await_return() {
    let dir = Scratch::new("words-bg-retry");
    let first = reply_with(vec![], 0, None, json!(["chats: time"]), json!({"state": "building", "ready": true, "covered": 30}), 0);
    let second = reply_with(vec![hit_json("claude:ready", "Ready after retry")], 1, None, json!([]), json!({"state": "fresh", "ready": true, "covered": 35}), 0);
    let (socket, host) = fake_host(&dir, vec![first, second]);
    let mut a = open_window(&socket);
    a.words_ask("stage8");
    a.panel_close(); // user switched to a session while index was updating
    for _ in 0..RETRY_TICKS {
        a.ui.ticks += 1;
        a.words_tick();
    }
    a.words_toggle();
    let w = a.words_ref().unwrap();
    assert_eq!((w.hits.len(), w.index_state), (1, IndexState::Ready));
    assert_eq!(w.hits[0].handle, "claude:ready");
    assert_eq!(host.join().unwrap().len(), 2);
}

#[test]
fn search_state_is_isolated_per_target_computer() {
    let dir = Scratch::new("words-per-host");
    let local_reply = reply_with(vec![hit_json("claude:local", "Local hit")], 1, None, json!([]), json!({"state": "fresh", "ready": true}), 0);
    let (socket, host) = fake_host(&dir, vec![local_reply]);
    let mut a = open_window(&socket);
    a.words_ask("stage8");
    a.panel_close();

    // Switch sidebar to remote host: Search starts fresh for gpu-box.
    a.ui.sidebar.ssh_host = Some("gpu-box".into());
    a.words_toggle();
    assert_eq!(a.words_ref().unwrap().there.as_deref(), Some("gpu-box"));
    assert!(a.words_ref().unwrap().trail.is_empty());
    assert!(body(&a).iter().any(|l| l.contains("the chats kept on gpu-box")), "{:?}", body(&a));
    a.panel_close();

    // Switch back to this machine: local search state is still preserved.
    a.ui.sidebar.ssh_host = None;
    a.words_toggle();
    assert_eq!(a.words_ref().unwrap().asked, "stage8");
    assert_eq!(a.words_ref().unwrap().hits[0].handle, "claude:local");
    assert_eq!(host.join().unwrap().len(), 1);
}

#[test]
fn the_sort_that_was_chosen_is_kept_for_each_computer_and_the_automatic_second_question_asks_for_it_too() {
    let dir = Scratch::new("words-sort-kept");
    let updating = reply_with(vec![], 0, None, json!([]), json!({"state": "building", "ready": true, "covered": 50}), 0);
    let fresh = reply_with(vec![hit_json("claude:a", "Stage8")], 1, None, json!([]), json!({"state": "fresh", "ready": true}), 0);
    let (socket, host) = fake_host(&dir, vec![updating, fresh]);
    let mut a = open_window(&socket);
    a.words_sort(Some(Sort::Between), false);
    a.words_ask("stage8");
    a.words_toggle();
    a.ui.sidebar.ssh_host = Some("gpu-box".into());
    a.words_toggle();
    assert_eq!(a.words_json()["sort"], "all", "another computer has a state of its own");
    a.words_toggle();
    for _ in 0..RETRY_TICKS {
        a.ui.ticks += 1;
        a.words_tick();
    }
    a.ui.sidebar.ssh_host = None;
    a.words_toggle();
    assert_eq!((a.words_json()["sort"].as_str(), a.words_ref().unwrap().hits.len(), body(&a)[0].as_str()), (Some("between"), 1, "  All  Main  [ Between agents ]  Sub-agents"));
    assert!(host.join().unwrap().iter().all(|r| r["sorts"] == json!(["between"])));
}
