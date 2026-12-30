//! Unit tests for `stats`: `auto_count_since`, `decision_totals`, `answers_since`, and `decided_in_range` drill-down.

use crate::auto::AUTO;
use crate::cards::Ask;
use crate::stats::{ByFilter, DecisionCounts};
use crate::store::Board;
use crate::testing::scratch;

fn ask_card(b: &mut Board, title: &str, asker: &str) -> i64 {
    let req = format!("req-{title}");
    b.ask(&Ask {
        title,
        body: "body",
        options: r#"[{"id":"A","text":"yes","pro":"fast","con":"risk"},{"id":"B","text":"no","pro":"safe","con":"slow"}]"#,
        recommendation: "A. fast",
        if_undecided: "waits",
        not_approved: "nothing",
        asker,
        req: &req,
    })
    .unwrap()
    .0
    .id
}

#[test]
fn decision_stats_count_manual_auto_since_and_drill_down_ranges() {
    let dir = scratch();
    let mut b = Board::open(&dir.join("board.sqlite")).unwrap();

    // Empty board returns zeroes.
    assert_eq!(b.decision_totals().unwrap(), DecisionCounts { manual: 0, automatic: 0 });
    assert_eq!(b.auto_count_since(0).unwrap(), 0);
    assert_eq!(b.decided_in_range(None, None, ByFilter::All, 10).unwrap(), (0, Vec::new()));

    let c1 = ask_card(&mut b, "first", "s-1");
    let c2 = ask_card(&mut b, "second", "s-2");
    let c3 = ask_card(&mut b, "third", "s-3");

    b.answer(c1, "A", "", AUTO).unwrap();
    let mid_ms = crate::now_ms() + 1;
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.answer(c2, "B", "prefer safe", "window").unwrap();
    b.answer(c3, "A", "", AUTO).unwrap();

    assert_eq!(b.decision_totals().unwrap(), DecisionCounts { manual: 1, automatic: 2 });
    assert_eq!(b.auto_count_since(0).unwrap(), 2);
    assert_eq!(b.auto_count_since(mid_ms).unwrap(), 1, "only automatic decisions after mid_ms count");
    assert_eq!(b.auto_count_since(crate::now_ms() + 10_000).unwrap(), 0);

    let recent = b.answers_since(mid_ms).unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent.iter().filter(|(_, is_auto)| *is_auto).count(), 1);

    // Drill-down filtering by manual / automatic / all and range.
    let (all_n, all_rows) = b.decided_in_range(None, None, ByFilter::All, 10).unwrap();
    assert_eq!((all_n, all_rows.len()), (3, 3));
    assert_eq!(all_rows[0].title, "third");

    let (man_n, man_rows) = b.decided_in_range(Some(mid_ms), None, ByFilter::Manual, 10).unwrap();
    assert_eq!((man_n, man_rows.len()), (1, 1));
    assert_eq!((man_rows[0].card, man_rows[0].option.as_str(), man_rows[0].by.as_str()), (c2, "B", "window"));

    let (auto_n, auto_rows) = b.decided_in_range(Some(mid_ms), None, ByFilter::Automatic, 10).unwrap();
    assert_eq!((auto_n, auto_rows.len()), (1, 1));
    assert_eq!((auto_rows[0].card, auto_rows[0].by.as_str()), (c3, AUTO));

    // Limit bounds returned rows while preserving total count.
    let (tot, capped) = b.decided_in_range(None, None, ByFilter::All, 1).unwrap();
    assert_eq!((tot, capped.len()), (3, 1));
}
