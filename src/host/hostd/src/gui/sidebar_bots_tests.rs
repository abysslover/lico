//! Tests of the Bots tab (`M27-P04`): the order of its lines, the marks, the words of a missing folder, and the click.
use super::*;

fn bot(session: &str, cwd: &str, name: &str, at: u64, state: &str) -> Row {
    Row { session: session.into(), bot: format!("{session:0<12}"), cwd: cwd.into(), name: name.into(), last_active_at: at, state: state.into(), ..Default::default() }
}

#[test]
fn the_most_recently_connected_bot_of_a_folder_is_on_top_and_the_global_ones_come_after_all_of_them() {
    let rows = vec![bot("a", "/w/old", "", 10, "running"), bot("g", "", "Notes", 99, "running"), bot("b", "/w/new", "", 50, "running"), Row { session: "plain".into(), cwd: "/w/x".into(), ..Default::default() }, Row { session: "bots_place".into(), last_active_at: 5, ..Default::default() }, Row { session: "llm".into(), provider: "local".into(), ..Default::default() }];
    let got: Vec<(String, bool)> = lines(&rows, &[]).into_iter().map(|l| (l.session, l.global)).collect();
    assert_eq!(got, [("b".to_string(), false), ("a".to_string(), false), ("g".to_string(), true), ("bots_place".to_string(), true)], "a session in a folder that is no Bot, and a Local LLM session, are no line; a session of the Bots place is a global Bot; global after the folders, each group newest first");
}

#[test]
fn a_line_has_the_name_or_bot_the_end_of_the_path_and_a_mark() {
    let mut blocked = bot("c", "/w/third", "Lib", 3, "running");
    blocked.approvals = vec![(1, "x".into())];
    let rows = vec![bot("a", "/w/one/", "", 5, "running"), bot("b", "/w/two", "", 4, "idle"), blocked, bot("d", "/w/four", "", 2, "running")];
    let got = lines(&rows, &["/w/four".to_string()]);
    let read: Vec<(String, String, &str)> = got.into_iter().map(|l| (l.name, l.place, l.mark)).collect();
    assert_eq!(
        read,
        [("Bot".into(), "one".into(), "running"), ("Bot".into(), "two".into(), "resting"), ("Lib".into(), "third".into(), "blocked"), ("Bot".into(), "folder missing".into(), "running")]
    );
}

#[test]
fn a_stalled_bot_or_one_that_asks_is_blocked_and_a_bot_on_another_machine_is_not_listed() {
    let mut stalled = bot("s", "/w/s", "", 1, "running");
    stalled.stalled = true;
    let mut asking = bot("q", "/w/q", "", 1, "running");
    asking.asks = vec![4];
    let mut far = bot("f", "/w/f", "", 1, "running");
    far.ssh_host = "other".into();
    let got = lines(&[stalled, asking, far], &[]);
    assert_eq!(got.iter().map(|l| (l.session.as_str(), l.mark)).collect::<Vec<_>>(), [("q", "blocked"), ("s", "blocked")]);
}
