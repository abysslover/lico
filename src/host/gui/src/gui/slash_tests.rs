//! What the list of `/` shows (`M31-P07y`): when it is there, which names in which order, and what Enter does with it.

use serde_json::json;

use super::{first_word, matching, Command};
use crate::gui::scroll_oracle::app;
use crate::gui::App;

fn command(insert: &str, about: &str) -> Command {
    Command { insert: insert.into(), about: about.into(), hint: String::new() }
}

fn names(list: &[Command]) -> Vec<&str> {
    list.iter().map(|c| c.insert.as_str()).collect()
}

#[test]
fn the_word_is_the_first_of_the_draft_with_the_cursor_at_its_end() {
    assert_eq!(first_word("/", 1), Some((1, "/".into())));
    assert_eq!(first_word("/rev", 4), Some((4, "/rev".into())));
    assert_eq!(first_word("$dr more", 3), Some((3, "$dr".into())));
    for (text, cursor) in [("", 0), ("a /rev", 6), ("/review it", 10), ("/review", 3), ("/한", 2)] {
        assert_eq!(first_word(text, cursor), None, "{text:?} at {cursor}");
    }
}

#[test]
fn a_name_that_begins_with_the_word_is_before_one_that_has_it_inside_and_before_one_whose_explanation_has_it() {
    let all = [command("/security-review", "Look for holes"), command("/plan", "Think before a review"), command("/review", "Look at the change"), command("$draw", "Draw")];
    assert_eq!(names(&matching(&all, "/")), ["/security-review", "/plan", "/review", "$draw"], "all of them in the program's order");
    assert_eq!(names(&matching(&all, "/REV")), ["/review", "/security-review", "/plan"]);
    assert_eq!(names(&matching(&all, "/dr")), ["$draw"], "a skill of Codex is found with the sign the person knows");
    assert_eq!(names(&matching(&all, "$")), ["$draw"]);
    assert!(matching(&all, "/usr/x").is_empty(), "a path has no list");
}

fn window(draft: &str) -> App {
    let mut a = app(1.0, false);
    a.ui.enabled = true;
    a.session = "s1".into();
    a.ui.mention.slash.session = "s1".into();
    a.on_slash_async("s1", &json!({"ok": 1, "commands": [{"insert": "/compact", "about": "Make it short", "hint": "<how>"}, {"insert": "/exit", "about": "Leave", "hint": ""}, {"insert": "/review", "about": "", "hint": ""}]}));
    a.ed.put(draft);
    a
}

fn shown(a: &App) -> Vec<String> {
    a.mention_candidates().map_or_else(Vec::new, |(_, _, _, list)| list.into_iter().map(|c| c.display).collect())
}

#[test]
fn the_popup_has_licos_own_names_and_those_of_the_program_once_each() {
    let a = window("/");
    assert_eq!(shown(&a), ["/rename <name>", "/exit", "/compact <how>", "/review"], "no model to change here: those two are left out");
    assert!(shown(&window("hello /")).is_empty());
    assert!(shown(&window("/tmp/a.txt")).is_empty());
    let mut other = window("/");
    other.session = "s2".into();
    assert_eq!(shown(&other), ["/rename <name>", "/exit"], "the names of one conversation are not another's");
    other.on_slash_async("s2", &json!({"ok": 1, "commands": [{"insert": "/late", "about": "", "hint": ""}]}));
    assert_eq!(shown(&other).len(), 2, "an answer for a conversation that was not asked about is not taken");
}

#[test]
fn enter_writes_the_marked_name_and_the_whole_name_is_sent_as_it_is() {
    let first = |a: &App| a.mention_candidates().unwrap().3[a.ui.mention.sel].clone();
    let mut a = window("/com");
    assert!(a.slash_enter_writes("/com", &first(&a)));
    assert!(a.complete_mention_index(0));
    assert_eq!(a.ed.text(), "/compact ");
    assert!(shown(&a).is_empty(), "the name is written: the list has gone");
    let a = window("/compact");
    assert!(!a.slash_enter_writes("/compact", &first(&a)));
    let mut a = window("/pac");
    assert!(!a.slash_enter_writes("/pac", &first(&a)), "a line that only has it inside is written when the person marked it");
    a.ui.mention.sel = 1;
    assert!(a.slash_enter_writes("/pac", &a.mention_candidates().unwrap().3[0]));
}

#[test]
fn the_name_that_is_written_whole_comes_first_and_the_mark_goes_back_with_every_other_word() {
    let mut a = window("/review");
    a.on_slash_async("s1", &json!({"ok": 1, "commands": [{"insert": "/review-pr", "about": "", "hint": ""}, {"insert": "/review", "about": "", "hint": ""}]}));
    assert_eq!(shown(&a), ["/review", "/review-pr"], "Enter sends what was written, not a longer name");
    let first = a.mention_candidates().unwrap().3[0].clone();
    assert!(!a.slash_enter_writes("/review", &first));
    let mut a = window("/");
    a.mark_for(0, "/");
    a.ui.mention.sel = 3;
    a.mark_for(0, "/");
    assert_eq!(a.ui.mention.sel, 3, "the same word: the person's mark stays");
    a.mark_for(0, "/c");
    assert_eq!(a.ui.mention.sel, 0);
}

#[test]
fn the_names_are_asked_for_again_when_the_next_conversation_also_has_a_draft_that_begins_so() {
    let mut a = window("/");
    a.slash_look();
    a.session = "s2".into();
    a.slash_look();
    a.on_slash_async("s2", &json!({"ok": 1, "commands": [{"insert": "/late", "about": "", "hint": ""}]}));
    assert!(shown(&a).contains(&"/late".to_string()));
}
