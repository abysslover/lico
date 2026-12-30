//! A lost login in the window (`M25-P23b`): which accounts are lost, which session the sign-in screen opens for by itself, and where the screen returns to. The host is not there: the accounts the
//! open panel holds are put in by hand, and the sign-in that cannot start says so on the screen, which is enough to see the screen and where it came from.

use serde_json::json;

use super::super::scroll_oracle::app;
use super::*;

fn row(session: &str, account: &str, issue: &str, state: &str) -> Row {
    Row { session: session.into(), provider: "claude".into(), account: account.into(), issue: issue.into(), state: state.into(), ..Default::default() }
}

fn lost(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|s| s.to_string()).collect()
}

/// A window with the accounts screen open on one Claude account `a1`.
fn with_account() -> App {
    let mut a = app(1.0, false);
    a.panel_open(Step::Accounts);
    a.ui.panel.as_mut().unwrap().accounts = vec![("a1".into(), "claude".into(), "Work".into(), true)];
    a
}

#[test]
fn only_an_account_the_host_says_is_signed_out_is_lost_not_one_it_does_not_know_nor_one_that_is_signed_in() {
    let mut a = app(1.0, false);
    a.signin_note_accounts(&[
        json!({"account": "out", "signed_in": false}),
        json!({"account": "in", "signed_in": true}),
        json!({"account": "unknown", "signed_in": null}),
        json!({"account": "silent"}),
    ]);
    assert_eq!(a.ui.signin.signed_out, lost(&["out"]));
    assert_eq!([a.signin_lost("out"), a.signin_lost("in"), a.signin_lost("unknown"), a.signin_lost("silent"), a.signin_lost("")], [true, false, false, false, false]);
    a.signin_note_accounts(&[json!({"account": "out", "signed_in": true})]);
    assert!(a.ui.signin.signed_out.is_empty(), "the next list replaces the last: signed in again, no longer lost");
}

#[test]
fn an_account_whose_session_just_failed_because_of_the_login_is_lost_before_the_host_has_said_so_and_another_issue_is_not() {
    let mut a = app(1.0, false);
    a.ui.rows = vec![row("s1", "a1", "authentication_failed", "running"), row("s2", "a2", "rate_limit", "running"), row("s3", "", "authentication_failed", "running")];
    a.ui.rows.push(row("s4", "native-claude", "authentication_failed", "running"));
    assert!(!a.signin_lost("native-claude"), "the person's own login has no key: there is no account of Lico to renew");
    assert_eq!([a.signin_lost("a1"), a.signin_lost("a2"), a.signin_lost("")], [true, false, false], "a rate limit is no lost login, and a session with no account has nothing to sign in to");
}

#[test]
fn the_screen_opens_by_itself_only_for_the_session_in_front_that_failed_because_of_the_login_and_has_an_account_of_lico() {
    let rows = vec![
        row("front", "a1", "authentication_failed", "running"),
        row("back", "a2", "authentication_failed", "running"),
        row("own", "", "authentication_failed", "running"),
        row("native", "native-claude", "authentication_failed", "running"),
        Row { native: "Native (~/.claude)".into(), ..row("home", "x", "authentication_failed", "running") },
        row("limited", "a3", "rate_limit", "running"),
        row("gone", "a4", "authentication_failed", "exited"),
    ];
    let none = lost(&[]);
    assert_eq!(watch_target(&rows, "front", &none, false), Some(("front".into(), "a1".into())));
    for (front, why) in [("own", "no account of Lico: nothing to sign in to"), ("native", "the person's own login is not signed in to from here"), ("home", "a session that runs in the provider's own home"), ("limited", "another issue"), ("gone", "an ended session"), ("nowhere", "no such session")] {
        assert_eq!(watch_target(&rows, front, &none, false), None, "{why}");
    }
    assert_eq!(watch_target(&rows, "back", &none, false), Some(("back".into(), "a2".into())), "switched to: it opens then");
    assert_eq!(watch_target(&rows, "front", &none, true), None, "a screen that is open is not taken over");
    assert_eq!(watch_target(&rows, "front", &lost(&["front"]), false), None, "once for each failure: Esc left it");
}

#[test]
fn a_session_whose_issue_is_gone_leaves_the_set_so_that_a_later_failure_opens_the_screen_again() {
    let mut a = app(1.0, false);
    a.session = "front".into();
    a.ui.signin.opened_for = lost(&["front", "other"]);
    a.ui.rows = vec![row("front", "a1", "authentication_failed", "running"), row("other", "a2", "", "running")];
    a.signin_watch(); // the screen was opened for `front` already: nothing opens, and `other` has no issue any more
    assert_eq!(a.ui.signin.opened_for, lost(&["front"]));
    assert!(a.ui.panel.is_none());
    a.ui.rows = vec![row("front", "a1", "", "running")];
    a.signin_watch();
    assert!(a.ui.signin.opened_for.is_empty(), "signed in again: the next failure is a new one");
}

#[test]
fn the_screen_of_an_account_is_its_sign_in_and_remembers_where_to_return_to() {
    let mut a = with_account();
    a.signin_enter("a1", Back::Place);
    let p = a.ui.panel.as_ref().unwrap();
    assert_eq!((p.step, p.account.as_str(), p.provider.as_str(), p.back), (Step::Login, "a1", "claude", Some(Back::Place)));
    assert_eq!(a.signin_json()["back"], json!("place"));
    let mut gone = with_account();
    gone.signin_enter("removed", Back::Place);
    assert!(gone.ui.panel.is_none(), "an account the host does not list opens no screen");
}

#[test]
fn a_click_on_the_key_returns_to_the_list_when_it_came_from_the_list_and_to_the_place_otherwise() {
    assert_eq!(back_of_click(Some(Step::Accounts)), Back::Accounts);
    for step in [None, Some(Step::Actions), Some(Step::NewSession), Some(Step::Login)] {
        assert_eq!(back_of_click(step), Back::Place, "{step:?}");
    }
    let mut a = with_account();
    assert!(!a.signin_click(&Action::Allow), "another action is not taken");
    assert!(a.signin_click(&Action::SignIn("removed".into())), "the key is taken, and an account that is gone opens no screen");
    assert!(a.ui.panel.is_none());
}

#[test]
fn a_finished_sign_in_returns_to_the_place_or_to_the_list_and_a_screen_that_a_lost_login_did_not_open_is_left_alone() {
    let mut plain = with_account();
    plain.ui.panel.as_mut().unwrap().step = Step::Login;
    plain.ui.panel.as_mut().unwrap().account = "a1".into();
    assert!(!plain.signin_done(), "a sign-in the person asked for on the account's page keeps its own way back");
    assert!(plain.ui.panel.is_some());

    let mut place = with_account();
    place.signin_enter("a1", Back::Place);
    place.ui.signin.signed_out = lost(&["a1", "a2"]);
    assert!(place.signin_done());
    assert!(place.ui.panel.is_none(), "the screen closes: what was in front is in front again");
    assert_eq!(place.ui.flash.as_deref(), Some("Signed in."));
    assert_eq!(place.ui.signin.signed_out, lost(&["a2"]), "the account is no longer lost, the other one still is");
    assert_eq!((place.signin_mark("a1"), place.signin_mark("a2")), (Mark::In, Mark::Lost), "the key of the account is green at once (M25-P25), the other one is still red");

    let mut list = with_account();
    list.signin_enter("a1", Back::Accounts);
    assert!(list.signin_done());
    let p = list.ui.panel.as_ref().unwrap();
    assert_eq!((p.step, p.back, p.notice.as_str()), (Step::Accounts, None, "Signed in."));
}

#[test]
fn esc_on_the_screen_a_lost_login_opened_goes_back_and_ends_the_sign_in_and_any_other_esc_is_the_usual_one() {
    let mut place = with_account();
    place.signin_enter("a1", Back::Place);
    assert!(place.signin_escape());
    assert!(place.ui.panel.is_none());

    let mut list = with_account();
    list.signin_enter("a1", Back::Accounts);
    assert!(list.signin_escape());
    assert_eq!(list.ui.panel.as_ref().map(|p| (p.step, p.back)), Some((Step::Accounts, None)));

    let mut plain = with_account();
    plain.ui.panel.as_mut().unwrap().step = Step::Login;
    assert!(!plain.signin_escape(), "a sign-in with no way back of its own: the usual Esc");
    let mut elsewhere = with_account();
    elsewhere.ui.panel.as_mut().unwrap().back = Some(Back::Place);
    assert!(!elsewhere.signin_escape(), "only the sign-in screen is left this way");
    assert!(!app(1.0, false).signin_escape(), "no screen, nothing to leave");
}

#[test]
fn the_key_of_a_login_is_green_when_the_host_says_signed_in_red_when_lost_and_none_when_not_known_or_when_there_is_no_account_of_licos() {
    let mut a = app(1.0, false);
    a.signin_note_accounts(&[
        json!({"account": "out", "signed_in": false}),
        json!({"account": "in", "signed_in": true}),
        json!({"account": "unknown", "signed_in": null}),
        json!({"account": "silent"}),
        json!({"account": lico_host::native::CLAUDE_ID, "signed_in": true}),
        json!({"account": "", "signed_in": true}),
    ]);
    let marks: Vec<Mark> = ["out", "in", "unknown", "silent", "", lico_host::native::CLAUDE_ID, lico_host::native::CODEX_ID].iter().map(|id| a.signin_mark(id)).collect();
    assert_eq!(marks, [Mark::Lost, Mark::In, Mark::None, Mark::None, Mark::None, Mark::None, Mark::None], "the person's own login and a session with no account have no key, whatever the host says");
    a.signin_note_accounts(&[json!({"account": "in", "signed_in": false})]);
    assert_eq!((a.signin_mark("in"), a.signin_mark("out")), (Mark::Lost, Mark::None), "the next list replaces the last: no longer signed in is lost, an account no longer listed has no key");
}

#[test]
fn a_login_a_turn_just_failed_on_is_red_although_the_host_still_says_signed_in() {
    let mut a = app(1.0, false);
    a.signin_note_accounts(&[json!({"account": "w", "signed_in": true})]);
    assert_eq!(a.signin_mark("w"), Mark::In);
    a.ui.rows = vec![row("s1", "w", FAILED, "idle")];
    assert_eq!(a.signin_mark("w"), Mark::Lost, "the failed turn is said at once, the host's next answer follows");
    assert_eq!((Mark::None.name(), Mark::In.name(), Mark::Lost.name()), ("", "in", "lost"));
}
