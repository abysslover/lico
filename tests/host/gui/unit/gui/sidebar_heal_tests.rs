//! The left column asks again for a listing the host did not answer (`M25-P33`). No host listens at the socket of these windows: an asked request fails at once and the answer is
//! `host_unreachable`, which is what a column that asks during the replacement of the host gets.

use crate::gui::scroll_oracle::app;
use crate::gui::App;

fn window(error: Option<&str>) -> App {
    let mut a = app(1.0, false);
    a.socket = "/nonexistent-lico-test/host.sock".into();
    a.ui.sidebar.initialized = true;
    a.ui.sidebar.error = error.map(str::to_string);
    a
}

#[test]
fn a_first_listing_the_host_did_not_answer_is_asked_again_and_a_refusal_is_not() {
    let mut missed = window(Some("host_unreachable"));
    let before = missed.ui.async_seq;
    missed.sidebar_heal();
    assert!(missed.ui.async_seq > before, "the host was not there: the column asks again");
    assert_eq!(missed.ui.sidebar.error.as_deref(), Some("host_unreachable"), "and it still says so while no host answers");
    let mut timed_out = window(Some("host_timeout"));
    let before = timed_out.ui.async_seq;
    timed_out.sidebar_heal();
    assert!(timed_out.ui.async_seq > before, "a host that did not answer in time is asked again too");
    for refusal in ["folder_unreadable", "permission_denied", "not_a_folder"] {
        let mut refused = window(Some(refusal));
        let before = refused.ui.async_seq;
        refused.sidebar_heal();
        assert_eq!((refused.ui.async_seq, refused.ui.sidebar.error.as_deref()), (before, Some(refusal)), "{refusal} is the host's own answer: nothing is asked again");
    }
}

#[test]
fn a_column_that_has_its_listing_a_listing_on_the_way_and_a_window_that_replaces_the_host_ask_nothing() {
    let mut listed = window(Some("host_unreachable"));
    listed.ui.sidebar.cwd = "/srv".into();
    let before = listed.ui.async_seq;
    listed.sidebar_heal();
    assert_eq!(listed.ui.async_seq, before, "a column that shows a folder keeps it, whatever a later call said");
    let mut loading = window(Some("host_unreachable"));
    loading.ui.sidebar.loading = Some("Loading...".into());
    let before = loading.ui.async_seq;
    loading.sidebar_heal();
    assert_eq!(loading.ui.async_seq, before, "one request at a time");
    let mut updating = window(Some("host_unreachable"));
    updating.updating = true;
    let before = updating.ui.async_seq;
    updating.sidebar_heal();
    assert_eq!(updating.ui.async_seq, before, "while this window replaces the host nothing is asked: the new host is attached to by `reconnect`");
    let mut hidden = window(Some("host_unreachable"));
    hidden.ui.menu = false;
    let before = hidden.ui.async_seq;
    hidden.sidebar_heal();
    assert_eq!(hidden.ui.async_seq, before, "no column, nothing to fill");
}

#[test]
fn the_list_of_chats_is_asked_again_when_the_host_was_not_there_and_not_for_another_error() {
    let mut missed = window(None);
    missed.ui.sidebar.chats.error = Some("host_unreachable".into());
    let before = missed.ui.async_seq;
    missed.sidebar_heal();
    assert!(missed.ui.async_seq > before, "the list of Chats is asked again");
    let mut busy = window(None);
    busy.ui.sidebar.chats.error = Some("host_unreachable".into());
    busy.ui.sidebar.chats.loading = true;
    let before = busy.ui.async_seq;
    busy.sidebar_heal();
    assert_eq!(busy.ui.async_seq, before, "not while a request is on the way");
    let mut refused = window(None);
    refused.ui.sidebar.chats.error = Some("That chat is running in another terminal; it cannot be resumed from here. Use the + button for a new session.".into());
    let before = refused.ui.async_seq;
    refused.sidebar_heal();
    assert_eq!(refused.ui.async_seq, before, "an answer of the host is not asked again");
}
