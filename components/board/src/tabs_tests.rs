//! Tests of the tabs of the Dashboard (M27-P04c, `tabs.rs`): which tab holds a card, the counts, the pages read by a cursor, and that the indexes of migration 4 are the ones the reads use. Each test works in a temporary
//! folder of its own.

use super::cards::Ask;
use crate::testing::scratch;
use super::tabs::{tab_of, Cursor, Tab, ANSWER_SHOWN, MAX_PAGE};
use super::*;

const YES_NO: &str = r#"[{"id":"A","text":"yes"},{"id":"B","text":"no"}]"#;

fn board() -> Board {
    Board::open(&scratch().join("board.sqlite")).unwrap()
}

fn asked(b: &mut Board, title: &str) -> i64 {
    b.ask(&Ask { title, body: "", options: YES_NO, asker: "s1", ..Ask::default() }).unwrap().0.id
}

/// One card in each state the tabs tell apart: open; answered with the telling pending, waiting, told and done; withdrawn; and an answered card that has no delivery (a card of an older program).
fn every_state(b: &mut Board) -> Vec<(i64, &'static str, &'static str)> {
    let mut made = Vec::new();
    made.push((asked(b, "open"), "open", ""));
    for (name, delivery) in [("pending", "pending"), ("waiting", "waiting"), ("told", "told"), ("done", "done")] {
        let id = asked(b, name);
        b.answer(id, "A", "", "window").unwrap();
        match delivery {
            "waiting" => drop(b.delivery_wait(id, 5).unwrap()),
            "told" | "done" => drop(b.delivery_told(id, 5, false, false).unwrap()),
            _ => {}
        }
        if delivery == "done" {
            b.ack(id, "s1", "done").unwrap();
        }
        made.push((id, "answered", delivery));
    }
    let withdrawn = asked(b, "withdrawn");
    b.withdraw_own(withdrawn, "s1").unwrap();
    made.push((withdrawn, "withdrawn", ""));
    let old = asked(b, "old");
    b.conn.execute("UPDATE cards SET state = 'answered' WHERE id = ?1", [old]).unwrap();
    made.push((old, "answered", ""));
    made
}

fn ids(rows: &[super::tabs::Row]) -> Vec<i64> {
    rows.iter().map(|r| r.id).collect()
}

#[test]
fn the_three_tabs_share_the_cards_between_them_and_all_holds_every_one() {
    let mut b = board();
    let made = every_state(&mut b);
    let page = |tab| ids(&b.tab_page(tab, None, 50).unwrap().0);
    let mut seen: Vec<i64> = Vec::new();
    for tab in [Tab::Unanswered, Tab::Recorded, Tab::Decided] {
        for row in b.tab_page(tab, None, 50).unwrap().0 {
            assert_eq!(row.tab(), tab, "the row {} says its own tab", row.id);
            seen.push(row.id);
        }
    }
    seen.sort();
    let mut every: Vec<i64> = made.iter().map(|m| m.0).collect();
    every.sort();
    assert_eq!(seen, every, "every card is in exactly one of the three tabs");
    let mut all = page(Tab::All);
    all.sort();
    assert_eq!(all, every);
    let named = |tab| made.iter().filter(|(_, s, d)| tab_of(s, d) == tab).map(|m| m.0).collect::<Vec<_>>();
    for tab in [Tab::Unanswered, Tab::Recorded, Tab::Decided] {
        let mut got = page(tab);
        got.sort();
        assert_eq!(got, named(tab), "{tab:?}");
    }
    assert_eq!(named(Tab::Unanswered).len(), 1);
    assert_eq!(named(Tab::Recorded).len(), 2, "pending and waiting are recorded");
    assert_eq!(named(Tab::Decided).len(), 4, "told, done, withdrawn and the card without a delivery are decided");
}

#[test]
fn the_counts_are_the_sizes_of_the_tabs_and_follow_a_card_from_tab_to_tab() {
    let mut b = board();
    every_state(&mut b);
    let c = b.tab_counts().unwrap();
    assert_eq!((c.unanswered, c.recorded, c.decided, c.all), (1, 2, 4, 7));
    let open = b.tab_page(Tab::Unanswered, None, 5).unwrap().0[0].id;
    b.answer(open, "B", "", "window").unwrap();
    let c = b.tab_counts().unwrap();
    assert_eq!((c.unanswered, c.recorded, c.decided, c.all), (0, 3, 4, 7), "an answer takes the card from Unanswered to Recorded");
    b.delivery_told(open, 9, false, false).unwrap();
    let c = b.tab_counts().unwrap();
    assert_eq!((c.unanswered, c.recorded, c.decided, c.all), (0, 2, 5, 7), "the telling takes it from Recorded to Decided");
    assert_eq!(b.tab_page(Tab::Decided, None, 50).unwrap().0.iter().find(|r| r.id == open).map(|r| r.delivery.clone()), Some("told".to_string()));
}

#[test]
fn a_tab_is_read_newest_first_by_a_cursor_that_loses_and_repeats_no_card() {
    let mut b = board();
    let mut made = Vec::new();
    for i in 0..25 {
        made.push(asked(&mut b, &format!("card {i}")));
    }
    // cards made in one millisecond share a time: the id breaks the tie, in every page
    b.conn.execute("UPDATE cards SET updated_at = 1000 + (id / 5)", []).unwrap();
    let mut got = Vec::new();
    let mut cursor = None;
    let mut pages = 0;
    loop {
        let (rows, next) = b.tab_page(Tab::All, cursor, 10).unwrap();
        pages += 1;
        got.extend(ids(&rows));
        match next {
            Some(n) => {
                assert_eq!(rows.len(), 10, "only a full page has a next");
                cursor = Some(n);
            }
            None => break,
        }
    }
    let mut expect = made.clone();
    expect.sort_by_key(|id| std::cmp::Reverse((1000 + id / 5, *id)));
    assert_eq!((got, pages), (expect, 3));
    let (rows, next) = b.tab_page(Tab::All, None, 25).unwrap();
    assert_eq!((rows.len(), next), (25, None), "a page that holds the last card has no next, so the window asks no more");
    let (rows, next) = b.tab_page(Tab::All, None, 1).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(next, Some(Cursor { at: rows[0].updated_at, id: rows[0].id }));
}

#[test]
fn a_card_made_while_a_tab_is_read_does_not_move_the_pages_that_follow() {
    let mut b = board();
    for i in 0..12 {
        asked(&mut b, &format!("card {i}"));
    }
    b.conn.execute("UPDATE cards SET updated_at = 1000 + id", []).unwrap();
    let (first, next) = b.tab_page(Tab::Unanswered, None, 5).unwrap();
    let fresh = asked(&mut b, "arrives between two pages");
    let (second, _) = b.tab_page(Tab::Unanswered, next, 5).unwrap();
    assert_eq!(ids(&first), vec![12, 11, 10, 9, 8]);
    assert_eq!(ids(&second), vec![7, 6, 5, 4, 3], "an offset would have repeated card 8: the cursor does not");
    assert!(!ids(&second).contains(&fresh));
    assert_eq!(b.tab_page(Tab::Unanswered, None, 1).unwrap().0[0].id, fresh, "the next opening of the tab shows it first");
}

#[test]
fn a_cursor_is_two_numbers_and_the_size_of_a_page_is_bounded() {
    assert_eq!(Cursor::parse("1700.42"), Some(Cursor { at: 1700, id: 42 }));
    assert_eq!(Cursor { at: 1700, id: 42 }.text(), "1700.42");
    for bad in ["", "1700", "1700.", ".42", "a.b", "-1.2", "1.2.3", "1,2", "1700.42 "] {
        assert_eq!(Cursor::parse(bad), None, "{bad:?}");
    }
    let b = board();
    for i in 0..(MAX_PAGE + 5) {
        b.conn.execute("INSERT INTO cards(title, created_at, updated_at) VALUES (?1, ?2, ?2)", rusqlite::params![format!("card {i}"), i]).unwrap();
    }
    assert_eq!(b.tab_page(Tab::All, None, 100_000).unwrap().0.len() as i64, MAX_PAGE);
    assert_eq!(b.tab_page(Tab::All, None, 0).unwrap().0.len(), 1, "a page holds at least one row");
    assert_eq!(Tab::parse("recorded"), Some(Tab::Recorded));
    assert!([Tab::Unanswered, Tab::Recorded, Tab::Decided, Tab::All].iter().all(|t| Tab::parse(t.name()) == Some(*t)));
    assert_eq!(Tab::parse("open"), None);
}

#[test]
fn a_row_carries_the_words_of_the_answer_that_stands_and_an_open_card_none() {
    let mut b = board();
    let (one, two, three) = (asked(&mut b, "one"), asked(&mut b, "two"), asked(&mut b, "three"));
    b.answer(one, "A", "a note", "window").unwrap();
    b.answer(two, "other", &"w".repeat(ANSWER_SHOWN + 40), "window").unwrap();
    let words = |b: &Board, id: i64| b.tab_page(Tab::All, None, 9).unwrap().0.into_iter().find(|r| r.id == id).unwrap().answer;
    assert_eq!((words(&b, one), words(&b, two), words(&b, three)), ("yes".to_string(), "w".repeat(ANSWER_SHOWN), String::new()));
    b.change(one, "B", "", true, "window").unwrap();
    assert_eq!(words(&b, one), "no", "a change is the answer that stands");
}

/// The measure of 100,000 cards (S0) is kept as a rule of the plan, not of the clock: a page of Unanswered, Decided and All is read by the index in the order asked (no sort of the whole tab), the counts read indexes only,
/// and the answers of a card are found by their index.
#[test]
fn the_reads_of_the_tabs_use_the_indexes_and_never_scan_the_cards_to_sort_them() {
    let b = board();
    for tab in [Tab::Unanswered, Tab::Decided, Tab::All] {
        let plan = b.tab_page_plan(tab).unwrap();
        assert!(plan.iter().any(|l| l.contains("cards_state_updated") || l.contains("cards_updated")), "{tab:?}: {plan:?}");
        assert!(plan.iter().filter(|l| l.contains(" a ")).all(|l| l.contains("answers_card")), "{tab:?} finds the answers by their index: {plan:?}");
        assert!(!plan.iter().any(|l| l.contains("USE TEMP B-TREE")), "{tab:?} sorts the tab: {plan:?}");
    }
    let recorded = b.tab_page_plan(Tab::Recorded).unwrap();
    assert!(recorded.iter().any(|l| l.contains("deliveries_state")), "Recorded starts from the few cards whose telling waits: {recorded:?}");
    let mut stmt = b.conn.prepare("EXPLAIN QUERY PLAN SELECT seq FROM answers WHERE card = 1 ORDER BY seq").unwrap();
    let answers = stmt.query_map([], |r| r.get::<_, String>(3)).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
    assert!(answers.iter().any(|l| l.contains("answers_card")), "{answers:?}");
    for sql in ["SELECT count(*) FROM cards WHERE state = 'open'", "SELECT count(*) FROM cards c JOIN deliveries d ON d.card = c.id WHERE c.state = 'answered' AND d.state IN ('pending','waiting','stalled')"] {
        let mut stmt = b.conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let plan = stmt.query_map([], |r| r.get::<_, String>(3)).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        assert!(plan.iter().all(|l| !l.starts_with("SCAN") || l.contains("INDEX")), "{sql}: {plan:?}");
    }
}

#[test]
fn a_board_made_before_migration_4_gets_the_indexes_and_keeps_every_row() {
    let dir = scratch();
    let path = dir.join("board.sqlite");
    {
        let mut b = Board::open(&path).unwrap();
        every_state(&mut b);
        b.conn.execute_batch("DROP INDEX cards_state_updated; DROP INDEX cards_updated; DROP INDEX deliveries_state; DROP INDEX answers_card; PRAGMA user_version = 3;").unwrap();
    }
    let b = Board::open(&path).unwrap();
    let names: Vec<String> = b.conn.prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND name IN ('cards_state_updated','cards_updated','deliveries_state','answers_card') ORDER BY name").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(names, ["answers_card", "cards_state_updated", "cards_updated", "deliveries_state"]);
    assert_eq!(b.tab_counts().unwrap().all, 7);
}
