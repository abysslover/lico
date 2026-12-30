//! The contract of `lico-board` (M28-P03): every public name the host uses, named once, and the invariants that a caller leans on, exercised through the public surface only.
//! A name removed or changed breaks this file in the component, not in the host.

use lico_board::answer::{Answer, Delivery};
use lico_board::cards::{option_ids, Ask, OTHER};
use lico_board::decision_tell::{self as tell, Compaction, Stand, Step};
use lico_board::project;
use lico_board::store::{Card, NewCard, MAX_BODY, MAX_NOTE, MAX_OPTIONS, MAX_TITLE};
use lico_board::tabs::{Cursor, Row, Tab, TabCounts, MAX_PAGE};
use lico_board::testing::scratch;
use lico_board::{boards_for, release_all, tools_decision, view, Board, Boards, Error};
use lico_os::unix::fs::MetadataExt;

const OPTIONS: &str = r#"[{"id":"A","text":"yes"},{"id":"B","text":"no"}]"#;

fn ask(title: &str) -> Ask<'_> {
    Ask { title, body: "", options: OPTIONS, asker: "s1", ..Default::default() }
}

#[test]
fn the_names_the_host_uses_exist_with_their_shapes() {
    // types and constants
    let _: Option<(Answer, Delivery, Card, Row, TabCounts, Cursor)> = None;
    let _: fn(&str) -> Vec<String> = option_ids;
    assert_eq!(OTHER, "other");
    assert!(MAX_TITLE > 0 && MAX_BODY > 0 && MAX_OPTIONS > 0 && MAX_NOTE > 0 && MAX_PAGE > 0);
    // the board and its set, the free functions of the root
    let _: fn(&std::path::Path) -> Result<Board, Error> = Board::open;
    let _: fn(&std::path::Path) -> Boards = Boards::new;
    let _: fn(&std::path::Path) -> std::sync::Arc<Boards> = boards_for;
    let _: fn() = release_all;
    let _: fn() -> i64 = lico_board::now_ms;
    // the project map
    let _: fn(&std::path::Path) -> Result<Vec<project::Project>, Error> = project::load;
    let _: fn(&std::path::Path, &std::path::Path) -> Result<project::Project, Error> = project::for_folder;
    let _: fn(&str) -> bool = project::valid_id;
    // the views, the tabs, the tool and the telling
    let _: fn(&Card) -> serde_json::Value = view::card_json;
    let _: fn(&Delivery) -> serde_json::Value = view::delivery_json;
    let _: fn(&str) -> Option<Tab> = Tab::parse;
    let _: fn(&str) -> Option<Cursor> = Cursor::parse;
    let _: fn(&mut Board, &str, &serde_json::Map<String, serde_json::Value>) -> Result<String, String> = tools_decision::run;
    let _: fn(&Delivery, Stand, bool) -> Step = tell::plan;
    let _: fn(i64, i64, bool, bool) -> Compaction = tell::compaction;
    let _: fn(&str, &[(Card, Answer)]) -> String = tell::waiting_text;
    assert!(tell::MAX_WAITING > 0);
    let _ = NewCard { id: None, expect_ver: None, title: "t", body: "", options: "[]", asker: "s" };
}

#[test]
fn a_board_is_owner_only_and_a_card_goes_from_ask_to_answer_to_told() {
    let dir = scratch();
    let path = dir.join("boards").join("a").join("board.sqlite");
    let mut board = Board::open(&path).unwrap();
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
    assert_eq!(path.parent().unwrap().metadata().unwrap().mode() & 0o777, 0o700);
    let (card, new) = board.ask(&ask("Deploy?")).unwrap();
    assert!(new);
    assert_eq!(card.state, "open");
    let answered = board.answer(card.id, "A", "go", "window").unwrap();
    assert_ne!(answered.state, "open");
    let delivery = board.delivery_get(card.id).unwrap();
    assert_eq!(delivery.told, 0, "an answer is not told by the board itself; the host does it");
    assert_eq!(tell::plan(&delivery, Stand::Gone, false), Step::Wait);
}

#[test]
fn an_answer_is_never_made_for_a_person_by_a_wrong_option_and_never_twice() {
    let dir = scratch();
    let mut board = Board::open(&dir.join("board.sqlite")).unwrap();
    let card = board.ask(&ask("Which?")).unwrap().0;
    assert!(matches!(board.answer(card.id, "Z", "", "window"), Err(Error::Refused(_))), "an option the card does not offer is refused");
    board.answer(card.id, "B", "", "window").unwrap();
    assert!(matches!(board.answer(card.id, "A", "", "window"), Err(Error::Refused(_))), "a card that is answered is not open any more");
    assert_eq!(board.answer_get(card.id).unwrap().option, "B");
}

#[test]
fn a_write_carries_the_version_it_read() {
    let dir = scratch();
    let mut board = Board::open(&dir.join("board.sqlite")).unwrap();
    let card = board.card_put(&NewCard { id: None, expect_ver: None, title: "Which?", body: "", options: "[]", asker: "s" }).unwrap();
    let again = board.card_put(&NewCard { id: Some(card.id), expect_ver: Some(card.ver + 5), title: "Which now?", body: "", options: "[]", asker: "s" });
    assert!(matches!(again, Err(Error::Stale { .. })), "{again:?}");
    assert_eq!(Error::Stale { current: 1 }.code(), "stale");
    assert_eq!(Error::NotFound.code(), "not_found");
}

#[test]
fn the_boards_of_one_state_folder_are_shared_and_a_change_is_seen_by_the_revision() {
    let state = scratch();
    let boards = boards_for(&state);
    assert!(std::sync::Arc::ptr_eq(&boards, &boards_for(&state)), "one set of boards for each state folder");
    assert!(matches!(boards.with("not a project id", |_| Ok(())), Err(Error::Refused("bad_project"))));
    let id = "abcdefabcdef";
    assert!(project::valid_id(id));
    let seen = boards.rev(id);
    boards.with(id, |b| b.ask(&ask("Which?")).map(|_| ())).unwrap();
    assert_ne!(boards.rev(id), seen, "a use that changed the board raises its revision");
    assert_eq!(boards.wait_change(id, seen, std::time::Duration::from_millis(1)), boards.rev(id), "a change already there answers at once");
    assert_eq!(boards.path(id), state.join("boards").join(id).join("board.sqlite"));
    release_all();
}
