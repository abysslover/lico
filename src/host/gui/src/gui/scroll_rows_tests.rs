use super::*;
use crate::gui::scroll_oracle::app;

/// A conversation of `turns` questions, each with an answer of 16 lines that is folded to one row: 2 rows as shown for 17 lines of the log, on a screen of 10 rows 100 columns wide.
fn conversation(turns: usize) -> App {
    let mut a = app(1.0, false);
    a.ui.block_fold.start_open = false; // the answers begin folded, as they do for the person
    let mut lines = Vec::new();
    for n in 0..turns {
        lines.push(format!(">> question {n}"));
        lines.extend((0..16).map(|j| format!("answer {n} line {j}")));
    }
    a.view.as_mut().unwrap().lines = lines.into_iter().enumerate().map(|(i, text)| (i as i64, text)).collect();
    a.ui.fill = (10, 100);
    a.ui.oldest_known = 0; // the host said that 0 is the oldest: nothing is asked unless a test says so
    a
}

fn page(lines: &[(i64, &str)], oldest: i64) -> String {
    serde_json::json!({"session": "session-s0", "lines": lines.iter().map(|l| serde_json::json!([l.0, l.1])).collect::<Vec<_>>(), "oldest": oldest}).to_string()
}

#[test]
fn a_step_of_the_wheel_is_three_rows_as_shown_so_no_folded_block_is_cut_short_and_the_rows_above_stay() {
    let mut a = conversation(12);
    assert_eq!(a.screen_dump().len(), 24, "twelve questions and twelve folded answers");
    a.scroll_rows(3);
    let shown = a.screen_dump();
    assert_eq!(shown.len(), 21, "three rows went from the bottom, the 21 above are where they were");
    assert_eq!(shown.last().unwrap(), ">> question 10", "three rows went: the last answer, the last question and the answer before it");
    assert!(shown.iter().filter(|row| row.starts_with('\u{25b8}')).all(|row| row.ends_with("/ 16 lines")), "no folded block was cut short: {shown:?}");
    assert_eq!(a.ui.scroll, 16 + 1 + 16, "the lines of the log that the three rows are: a block of 16, a question, a block of 16");
}

#[test]
fn a_page_is_a_screen_less_one_row_and_the_way_back_down_ends_at_the_bottom() {
    let mut a = conversation(12);
    a.scroll_page(true);
    assert_eq!(a.screen_dump().len(), 24 - 9, "a screen of 10 rows less one");
    assert_eq!(a.ui.scroll, 5 * 16 + 4, "five folded blocks and four questions");
    a.scroll_page(true);
    assert_eq!(a.screen_dump().len(), 10, "the second page stops where the screen is still full: its first row is the first of the conversation");
    assert_eq!(a.screen_dump()[0], ">> question 0");
    a.scroll_page(false);
    assert_eq!(a.screen_dump().len(), 10 + 9);
    a.scroll_rows(-1000);
    assert_eq!((a.ui.scroll, a.screen_dump().len()), (0, 24), "the bottom again");
}

#[test]
fn the_top_is_where_the_screen_is_still_full_and_a_step_up_from_there_asks_for_the_page_above_once() {
    let mut a = conversation(12);
    a.ui.oldest_known = -1; // a session just shown: what is above its first line is not known
    a.scroll_rows(1000);
    assert_eq!(a.screen_dump().len(), 9, "never blank rows below the last line (one of the ten rows is for the line that says older words are shown)");
    a.ui.fill.0 = 9; // as the next frame finds it, with that line on the screen
    assert_eq!((a.ui.history_requests, a.ui.history_pending), (1, true), "the top asks");
    a.scroll_rows(3);
    assert_eq!((a.screen_dump().len(), a.ui.history_requests), (9, 1), "nothing moves while the page is on its way, and it is asked once");
    a.ui_history(&page(&[(-3, ">> earlier question"), (-2, "earlier answer 0"), (-1, "earlier answer 1")], -4));
    assert_eq!(a.screen_dump().len(), 11, "the place is kept when lines are put above it: the two new rows (the question, and its answer folded) are above the screen");
    a.scroll_rows(3);
    assert_eq!(a.screen_dump().len(), 9, "and they are reachable now: the screen goes up by the two rows that were left, and is full at the top again");
}

#[test]
fn a_screen_that_is_not_full_stays_as_it_is_for_a_step_up_and_asks_for_the_page_above() {
    let mut a = conversation(3);
    a.ui.oldest_known = -1;
    assert_eq!(a.screen_dump().len(), 6, "six rows on a screen of ten");
    a.scroll_rows(3);
    assert_eq!((a.ui.scroll, a.screen_dump().len()), (0, 6), "what is shown stays: nothing goes from the bottom");
    assert_eq!(a.ui.history_requests, 1, "and the page above is asked for");
    a.scroll_page(true);
    assert_eq!((a.ui.scroll, a.screen_dump().len(), a.ui.history_requests), (0, 6, 1), "a page key the same");
}

#[test]
fn a_screen_that_is_not_full_asks_at_once_one_page_at_a_time_until_it_is_full_or_nothing_is_above() {
    let mut a = conversation(3);
    a.fill_older();
    assert_eq!(a.ui.history_requests, 0, "a screen that is full or not drawn yet asks nothing");
    a.ui.unfilled = true;
    a.ui.oldest_known = 0;
    a.fill_older();
    assert_eq!(a.ui.history_requests, 0, "the host said that nothing is above the first line");
    a.ui.oldest_known = -1;
    a.fill_older();
    a.fill_older();
    assert_eq!((a.ui.history_requests, a.ui.history_pending), (1, true), "one request at a time");
    a.ui_history(&page(&[(-2, "a"), (-1, "b")], -3));
    a.fill_older();
    assert_eq!(a.ui.history_requests, 2, "the screen is still not full and more is above: the next page");
    a.ui_history(&page(&[(-9, "x")], -9));
    a.fill_older();
    assert_eq!(a.ui.history_requests, 2, "the first line is the oldest there is: nothing more is asked");
    let mut none = app(1.0, false);
    none.ui.unfilled = true;
    none.ui.oldest_known = -1;
    none.fill_older();
    assert_eq!(none.ui.history_requests, 0, "a session with no line yet has nothing to ask above");
}

#[test]
fn a_screen_scrolled_up_near_the_top_of_what_is_held_asks_again_as_each_page_arrives_and_at_the_bottom_nothing_is_asked() {
    let mut at_bottom = conversation(12);
    at_bottom.ui.oldest_known = -1;
    at_bottom.fill_older();
    assert_eq!(at_bottom.ui.history_requests, 0, "a full screen at the bottom reads nothing more");
    let mut a = conversation(12);
    a.ui.oldest_known = -1;
    a.scroll_rows(3);
    assert_eq!(a.ui.history_requests, 1, "scrolled up, 21 rows held with 10 needed: less than two screens above the top of the screen");
    a.ui_history(&page(&[(-3, ">> earlier question"), (-2, "earlier answer 0"), (-1, "earlier answer 1")], -4));
    a.fill_older();
    assert_eq!(a.ui.history_requests, 2, "a page is less than a screen of rows: the next is asked as soon as one arrives");
    a.ui_history(&page(&[(-9, "x")], -9));
    a.fill_older();
    assert_eq!(a.ui.history_requests, 2, "the first line is the oldest there is: nothing more is asked");
    let mut far = conversation(40);
    far.ui.oldest_known = -1;
    far.scroll_rows(3);
    assert_eq!(far.ui.history_requests, 0, "more than two screens above the top of the screen: nothing is asked yet");
}

#[test]
fn the_window_stops_asking_by_itself_when_it_holds_four_thousand_lines_but_a_scroll_of_the_person_still_asks() {
    let mut a = conversation(236); // 236 * 17 = 4012 lines held
    a.ui.fill = (200, 100);
    a.ui.unfilled = true;
    a.ui.oldest_known = -1;
    a.fill_older();
    assert_eq!(a.ui.history_requests, 0, "4,000 lines are held: nothing is asked by itself, however empty the screen");
    a.scroll_rows(3);
    assert_eq!(a.ui.history_requests, 1, "the person's own scroll asks as it always did");
    let mut b = conversation(235); // 3995 lines
    b.ui.fill = (200, 100);
    b.ui.unfilled = true;
    b.ui.oldest_known = -1;
    b.fill_older();
    assert_eq!(b.ui.history_requests, 1, "fewer than 4,000 lines: the screen is filled");
}

#[test]
fn a_screen_with_room_reads_on_through_pages_that_show_nothing_and_a_full_one_does_not() {
    let mut a = app(1.0, false);
    a.ui.block_fold.start_open = false;
    a.view.as_mut().unwrap().lines = (0..40).map(|i| (100 + i as i64, format!("one long answer, line {i}"))).collect();
    a.ui.fill = (10, 100);
    a.ui.oldest_known = -1;
    a.ui.unfilled = true;
    a.fill_older();
    assert_eq!(a.screen_dump().len(), 1, "an answer of 40 lines is one folded row");
    assert_eq!(a.ui.history_requests, 1);
    a.ui_history(&page(&[(97, "one long answer, line a"), (98, "one long answer, line b"), (99, "one long answer, line c")], 96));
    assert_eq!(a.screen_dump().len(), 1, "the three lines went into the block that was the first row");
    assert_eq!(a.ui.history_requests, 2, "nothing was added to the screen: the next page is asked at once, with no frame between");
    a.ui_history(&page(&[(94, ">> a question before it"), (95, "its answer")], 90));
    assert_eq!(a.ui.history_requests, 3, "a row was added, and there is room for more: the next page is asked at once, with no frame between");
    a.ui.unfilled = false;
    a.fill_older();
    assert_eq!(a.ui.history_requests, 3, "and when the screen is full nothing more is asked");
    a.ui.unfilled = true;
    a.fill_older();
    a.ui_history(&page(&[], 90));
    assert_eq!(a.ui.history_requests, 3, "a page with nothing in it ends the reading, whatever number the host names as the oldest");
    a.fill_older();
    assert_eq!(a.ui.history_requests, 3);
}

#[test]
fn a_step_of_the_person_reads_on_through_pages_that_show_nothing_until_a_row_is_added() {
    let mut a = app(1.0, false);
    a.ui.block_fold.start_open = false;
    a.view.as_mut().unwrap().lines = (0..40).map(|i| (1000 + i as i64, format!("one long answer, line {i}"))).collect();
    a.ui.fill = (10, 100);
    a.ui.oldest_known = -1;
    a.scroll_rows(3);
    assert_eq!(a.ui.history_requests, 1);
    for n in 1..=5i64 {
        a.ui_history(&page(&[(1000 - n, "one long answer, a line above")], 0));
        a.fill_older();
        assert_eq!(a.ui.history_requests, 1 + n as u64, "the page went into the folded row: the next one is asked for the same step");
    }
    a.ui_history(&page(&[(990, ">> a question before it"), (991, "[turn started]")], 0));
    a.fill_older();
    assert_eq!((a.ui.history_requests, a.ui.ask_more), (6, 0), "a row was added: the step has what it asked for");
}

#[test]
fn a_row_that_wraps_counts_for_the_rows_it_takes() {
    let entry = |text: &str| -> Entry { (0, 0, text.to_string(), 0) };
    let wide = "x".repeat(43);
    let rows = [entry(&wide), entry("five"), entry("five"), entry(&"y".repeat(25))];
    assert_eq!(rows.iter().map(|e| rows_of(e, 20)).collect::<Vec<_>>(), [3, 1, 1, 2]);
    assert_eq!(fill_count(&rows, 5, 20), 3, "3 + 1 + 1 fills five rows");
    assert_eq!(fill_count(&rows, 6, 20), 3, "the fourth would go over: a frame that ends with it has no room for the first, which was then never seen");
    assert_eq!(fill_count(&rows, 7, 20), 4);
    assert_eq!(fill_count(&rows, 2, 20), 1, "one that is higher than the screen is a stop all the same");
    assert_eq!(fill_count(&rows, 100, 20), 4, "all of them, when they do not fill the screen");
    assert_eq!(rows_of(&entry(""), 20), 1, "an empty line has a row");
    assert_eq!(rows_of(&entry("\u{d55c}".repeat(10).as_str()), 20), 1, "wide letters count two columns each");
}

#[test]
fn a_conversation_at_work_is_opened_with_what_was_said_before_the_tools_began() {
    let mut a = app(1.0, false);
    a.view.as_mut().unwrap().lines = (0..40).map(|i| (3000 + i, if i % 2 == 0 { format!("$ step {i}") } else { "[exit 0]".to_string() })).collect();
    a.ui.fill = (10, 100);
    a.ui.oldest_known = -1;
    a.ui.unfilled = true;
    assert_eq!(a.screen_dump().len(), 0, "the last forty lines are the tools': the chat shows none of them");
    a.fill_older();
    let mut before = 3000;
    while a.ui.history_pending && before > 1000 {
        before -= 200;
        let tools: Vec<(i64, &str)> = (before..before + 200).map(|n| (n, if n % 2 == 0 { "$ step" } else { "[exit 0]" })).collect();
        a.ui_history(&page(&tools, 0));
    }
    assert_eq!((before, a.ui.history_requests), (1000, 11), "two thousand lines of the tools are read through, one page after another");
    a.ui_history(&page(&[(998, ">> the question"), (999, "what I am going to do")], 0));
    assert_eq!(a.screen_dump(), [">> the question", "what I am going to do"]);
}

#[test]
fn a_step_up_while_a_page_is_on_its_way_asks_for_no_second_one_when_that_page_showed_something() {
    let mut a = conversation(40);
    (a.ui.fill, a.ui.oldest_known) = ((10, 80), 0);
    a.view.as_mut().unwrap().lines.iter_mut().for_each(|l| l.0 += 1000);
    let first = a.view.as_ref().unwrap().lines[0].0;
    a.scroll_rows(3);
    while !a.ui.history_pending {
        a.scroll_rows(3);
    }
    a.scroll_rows(3); // the wheel goes on
    let asked = a.ui.history_requests;
    let lines: Vec<(i64, String)> = (first - 200..first).map(|i| (i, if i % 2 == 0 { format!(">> question {i}") } else { format!("answer {i}") })).collect();
    let lines: Vec<(i64, &str)> = lines.iter().map(|(i, t)| (*i, t.as_str())).collect();
    a.ui_history(&page(&lines, 0));
    a.fill_older();
    assert_eq!((a.ui.history_requests, a.ui.history_pending), (asked, false), "two hundred rows are above the screen: nothing more is needed");
}
