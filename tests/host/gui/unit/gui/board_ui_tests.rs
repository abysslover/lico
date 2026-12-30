//! Tests of the board's layout (`M27-P04c-S1`): the columns, the tabs and the page, without a window.
use super::*;

fn holds(spans: &[(usize, usize)], total: usize) {
    for (i, s) in spans.iter().enumerate() {
        assert!(s.0 < s.1, "a column has a width: {spans:?}");
        if i > 0 {
            assert!(s.0 >= spans[i - 1].1 + GAP, "two columns keep their gap: {spans:?}");
        }
    }
    assert!(spans.last().is_none_or(|s| s.1 <= total), "the columns end inside the board: {spans:?} in {total}");
}

#[test]
fn the_columns_never_overlap_and_never_run_out_of_the_board_at_any_width() {
    for total in 0..400 {
        if let Some(spans) = columns(total, &DASHBOARD_COLS) {
            assert_eq!(spans.len(), DASHBOARD_COLS.len());
            holds(&spans, total);
            for (span, spec) in spans.iter().zip(&DASHBOARD_COLS) {
                let w = span.1 - span.0;
                assert!(w >= spec.min && (spec.flex || w <= spec.max), "a column is as wide as it may be: {span:?} {spec:?}");
            }
        }
    }
}

#[test]
fn the_title_takes_what_the_others_leave_and_the_others_give_back_the_last_first_when_it_is_short() {
    let wide = columns(120, &DASHBOARD_COLS).expect("fits");
    assert_eq!(wide[0], (0, 1));
    assert_eq!(wide[3].1, 120, "the last column ends at the right edge when the title is flex");
    assert_eq!(wide[2].1 - wide[2].0, 18, "who asked has all it wants when there is room");
    let narrow = columns(38, &DASHBOARD_COLS).expect("fits");
    assert!(narrow[1].1 - narrow[1].0 >= 12, "the title keeps at least its minimum");
    assert_eq!(narrow.iter().map(|s| s.1 - s.0).collect::<Vec<_>>(), vec![1, 12, 16, 3], "the last column gives back first, and only as much as the title lacks");
    assert_eq!(narrow[3].1, 38);
    let least = 1 + 12 + 6 + 3 + 3 * GAP;
    assert!(columns(least - 1, &DASHBOARD_COLS).is_none(), "one cell short of every minimum: no picture");
    let spans = columns(least, &DASHBOARD_COLS).expect("exactly the minimums");
    assert_eq!(spans.iter().map(|s| s.1 - s.0).collect::<Vec<_>>(), vec![1, 12, 6, 3]);
}

#[test]
fn a_board_without_columns_or_without_a_flex_column_is_laid_out_or_refused_by_its_minimums() {
    assert_eq!(columns(0, &[]), Some(Vec::new()));
    let fixed = [ColSpec::fixed(4, 6), ColSpec::fixed(4, 6)];
    assert!(columns(14, &fixed).is_some());
    assert!(columns(13, &fixed).is_none(), "6 + 6 + the gap do not fit in 13 and nothing can give back without a flex column");
}

#[test]
fn a_page_holds_what_the_height_holds_and_at_least_one_row() {
    assert_eq!(page_rows(30, 6, 1, 50), 24);
    assert_eq!(page_rows(30, 6, 2, 50), 12);
    assert_eq!(page_rows(3, 6, 1, 50), 1, "a window that is too low still shows one row");
    assert_eq!(page_rows(500, 0, 1, 50), 50, "never more than the host gives in one page");
    assert_eq!(page_rows(10, 2, 0, 50), 8, "a row of no lines is read as one line, never a division by zero");
}

#[test]
fn the_tabs_stand_side_by_side_inside_the_board_or_not_at_all() {
    let boxes = tab_boxes(10.0, 400.0, &[80.0, 60.0, 70.0, 20.0], 8.0, 6.0).expect("fits");
    assert_eq!(boxes[0], (10.0, 106.0));
    for pair in boxes.windows(2) {
        assert!(pair[1].0 >= pair[0].1 + 6.0, "a tab does not touch the next: {boxes:?}");
    }
    assert!(boxes.last().unwrap().1 <= 400.0);
    assert!(tab_boxes(10.0, 100.0, &[80.0, 60.0], 8.0, 6.0).is_none(), "too narrow: the text line shows");
    assert_eq!(tab_boxes(0.0, 1.0, &[], 8.0, 6.0), Some(Vec::new()));
}

#[test]
fn a_long_note_is_shown_with_its_caret_and_what_follows_it() {
    let shown = |note: &str, at: usize, marked, cols| note_shown(note, at, marked, cols);
    assert_eq!(shown("abcdef", 3, Some((1, 3)), 20), NoteShown { text: "abcdef".into(), caret: 3, marked: Some((1, 3)) }, "a note that fits is shown whole");
    assert_eq!(shown("", 0, None, 20), NoteShown::default());
    let long = "0123456789".repeat(4);
    assert_eq!(shown(&long, 40, None, 10), NoteShown { text: "0123456789".into(), caret: 10, marked: None }, "at the end: the last of it");
    assert_eq!(shown(&long, 0, None, 10), NoteShown { text: "0123456789".into(), caret: 0, marked: None }, "at the start: the first of it");
    assert_eq!(shown(&long, 20, Some((0, 20)), 10), NoteShown { text: "2345678901".into(), caret: 8, marked: Some((0, 8)) }, "in the middle: both sides");
    let korean = "가나다라마바사아";
    assert_eq!(shown(korean, 12, None, 10), NoteShown { text: "가나다라마".into(), caret: 12, marked: None }, "a Korean letter takes two columns and is never cut");
    assert!(shown(korean, 24, None, 0).text.is_empty());
}
