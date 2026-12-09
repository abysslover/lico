//! Tests of the changed answer and of the amend (M27-P04, D13, `revise.rs`): the history is kept, only a session that was told is to hear of a change, changes fold into one line, an unticked change leaves the
//! delivery alone, and the asker's amend reopens the card without telling the asker. Each test works in a temporary folder of its own.

use super::cards::Ask;
use super::db_tests::scratch;
use super::view::answers_view;
use super::*;

const YES_NO: &str = r#"[{"id":"A","text":"yes"},{"id":"B","text":"no"},{"id":"C","text":"later"}]"#;

fn board() -> Board {
    Board::open(&scratch().join("board.sqlite")).unwrap()
}

fn answered_and_told(b: &mut Board) -> i64 {
    let id = b.ask(&Ask { title: "Deploy?", options: YES_NO, asker: "s1", ..Ask::default() }).unwrap().0.id;
    b.answer(id, "B", "", "window").unwrap();
    b.delivery_told(id, 1_000, false, true).unwrap();
    id
}

fn events(b: &Board) -> Vec<String> {
    b.conn.prepare("SELECT kind FROM events ORDER BY seq").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
}

#[test]
fn a_changed_answer_is_a_new_row_of_the_same_card_and_the_earlier_ones_stay_readable() {
    let mut b = board();
    let id = answered_and_told(&mut b);
    let before = b.card_get(id).unwrap();
    let changed = b.change(id, "C", "after the 3rd", true, "window").unwrap();
    assert_eq!((changed.state.as_str(), changed.ver), ("answered", before.ver + 1), "the card's version rises and the card stays answered");
    let now = b.answer_get(id).unwrap();
    assert_eq!((now.option.as_str(), now.note.as_str(), now.rev, now.tell, now.by.as_str()), ("C", "after the 3rd", 2, true, "window"));
    let all = b.answers_of(id).unwrap();
    assert_eq!(all.iter().map(|a| (a.option.as_str(), a.rev)).collect::<Vec<_>>(), [("B", 1), ("C", 2)], "the first answer is still there, oldest first");
    assert_eq!(b.counts().unwrap().answers, 2);
    assert!(b.conn.execute("UPDATE answers SET option = 'A'", []).is_err(), "the history cannot be rewritten");
    assert_eq!(events(&b).last().map(String::as_str), Some("card.answer_changed"));
}

#[test]
fn only_an_answered_card_is_changed_and_the_answer_is_checked_like_the_first_one() {
    let mut b = board();
    let id = b.ask(&Ask { title: "Deploy?", options: YES_NO, asker: "s1", ..Ask::default() }).unwrap().0.id;
    assert_eq!(b.change(id, "A", "", true, "window").err(), Some(Error::Refused("not_answered")), "an open card is answered, not changed");
    assert_eq!(b.change(99, "A", "", true, "window").err(), Some(Error::NotFound));
    b.answer(id, "B", "", "window").unwrap();
    for (option, note, said) in [("Z", "", "bad_option"), ("other", "", "note_needed"), ("", "", "bad_answer")] {
        assert_eq!(b.change(id, option, note, true, "window").err(), Some(Error::Refused(said)), "{option:?}");
    }
    assert_eq!(b.change(id, "A", "", true, "").err(), Some(Error::Refused("bad_answer")));
    assert_eq!(b.counts().unwrap().answers, 1, "no refused change left a row");
    b.ack(id, "s1", "done").unwrap();
    assert_eq!(b.change(id, "A", "", true, "window").err(), Some(Error::Refused("not_changeable")), "a card the asker finished is not changed");
}

#[test]
fn a_change_of_a_told_delivery_is_due_once_and_changes_before_the_telling_fold_into_one() {
    let mut b = board();
    let id = answered_and_told(&mut b);
    assert!(!b.delivery_get(id).unwrap().change_due);
    b.change(id, "C", "", true, "window").unwrap();
    b.change(id, "A", "", true, "window").unwrap();
    let d = b.delivery_get(id).unwrap();
    assert_eq!((d.change_due, d.told_option.as_str(), d.told), (true, "B", 1), "the session still knows B: the line will say was B, now A, whatever came between");
    assert_eq!(b.deliveries_live().unwrap().len(), 1, "the tick looks at it again");
    let told = b.delivery_change_told(id, 2_000).unwrap();
    assert_eq!((told.change_due, told.told_option.as_str(), told.told, told.last_told_at), (false, "A", 2, 2_000));
    assert!(b.deliveries_live().unwrap().is_empty());
    assert_eq!(b.delivery_change_told(id, 3_000).err(), Some(Error::Refused("wrong_state")), "a line is told once");
    b.change(id, "B", "", true, "window").unwrap();
    assert_eq!(b.delivery_get(id).unwrap().told_option, "A", "and the next change is told against what the session was told last");
}

#[test]
fn a_change_the_person_did_not_want_told_leaves_the_delivery_alone_and_is_marked() {
    let mut b = board();
    let id = answered_and_told(&mut b);
    let before = b.delivery_get(id).unwrap();
    b.change(id, "C", "told in the chat", false, "window").unwrap();
    assert_eq!(b.delivery_get(id).unwrap(), before, "not touched");
    assert!(b.deliveries_live().unwrap().is_empty(), "nothing for the tick to do");
    let (stands, earlier, revision, untold) = answers_view(&b.answers_of(id).unwrap(), false);
    assert_eq!((stands["option"].clone(), earlier.len(), revision, untold), ("C".into(), 1, 2, true), "the card says: changed, the session was not told");
    b.change(id, "A", "", true, "window").unwrap();
    assert!(b.delivery_get(id).unwrap().change_due, "a later change that is to be told is told against what the session was told by the host");
}

#[test]
fn a_change_before_the_first_telling_is_no_second_delivery_the_first_telling_carries_the_newest_answer() {
    let mut b = board();
    let id = b.ask(&Ask { title: "Deploy?", options: YES_NO, asker: "s1", ..Ask::default() }).unwrap().0.id;
    b.answer(id, "B", "", "window").unwrap();
    b.change(id, "C", "", true, "window").unwrap();
    let d = b.delivery_get(id).unwrap();
    assert_eq!((d.state.as_str(), d.told, d.change_due), ("pending", 0, false), "nothing was told, so nothing is a change");
    let told = b.delivery_told(id, 5, false, true).unwrap();
    assert_eq!((told.told_option.as_str(), told.change_due), ("C", false), "the one telling says what stands");
    assert_eq!(events(&b).iter().filter(|k| *k == "delivery.told").count(), 1);
}

#[test]
fn an_amend_reopens_an_answered_card_for_its_asker_only_and_keeps_the_earlier_answer() {
    let mut b = board();
    let id = answered_and_told(&mut b);
    assert_eq!(b.amend(id, "s2", "wrong tests").err(), Some(Error::Refused("not_asker")));
    for note in ["", "   ", &"x".repeat(501)] {
        assert_eq!(b.amend(id, "s1", note).err(), Some(Error::Refused("bad_note")), "{} bytes", note.len());
    }
    assert_eq!(b.amend(99, "s1", "x").err(), Some(Error::NotFound));
    b.change(id, "C", "", true, "window").unwrap(); // a change that waits to be told is moot once the card is taken back
    let card = b.amend(id, "s1", "the tests I read were old").unwrap();
    assert_eq!((card.state.as_str(), card.amended_by.as_str(), card.amend_note.as_str()), ("open", "s1", "the tests I read were old"));
    assert_eq!(b.answer_get(id).err(), Some(Error::NotFound), "no answer stands while the card is open");
    assert_eq!(b.answers_of(id).unwrap().len(), 2, "but both are in the history");
    let (stands, earlier, revision, _) = answers_view(&b.answers_of(id).unwrap(), true);
    assert_eq!((stands.is_null(), earlier.len(), revision), (true, 2, 2));
    assert!(!b.delivery_get(id).unwrap().change_due, "the amend is not told to the asker, and neither is the change it overtook");
    assert_eq!(events(&b).last().map(String::as_str), Some("card.amended"));
    assert_eq!(b.amend(id, "s1", "again").err(), Some(Error::Refused("not_answered")), "an open card has nothing to amend");
    assert_eq!(b.ack(id, "s1", "seen").err(), Some(Error::Refused("not_answered")), "and nothing to acknowledge until it is answered again");
}

#[test]
fn a_closed_card_is_not_amended_and_an_asker_with_too_many_open_cards_cannot_reopen_one() {
    let mut b = board();
    let id = answered_and_told(&mut b);
    b.ack(id, "s1", "done").unwrap();
    assert_eq!(b.amend(id, "s1", "x").err(), Some(Error::Refused("not_amendable")));
    let id = b.ask(&Ask { title: "again", options: YES_NO, asker: "s1", ..Ask::default() }).unwrap().0.id;
    b.answer(id, "A", "", "window").unwrap();
    for n in 0..cards::MAX_OPEN_PER_ASKER {
        b.ask(&Ask { title: &format!("open {n}"), options: YES_NO, asker: "s1", ..Ask::default() }).unwrap();
    }
    assert_eq!(b.amend(id, "s1", "x").err(), Some(Error::Refused("too_many_open")));
}

#[test]
fn the_card_answered_again_after_an_amend_is_told_as_a_change_when_it_was_told_before_and_whole_when_it_was_not() {
    let mut b = board();
    let told = answered_and_told(&mut b);
    b.amend(told, "s1", "wrong input").unwrap();
    b.answer(told, "A", "now with the right input", "window").unwrap();
    let d = b.delivery_get(told).unwrap();
    assert_eq!((d.change_due, d.told_option.as_str(), d.state.as_str(), d.told), (true, "B", "told", 1), "one line: was B, now A; not the card again");
    let id = b.ask(&Ask { title: "never told", options: YES_NO, asker: "s1", ..Ask::default() }).unwrap().0.id;
    b.answer(id, "B", "", "window").unwrap();
    b.delivery_wait(id, 5).unwrap();
    b.amend(id, "s1", "before it was told").unwrap();
    assert_eq!(b.waiting_not_shown("k/1", 10).unwrap().len(), 0, "an open card has no answer to show to a new session");
    b.answer(id, "C", "", "window").unwrap();
    let d = b.delivery_get(id).unwrap();
    assert_eq!((d.change_due, d.state.as_str(), d.told), (false, "waiting", 0), "the first telling of this card carries the newest answer, whole, once");
    assert_eq!(b.waiting_not_shown("k/2", 10).unwrap()[0].1.option, "C");
    assert_eq!(b.answer_get(id).unwrap().option, "C");
}
