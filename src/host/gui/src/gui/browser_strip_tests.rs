//! The unit tests of the prompt's tab in the strip (`browser_strip.rs`, `M27-P04b`): the browser icon shows a tab at once and the tab goes away with its cross.

use super::browser_strip::PROMPT_TAB;
use super::browser_view::BTab;
use serde_json::json;
use std::sync::Arc;

fn host_tab(id: &str) -> BTab {
    BTab { id: id.into(), local: false, row: json!({"title": "A page"}), seq: 0, frame_seq: 0, png: Vec::new(), image: None, decoded_seq: 0, watching: false, rearm: false, sent: None, inflight: false, inbox: Arc::default(), painted: 0, put_url: String::new(), waiting: false }
}

fn ids(app: &super::App) -> Vec<String> {
    app.browser_strip_entries().into_iter().map(|e| e.0).collect()
}

#[test]
fn the_browser_icon_shows_a_tab_at_once_and_it_is_the_one_in_front() {
    let mut app = super::scroll_oracle::app(1.0, false);
    assert!(ids(&app).is_empty(), "no tab before the icon is pressed");
    app.browser_prompt(false);
    let entries = app.browser_strip_entries();
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!((entries[0].0.as_str(), entries[0].1.as_str(), entries[0].2, entries[0].3), (PROMPT_TAB, "New tab", true, false));
    app.ui.browser.prompt = None;
    app.browser_prompt(true);
    let local = app.browser_strip_entries();
    assert_eq!((local[0].1.as_str(), local[0].3), ("New tab", true), "a local tab says so by the colour of its picture, not by a letter (M29-P22)");
}

#[test]
fn the_prompts_tab_follows_the_host_tabs_and_choosing_another_tab_ends_it() {
    let mut app = super::scroll_oracle::app(1.0, false);
    app.ui.browser.tabs.push(host_tab("b1"));
    app.browser_prompt(false);
    assert_eq!(ids(&app), ["b1", PROMPT_TAB], "the host's tabs first");
    app.browser_activate("b1");
    assert_eq!(ids(&app), ["b1"], "choosing a page leaves the empty prompt");
    assert!(app.browser_strip_entries()[0].2, "and the page is the tab in front");
}

#[test]
fn the_cross_of_the_prompts_tab_sends_nothing_and_brings_the_last_page_forward_or_leaves_the_view_empty() {
    let mut app = super::scroll_oracle::app(1.0, false);
    app.browser_prompt(false);
    app.browser_close_ui(PROMPT_TAB);
    assert!(ids(&app).is_empty() && app.ui.browser.prompt.is_none() && !app.browser_active(), "no tab left and no view");
    app.ui.browser.tabs.push(host_tab("b1"));
    app.browser_prompt(false);
    app.browser_close_ui(PROMPT_TAB);
    assert_eq!(ids(&app), ["b1"]);
    assert_eq!(app.ui.browser.active.as_deref(), Some("b1"), "the last page comes forward");
}

#[test]
fn choosing_the_prompts_tab_again_brings_the_address_row_back() {
    let mut app = super::scroll_oracle::app(1.0, false);
    app.browser_prompt(false);
    app.ui.browser.prompt = Some(false);
    app.session = "s1".into(); // a session came in front: the prompt is still a tab of the strip
    assert!(!app.browser_strip_entries()[0].2, "not in front now");
    app.browser_activate(PROMPT_TAB);
    assert!(app.session.is_empty() && app.browser_strip_entries()[0].2, "in front again");
}
