//! The conversations a Bot reads after its directory was moved (`M25-P28d`): those held in its folder or below it, and those held in a folder it worked for before the move (`former`) or below one, except
//! a former folder that another Bot holds now. The fixtures name no real folder of this machine.

use super::tests::{item, terms};
use super::*;
use crate::test_shared::world;

const T0: u64 = 1_795_000_000;

fn later() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

fn bot(n: u8, dir: &str, former: &[&str]) -> Bot {
    Bot { id: format!("{:012x}", n), dir: dir.into(), session: format!("s{:016x}", n), program: "claude".into(), created_at: 1, paused: false, origin: None, pinned_at: 1, former: former.iter().map(|f| f.to_string()).collect() }
}

fn chats() -> Vec<ChatItem> {
    vec![
        item("claude", "new", Some("/work/new"), "needle", T0),
        item("claude", "newer", Some("/work/new/sub"), "needle", T0 - 1),
        item("claude", "old", Some("/work/old"), "needle", T0 - 2),
        item("claude", "older", Some("/work/old/deep/er"), "needle", T0 - 3),
        item("claude", "older_still", Some("/work/older"), "needle", T0 - 4),
        item("claude", "else", Some("/work/elsewhere"), "needle", T0 - 5),
        item("claude", "oldish", Some("/work/oldish"), "needle", T0 - 6),
        item("claude", "none", None, "needle", T0 - 7),
    ]
}

fn handles(items: Vec<ChatItem>) -> Vec<String> {
    items.into_iter().map(|it| it.provider_session).collect()
}

#[test]
fn a_conversation_held_in_a_former_folder_or_below_it_is_the_bots_and_one_held_beside_it_is_not() {
    let former = ["/work/old".to_string(), "/work/older".to_string()];
    assert_eq!(handles(below(chats(), "/work/new", &former)), ["new", "newer", "old", "older", "older_still"], "the folder, the former folders, and what is below each; /work/oldish only begins like /work/old");
    assert_eq!(handles(below(chats(), "/work/new", &[])), ["new", "newer"], "a Bot that never moved reads its folder alone, as before");
    assert_eq!(indices_below(&chats(), "/work/new", &former), [0, 1, 2, 3, 4]);
    assert_eq!(indices_below(&chats(), "/work/new", &[]), [0, 1]);
    assert!(held_in("/work/new", &former, "/work/old/x") && !held_in("/work/new", &former, "/work") && !held_in("/work/new", &former, "/work/oldish"));
}

#[test]
fn a_former_folder_that_another_bot_holds_now_is_that_bots_and_no_longer_the_one_that_left_it() {
    let world = world(&[]);
    let state = state_dir(&world.shared).unwrap().to_path_buf();
    let leaver = bot(1, "/work/new", &["/work/old", "/work/older"]);
    assert_eq!(former_of(&world.shared, &leaver), ["/work/old", "/work/older"], "no record of another Bot: every former folder is still its own");
    bots::add(&state, leaver.clone()).unwrap();
    assert_eq!(former_of(&world.shared, &leaver), ["/work/old", "/work/older"], "its own record does not take its former folders from it");
    bots::add(&state, bot(2, "/work/old", &[])).unwrap();
    assert_eq!(former_of(&world.shared, &leaver), ["/work/older"], "another Bot pinned the folder: the conversations held there are its");
    assert_eq!(former_of(&world.shared, &bot(2, "/work/old", &[])), Vec::<String>::new(), "and the other Bot has no former folders of its own");
}

#[test]
fn the_search_of_a_moved_bot_reaches_the_conversations_of_the_former_folders_and_those_of_no_other_folder() {
    let world = world(&[]);
    let items = chats();
    let tune = HistTuning::host();
    let former = ["/work/old".to_string()];
    let ask = |former: &[String]| search_in_folder(&world.shared, &items, &Ask { dir: Some("/work/new"), former, from: 0, terms: &terms("needle"), limit: 20, deadline: later(), wanted: Wanted::ALL }, &tune, 0);
    let moved = ask(&former);
    let mut found: Vec<&str> = moved.hits.iter().map(|h| h.handle.as_str()).collect();
    found.sort();
    assert_eq!((found, moved.looked), (vec!["claude:new", "claude:newer", "claude:old", "claude:older"], 4), "the new folder and the former one are looked at, and no other");
    let unmoved = ask(&[]);
    assert_eq!((unmoved.matched, unmoved.looked), (2, 2), "without a former folder the search is the folder's alone");
}
