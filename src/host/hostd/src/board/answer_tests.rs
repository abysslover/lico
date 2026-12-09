//! Tests of the answer and the delivery that follows it (M27-P02, `answer.rs`): who may answer with what, the transaction, the counters of the telling that live in the database, and the
//! asker's acknowledgements. Each test works in a temporary folder of its own.

use super::answer::Delivery;
use super::cards::Ask;
use super::db_tests::scratch;
use super::*;

const YES_NO: &str = r#"[{"id":"A","text":"yes"},{"id":"B","text":"no"}]"#;

fn board() -> Board {
    Board::open(&scratch().join("board.sqlite")).unwrap()
}

fn asked(b: &mut Board, asker: &str) -> i64 {
    b.ask(&Ask { title: "Deploy?", body: "", options: YES_NO, asker, ..Ask::default() }).unwrap().0.id
}

fn events(b: &Board) -> Vec<String> {
    b.conn.prepare("SELECT kind FROM events ORDER BY seq").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
}

#[test]
fn an_answer_is_an_option_of_the_card_or_the_persons_own_words_and_nothing_else() {
    let mut b = board();
    let id = asked(&mut b, "s1");
    for (option, note, said) in [("C", "", "bad_option"), ("a", "", "bad_option"), ("other", "", "note_needed"), ("other", "  \n", "note_needed"), ("", "", "bad_answer")] {
        assert_eq!(b.answer(id, option, note, "terminal").err(), Some(Error::Refused(said)), "{option:?} {note:?}");
    }
    assert_eq!(b.answer(id, "A", "", "").err(), Some(Error::Refused("bad_answer")), "who answered must be said");
    assert_eq!(b.answer(id, "A", &"x".repeat(64 * 1024 + 1), "terminal").err(), Some(Error::Refused("bad_answer")));
    assert_eq!((b.counts().unwrap().answers, b.card_get(id).unwrap().state), (0, "open".to_string()), "no refused answer left anything");
    assert_eq!(b.answer(id, "other", "A, but only after the tests", "terminal").unwrap().state, "answered");
    let said = b.answer_get(id).unwrap();
    assert_eq!((said.option.as_str(), said.note.as_str(), said.by.as_str()), ("other", "A, but only after the tests", "terminal"));
}

#[test]
fn an_answer_writes_the_row_the_card_the_delivery_and_the_event_in_one_step_and_only_once() {
    let mut b = board();
    let id = asked(&mut b, "s1");
    let card = b.answer(id, "A", "go", "window").unwrap();
    assert_eq!((card.state.as_str(), card.ver), ("answered", 2));
    let d = b.delivery_get(id).unwrap();
    assert_eq!((d.lineage.as_str(), d.state.as_str(), d.told, d.first_ack_at, d.compacted, d.turns_started), ("s1", "pending", 0, 0, false, 0));
    assert_eq!((d.told_option.as_str(), d.change_due), ("", false), "nothing was told, and no change waits");
    assert!(d.answered_at > 0);
    assert_eq!(events(&b), ["card.made", "card.answered"]);
    assert_eq!(b.answer(id, "B", "", "window").err(), Some(Error::Refused("not_open")));
    assert_eq!(b.answer(99, "A", "", "window").err(), Some(Error::NotFound));
    assert_eq!(b.counts().unwrap().answers, 1);
    assert_eq!(b.answer_get(99).err(), Some(Error::NotFound));
}

#[test]
fn a_withdrawn_card_cannot_be_answered_and_a_card_nobody_asked_waits_for_a_session() {
    let mut b = board();
    let id = asked(&mut b, "s1");
    b.withdraw_own(id, "s1").unwrap();
    assert_eq!(b.answer(id, "A", "", "window").err(), Some(Error::Refused("not_open")));
    let made_by_a_person = b.card_put(&store::NewCard { id: None, expect_ver: None, title: "by hand", body: "", options: YES_NO, asker: "" }).unwrap();
    b.answer(made_by_a_person.id, "A", "", "window").unwrap();
    assert_eq!(b.delivery_get(made_by_a_person.id).unwrap().state, "waiting", "nobody to tell");
}

#[test]
fn the_answer_row_and_the_delivery_cannot_be_altered_or_removed_by_a_statement_of_the_engine() {
    let mut b = board();
    let id = asked(&mut b, "s1");
    b.answer(id, "A", "", "window").unwrap();
    for sql in ["UPDATE answers SET option = 'B'", "DELETE FROM answers", "DELETE FROM deliveries"] {
        let said = b.conn.execute(sql, []).err().map(Error::from);
        assert!(matches!(said, Some(Error::Refused("append_only")) | Some(Error::Refused("never_deleted"))), "{sql}: {said:?}");
    }
    assert!(b.conn.execute("UPDATE deliveries SET state = 'nonsense'", []).is_err(), "a state the program does not know is refused by the engine");
}

#[test]
fn a_telling_is_counted_in_the_database_with_what_it_cost_and_survives_a_restart_and_is_made_once() {
    // M27-P04 (D12): a delivery counts as read, so the telling is made once; P02 pinned a second and third telling and this test pinned them on purpose
    let dir = scratch();
    let path = dir.join("board.sqlite");
    let id = {
        let mut b = Board::open(&path).unwrap();
        let id = asked(&mut b, "s1");
        b.answer(id, "A", "", "window").unwrap();
        let d = b.delivery_told(id, 1_000, true, true).unwrap();
        assert_eq!((d.told, d.last_told_at, d.state.as_str(), d.compacted, d.turns_started, d.told_option.as_str()), (1, 1_000, "told", true, 1, "A"), "what the session was told is on the record");
        assert_eq!(b.delivery_told(id, 61_000, false, false).err(), Some(Error::Refused("already_told")), "a delivered answer is not told a second time");
        assert_eq!(b.delivery_get(id).unwrap().told, 1);
        id
    };
    let b = Board::open(&path).unwrap();
    let d = b.delivery_get(id).unwrap();
    assert_eq!((d.told, d.last_told_at, d.state.as_str()), (1, 1_000, "told"), "a restart loses nothing and resets nothing");
    assert!(b.deliveries_live().unwrap().is_empty(), "a told delivery is not looked at again by the tick");
    assert_eq!(events(&b).iter().filter(|k| *k == "delivery.told").count(), 1);
}

#[test]
fn a_delivery_that_waits_is_told_later_and_there_is_no_stall_any_more() {
    let mut b = board();
    let id = asked(&mut b, "s1");
    b.answer(id, "A", "", "window").unwrap();
    assert_eq!(b.delivery_wait(id, 5).unwrap().state, "waiting");
    assert_eq!(b.delivery_wait(id, 6).unwrap().state, "waiting", "asking again is not an error");
    assert_eq!(events(&b).iter().filter(|k| *k == "delivery.waiting").count(), 1, "and it is not logged twice");
    assert_eq!(b.delivery_told(id, 10, false, true).unwrap().state, "told", "a session came: it is told");
    assert_eq!(b.delivery_wait(id, 11).err(), Some(Error::Refused("wrong_state")), "a told delivery does not go back to waiting");
    // the tick never looks at it again, however long it has been: M27-P04 removed the stall of P02 (the old migration still lists the word, the program never writes it)
    assert_eq!(b.deliveries_live().unwrap().len(), 0);
    assert!(!events(&b).iter().any(|k| k.contains("stall")), "and nothing is logged as stalled");
}

#[test]
fn only_the_asker_acknowledges_in_order_and_done_closes_the_card() {
    let mut b = board();
    let id = asked(&mut b, "s1");
    assert_eq!(b.ack(id, "s1", "seen").err(), Some(Error::Refused("not_answered")), "an open card has nothing to acknowledge");
    b.answer(id, "A", "", "window").unwrap();
    b.delivery_told(id, 1_000, false, true).unwrap();
    assert_eq!(b.ack(id, "s2", "seen").err(), Some(Error::Refused("not_asker")));
    assert_eq!(b.ack(id, "s1", "finished").err(), Some(Error::Refused("bad_ack")));
    assert_eq!(b.ack(99, "s1", "seen").err(), Some(Error::NotFound));
    let seen = b.ack(id, "s1", "seen").unwrap();
    assert_eq!(seen.state, "seen");
    assert!(seen.first_ack_at >= seen.answered_at && seen.first_ack_at > 0, "the time from answer to ack is on the board");
    assert_eq!(b.card_get(id).unwrap().state, "answered");
    let again = b.ack(id, "s1", "seen").unwrap();
    assert_eq!(again, seen, "a repeated ack is not an error and changes nothing");
    assert_eq!(events(&b).iter().filter(|k| *k == "delivery.seen").count(), 1);
    let started = b.ack(id, "s1", "started").unwrap();
    assert_eq!((started.state.as_str(), started.first_ack_at), ("started", seen.first_ack_at), "the first ack time stays the first");
    assert_eq!(b.ack(id, "s1", "seen").unwrap().state, "started", "an ack that is behind does not move a delivery back");
    let done = b.ack(id, "s1", "done").unwrap();
    assert_eq!(done.state, "done");
    let card = b.card_get(id).unwrap();
    assert_eq!((card.state.as_str(), card.ver), ("done", 3));
    assert_eq!(events(&b).iter().filter(|k| *k == "card.done").count(), 1);
    assert_eq!(b.delivery_told(id, 9, false, false).err(), Some(Error::Refused("already_told")), "an acknowledged delivery is not told again");
    assert!(b.deliveries_live().unwrap().is_empty());
}

#[test]
fn an_asker_may_acknowledge_straight_to_done_and_a_told_or_waiting_delivery_still_acknowledges() {
    let mut b = board();
    let one = asked(&mut b, "s1");
    b.answer(one, "A", "", "window").unwrap();
    assert_eq!(b.ack(one, "s1", "done").unwrap().state, "done", "an agent that read the answer in a list and finished at once");
    let two = asked(&mut b, "s1");
    b.answer(two, "A", "", "window").unwrap();
    b.delivery_told(two, 1, false, false).unwrap();
    assert_eq!(b.ack(two, "s1", "seen").unwrap().state, "seen", "an ack after the telling is only a note on the board");
    let three = asked(&mut b, "s1");
    b.answer(three, "A", "", "window").unwrap();
    b.delivery_wait(three, 1).unwrap();
    assert_eq!(b.ack(three, "s1", "seen").unwrap().state, "seen", "a resumed session read it with the list tool");
}

#[test]
fn the_deliveries_of_a_lineage_are_listed_with_their_states() {
    let mut b = board();
    let ids: Vec<i64> = ["s1", "s2", "s1"].iter().map(|a| asked(&mut b, a)).collect();
    for id in &ids {
        b.answer(*id, "B", "", "window").unwrap();
    }
    let of_s1: Vec<(i64, String)> = b.deliveries_of("s1").unwrap().into_iter().map(|d: Delivery| (d.card, d.state)).collect();
    assert_eq!(of_s1, [(ids[0], "pending".to_string()), (ids[2], "pending".to_string())]);
    assert!(b.deliveries_of("nobody").unwrap().is_empty());
}

#[test]
fn the_cards_that_wait_are_shown_once_to_each_session_and_generation_at_most_ten_at_a_time() {
    let mut b = board();
    let ids: Vec<i64> = (0..12).map(|_| asked(&mut b, "gone")).collect();
    for id in &ids {
        b.answer(*id, "A", "", "terminal").unwrap();
        b.delivery_wait(*id, 5).unwrap();
    }
    let live = asked(&mut b, "s9");
    b.answer(live, "A", "", "terminal").unwrap();
    let first = b.waiting_not_shown("s1/1", 10).unwrap();
    assert_eq!(first.iter().map(|(c, _)| c.id).collect::<Vec<_>>(), ids[..10].to_vec(), "the oldest answers first, at most ten, and the card of a live asker is not among them");
    assert_eq!(first[0].1.option, "A");
    assert_eq!(b.waiting_not_shown("s1/1", 10).unwrap().iter().map(|(c, _)| c.id).collect::<Vec<_>>(), ids[10..].to_vec(), "what was shown is not shown again to the same session");
    assert!(b.waiting_not_shown("s1/1", 10).unwrap().is_empty());
    assert_eq!(b.waiting_not_shown("s1/2", 10).unwrap().len(), 10, "another generation of the session is shown them again");
    assert_eq!(b.waiting_not_shown("s2/1", 10).unwrap().len(), 10, "and another session");
    assert!(events(&b).iter().filter(|k| *k == "delivery.shown").count() >= 32, "each showing is an event, so a restart does not repeat it");
}
