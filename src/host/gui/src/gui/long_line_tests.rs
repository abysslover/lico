use super::*;
use crate::gui::scroll_oracle::app;

fn paragraph(words: usize) -> String {
    (0..words).map(|n| format!("낱말{n}")).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_long_line_is_drawn_in_pieces_that_hold_all_of_it_and_a_short_one_is_left_alone() {
    let text = format!(">> {}", paragraph(900));
    let entries = vec![(0, 5, "short".to_string(), 0), (1, 6, text.clone(), ROLE_BOX_TOP | ROLE_BOX_BOT | 3)];
    let out = split(entries.clone(), 80);
    assert_eq!(out[0], entries[0]);
    assert!(out.len() > 10 && out[1..].iter().all(|e| (e.0, e.1, e.3 & 3) == (1, 6, 3)), "{}", out.len());
    assert_eq!(out[1..].iter().map(|e| e.2.as_str()).collect::<Vec<_>>().join(" "), text, "not a character is lost");
    assert!(out[1..].iter().all(|e| wrap_cols(&e.2, 80).len() == 1));
    assert_eq!((out[1].3 & ROLE_BOX_TOP != 0, out[1].3 & ROLE_BOX_BOT != 0, out[2].3 & ROLE_BOX_TOP != 0, out.last().unwrap().3 & ROLE_BOX_BOT != 0), (true, false, false, true), "one box");
    assert_eq!(split(entries.clone(), 0), entries, "before the first frame");
    let unbroken = "가".repeat(3000);
    assert_eq!(split(vec![(0, 0, unbroken.clone(), 0)], 80).into_iter().map(|e| e.2).collect::<String>(), unbroken, "a text with no space");
}

#[test]
fn the_wheel_goes_through_a_line_that_is_higher_than_the_screen_and_what_is_copied_is_the_line() {
    let mut a = app(1.0, false);
    let long = format!(">> {}", paragraph(900));
    a.view.as_mut().unwrap().lines = [(0, ">> before".to_string()), (1, "answer".into()), (2, long.clone()), (3, "the end".into())].into();
    a.ui.fill = (10, 80);
    a.ui.oldest_known = 0;
    let mut seen = std::collections::BTreeSet::new();
    let mut steps = 0;
    loop {
        let mut rows = 0;
        seen.extend(a.screen_dump().into_iter().rev().take_while(|row| {
            rows += wrap_cols(row, 80).len();
            rows <= 10
        }));
        let before = (a.ui.scroll, a.ui.scroll_cut);
        a.scroll_rows(3);
        steps += 1;
        if (a.ui.scroll, a.ui.scroll_cut) == before {
            break;
        }
        assert!(steps < 200);
    }
    seen.extend(a.screen_dump()); // the last stop is where what is above just fills the screen: all of it is on the screen
    assert_eq!(a.screen_dump().iter().map(|row| row.chars().take(9).collect::<String>()).take(3).collect::<Vec<_>>(), [">> before", "answer", ">> 낱말0 낱말"], "the top");
    assert_eq!(a.screen_dump().len(), 10, "and the screen is full");
    let pieces = split(vec![(2, 2, long.clone(), 0)], 80);
    let missed: Vec<usize> = (0..pieces.len()).filter(|n| !seen.contains(&pieces[*n].2)).collect();
    assert!(missed.is_empty(), "every part of it was on the screen once ({steps} steps, {} parts): {missed:?}", pieces.len());
    assert!(a.looks_back());
    a.push_line(4, "more".into());
    let kept = a.screen_dump();
    a.push_line(5, "and more".into());
    assert_eq!(a.screen_dump(), kept, "what is read does not move when more is said");
    a.ui.sel = Some((2, 2));
    assert_eq!(a.selection_text(), Some(long));
    a.scroll_rows(-100_000);
    assert_eq!((a.ui.scroll, a.ui.scroll_cut, a.looks_back()), (0, 0, false));
    assert_eq!(a.screen_dump().last().unwrap(), "and more");
}

#[test]
fn a_line_is_kept_whole_and_only_what_may_not_be_shown_is_taken_out() {
    let mut a = app(1.0, false);
    a.append_text(9_000, &format!("{}\u{202e}end", "x".repeat(5_000)));
    assert_eq!(a.view.as_ref().unwrap().lines.back().unwrap().1, format!("{}end", "x".repeat(5_000)));
}
