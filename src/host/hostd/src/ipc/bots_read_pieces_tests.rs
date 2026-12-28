//! The pieces of a long record in a search of the conversations (`M25-P28e`): what the call counts and what the answer says of the pieces that its budget left, tried on lists and records made here.

use super::tests::{bot, found, item, said, terms};
use super::*;
use lico_search::hist_corpus::Stamp;

const T0: u64 = 1_795_000_000;

fn searched(ways: &[Way]) -> Chats {
    let items: Vec<ChatItem> = (0..ways.len()).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let read = |it: &ChatItem, _: Way| -> Result<Found, Refusal> { Ok(found(&it.provider_session, vec![said(false, "a needle")])) };
    search_chats(&items, &terms("needle"), 10, Instant::now() + Duration::from_secs(3600), ways, &read)
}

#[test]
fn the_pieces_of_a_long_record_that_the_budget_left_are_counted_and_said_and_a_record_with_none_left_says_nothing_of_them() {
    let out = searched(&[Way::Huge { pieces: 0b100, left: 2 }, Way::Huge { pieces: 0b1, left: 0 }, Way::Huge { pieces: 0b11, left: 1 }]);
    assert_eq!((out.huge, out.read, out.pieces_left, out.spent, out.matched), (3, 3, 3, 0, 3), "each record that was read counts the pieces of it that were left");
    let (text, cut) = render(&bot("/w"), &terms("needle"), None, None, Some(&out), 0);
    assert!(text.contains("3 of them long records read in depth, 3 pieces of long records left unread)"), "{text}");
    assert_eq!(cut, ["chats: 3 pieces of long records that the index names were left unread, the budget of this call for such records was used up"]);
    assert!(text.contains("limits: chats: 3 pieces of long records"), "{text}");

    let whole = searched(&[Way::Huge { pieces: 0b1, left: 0 }, Way::Huge { pieces: 0b10, left: 0 }]);
    let (text, cut) = render(&bot("/w"), &terms("needle"), None, None, Some(&whole), 0);
    assert_eq!((whole.huge, whole.pieces_left), (2, 0));
    assert!(text.contains("2 of them long records read in depth)") && !text.contains("left unread") && !text.contains("limits:"), "{text}");
    assert!(cut.is_empty());
}

#[test]
fn a_record_the_budget_pays_for_none_of_is_spent_and_one_it_pays_in_part_is_read_and_both_are_said_apart() {
    let out = searched(&[Way::Spent, Way::Huge { pieces: 0b1, left: 4 }]);
    assert_eq!((out.spent, out.huge, out.pieces_left, out.read), (1, 1, 4, 1), "the one with nothing paid is not read, the one with some paid is");
    let (text, cut) = render(&bot("/w"), &terms("needle"), None, None, Some(&out), 0);
    assert!(text.contains("1 of them long records read in depth, 1 long records left unread, 4 pieces of long records left unread)"), "{text}");
    assert_eq!(cut.len(), 2, "{cut:?}");
}

/// Five Claude records that were cut into pieces (a piece holds a needle, the other none), newest first, in an index made here; the budget of a call pays for two of them (a piece of a Claude record costs 32 MiB).
struct Records {
    state: crate::handoff::Scratch,
    items: Vec<ChatItem>,
    stamps: Vec<Option<Stamp>>,
    tune: HistTuning,
}

fn five_records(name: &str) -> Records {
    let state = crate::handoff::Scratch::new(name);
    let items: Vec<ChatItem> = (0..5).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let stamp = |n: usize| Stamp { handle: handle_of(&items[n]), size: 100 + n as u64, mtime_ns: (n as i64 + 1) * 1_000_000_000 };
    let tune = HistTuning { unit_bytes: 4096, young_ns: 2_000_000_000, spacing_ms: 0, min_new: 2, age_secs: 100, huge_bytes: 64 << 20 };
    let list: Vec<bots_chats::Candidate<usize>> = (0..5).map(|n| bots_chats::Candidate { stamp: stamp(n), at: T0 - n as u64, item: n }).collect();
    let read = |_: &usize| bots_chats::Read::Pieces(vec![lico_search::hist_corpus::doc_text(["a needle"]), lico_search::hist_corpus::doc_text(["tail"])]);
    let restamp = |n: &usize| Some(stamp(*n));
    bots_chats::build_now(&state.0, &tune, 1_000_000_000_000, list, &read, &restamp, &|| false).unwrap();
    let stamps = (0..5).map(|n| Some(stamp(n))).collect();
    Records { state, items, stamps, tune }
}

/// One page of the search of `terms` from the place `from` of the list, as the host makes it: the plan for the rest of the list, then the walk, then the name of the page that follows.
fn page(r: &Records, from: usize, whole: bool) -> (Chats, Option<String>) {
    let t = terms("needle");
    let mine: Vec<usize> = (from..r.items.len()).collect();
    let plan = bots_chats::plan(&r.state.0, &r.stamps, &mine, &t, Instant::now() + Duration::from_secs(3600), &r.tune, 0);
    let read = |it: &ChatItem, _: Way| -> Result<Found, Refusal> { Ok(found(&it.provider_session, vec![said(false, "a needle")])) };
    let out = search_chats_in(&r.items[from..], &t, 10, Instant::now() + Duration::from_secs(3600), &plan.ways, &read, whole);
    let next = crate::ipc::find_words::next_after(&out, &r.items, from);
    (out, next)
}

#[test]
fn a_page_of_the_whole_machine_ends_before_the_first_long_record_the_budget_cannot_pay_in_full_and_the_next_page_starts_at_it() {
    let r = five_records("bots_read_pages");
    let (mut from, mut seen, mut looked) = (0, Vec::new(), Vec::new());
    for _ in 0..10 {
        let (out, next) = page(&r, from, true);
        seen.extend(out.hits.iter().map(|h| h.handle.clone()));
        looked.push((out.looked, out.spent, out.cut));
        let Some(next) = next else { break };
        from = r.items.iter().position(|it| handle_of(it) == next).unwrap() + 1;
    }
    assert_eq!(seen, ["claude:c0", "claude:c1", "claude:c2", "claude:c3", "claude:c4"], "every record is reached, once, newest first");
    assert_eq!(looked, [(2, 0, Some("budget")), (2, 0, Some("budget")), (1, 0, None)], "two records a page, the third is not counted as left: the page ends before it and the next one starts at it");
    lico_search::hist_corpus::forget(&r.state.0);
}

#[test]
fn a_search_of_a_bot_has_no_page_to_go_on_from_and_leaves_the_records_the_budget_could_not_pay_for_counted_as_before() {
    let r = five_records("bots_read_nopages");
    let (out, next) = page(&r, 0, false);
    assert_eq!((out.looked, out.spent, out.cut, out.matched, next), (5, 3, None, 2, None), "it goes on to the end of the list, and says how many it left");
    lico_search::hist_corpus::forget(&r.state.0);
}

#[test]
fn the_first_record_of_a_page_is_read_as_far_as_the_budget_goes_and_a_page_never_ends_before_it_and_a_title_that_holds_the_words_needs_no_read() {
    let items: Vec<ChatItem> = (0..4).map(|n| item("claude", &format!("c{n}"), Some("/w"), if n == 3 { "the needle notes" } else { "chat" }, T0 - n as u64)).collect();
    let read = |it: &ChatItem, _: Way| -> Result<Found, Refusal> { Ok(found(&it.provider_session, vec![said(false, "a needle")])) };
    let walk = |ways: &[Way]| search_chats_in(&items, &terms("needle"), 10, Instant::now() + Duration::from_secs(3600), ways, &read, true);
    let spent_first = walk(&[Way::Spent, Way::Plain, Way::Plain, Way::Plain]);
    assert_eq!((spent_first.looked, spent_first.spent, spent_first.cut), (4, 1, None), "a record the budget cannot pay for at the start of a page is counted and passed, or the page after it would never move");
    let partial_first = walk(&[Way::Huge { pieces: 0b1, left: 2 }, Way::Plain, Way::Plain, Way::Plain]);
    assert_eq!((partial_first.looked, partial_first.pieces_left, partial_first.cut), (4, 2, None), "the first record of a page is read in the pieces that are paid for, and the others it names are said to be left");
    let partial_later = walk(&[Way::Plain, Way::Huge { pieces: 0b1, left: 1 }, Way::Plain, Way::Plain]);
    assert_eq!((partial_later.looked, partial_later.cut, partial_later.pieces_left, partial_later.read), (1, Some("budget"), 0, 1), "a record that is paid for in part is not read in part when something is before it on the page: it starts the next one");
    let by_title = walk(&[Way::Plain, Way::Plain, Way::Plain, Way::Spent]);
    assert_eq!((by_title.looked, by_title.cut, by_title.matched, by_title.spent), (4, None, 4, 0), "the title holds the words: a hit with no read, whatever the budget");
}

#[test]
fn dynamic_piece_reading_exits_early_on_newest_matching_piece_and_fills_page_one() {
    // Five large records preceded by two skipped ones; each has 10 matching pieces (320 MiB total if all read), but reading newest-first finds a hit on piece 9 (32 MiB each) so all five fit in 256 MiB!
    let mut items: Vec<ChatItem> = (0..7).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    items[0].title = "irrelevant".into();
    let ways = [Way::Skip, Way::Skip, Way::Spent, Way::Spent, Way::Spent, Way::Spent, Way::Spent];
    let masks = [0u64, 0, 0x3ff, 0x3ff, 0x3ff, 0x3ff, 0x3ff];
    let piece_reads = std::cell::Cell::new(0usize);
    let read_piece = |it: &ChatItem, k: u64| -> Result<Found, Refusal> {
        piece_reads.set(piece_reads.get() + 1);
        assert_eq!(k, 9, "stops at the newest matching piece without reading pieces 8..0");
        Ok(found(&it.provider_session, vec![said(false, "a needle in newest piece")]))
    };
    let never = |_: &ChatItem, _: Way| -> Result<Found, Refusal> { panic!("should use dynamic piece reader") };
    let ps = PieceSource { masks: &masks, budget: bots_chats::HUGE_BYTES, read_piece: &read_piece };
    let out = search_chats_in_with(&items, &terms("needle"), 10, Instant::now() + Duration::from_secs(3600), &ways, &never, true, Some(ps));
    assert_eq!((out.hits.len(), out.matched, out.cut, out.spent, out.pieces_left, piece_reads.get()), (5, 5, None, 0, 0, 5));
}

#[test]
fn dynamic_piece_pagination_does_not_drop_unread_pieces_when_budget_runs_out_mid_record() {
    // Budget is 64 MiB (two Claude pieces). c0 hits on piece 0 (32 MiB spent, 32 MiB left). c1 has pieces 1 and 0, with the match ONLY in piece 0:
    // page 1 reads c1 piece 1 (32 MiB -> 0 left), then runs out of budget before c1 piece 0, so page 1 must roll back c1 and let page 2 start at c1 with a fresh 64 MiB budget!
    let items: Vec<ChatItem> = (0..3).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let ways = [Way::Spent, Way::Spent, Way::Spent];
    let masks = [0b01u64, 0b11, 0b11];
    let read_piece = |it: &ChatItem, k: u64| -> Result<Found, Refusal> {
        let hit = match (it.provider_session.as_str(), k) {
            ("c0", 0) | ("c1", 0) | ("c2", 0) => true,
            _ => false,
        };
        Ok(found(&it.provider_session, vec![said(false, if hit { "a needle in older piece" } else { "nothing here" })]))
    };
    let never = |_: &ChatItem, _: Way| -> Result<Found, Refusal> { panic!("should use dynamic piece reader") };
    let (mut from, mut seen, mut pages) = (0usize, Vec::new(), Vec::new());
    for _ in 0..10 {
        let ps = PieceSource { masks: &masks[from..], budget: 64 << 20, read_piece: &read_piece };
        let out = search_chats_in_with(&items[from..], &terms("needle"), 10, Instant::now() + Duration::from_secs(3600), &ways[from..], &never, true, Some(ps));
        let next = crate::ipc::find_words::next_after(&out, &items, from);
        seen.extend(out.hits.iter().map(|h| h.handle.clone()));
        pages.push((out.looked, out.pieces_left, out.cut));
        let Some(next) = next else { break };
        from = items.iter().position(|it| handle_of(it) == next).unwrap() + 1;
    }
    assert_eq!(seen, ["claude:c0", "claude:c1", "claude:c2"], "paginating with next_after must find every hit in older pieces without dropping any record");
    assert_eq!(pages, [(1, 0, Some("budget")), (1, 0, Some("budget")), (1, 0, None)], "each page rolls back the partially-unaffordable record so the next page reads it whole");
}

#[test]
fn dynamic_piece_pagination_rolls_back_looked_on_deadline_expiry_so_next_page_retries_and_finds_hit() {
    // c0 hits; c1 has pieces 1 and 0 with the match ONLY in piece 0, and piece 0 hits the deadline on page 1; page 2 must start AT c1 and find both c1 and c2!
    let items: Vec<ChatItem> = (0..3).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let ways = [Way::Spent, Way::Spent, Way::Spent];
    let masks = [0b01u64, 0b11, 0b01];
    let never = |_: &ChatItem, _: Way| -> Result<Found, Refusal> { panic!("should use dynamic piece reader") };

    // Page 1: deadline expires while reading c1's piece 0
    let read_p1 = |it: &ChatItem, k: u64| -> Result<Found, Refusal> {
        if it.provider_session == "c1" && k == 0 {
            std::thread::sleep(Duration::from_millis(60));
            return Err(Refusal::Unreadable);
        }
        Ok(found(&it.provider_session, vec![said(false, if it.provider_session == "c0" { "a needle" } else { "miss" })]))
    };
    let ps1 = PieceSource { masks: &masks, budget: bots_chats::HUGE_BYTES, read_piece: &read_p1 };
    let out1 = search_chats_in_with(&items, &terms("needle"), 10, Instant::now() + Duration::from_millis(30), &ways, &never, true, Some(ps1));
    let next1 = crate::ipc::find_words::next_after(&out1, &items, 0);
    assert_eq!((out1.looked, out1.spent, out1.cut, next1.as_deref()), (1, 0, Some("time"), Some("claude:c0")), "c1 is rolled back on deadline so next_after stops at c0");

    // Page 2: fresh deadline starts at c1 and finds both c1 (in piece 0) and c2
    let from = items.iter().position(|it| handle_of(it) == next1.as_deref().unwrap()).unwrap() + 1;
    let read_p2 = |it: &ChatItem, k: u64| -> Result<Found, Refusal> {
        let hit = k == 0;
        Ok(found(&it.provider_session, vec![said(false, if hit { "a needle" } else { "miss" })]))
    };
    let ps2 = PieceSource { masks: &masks[from..], budget: bots_chats::HUGE_BYTES, read_piece: &read_p2 };
    let out2 = search_chats_in_with(&items[from..], &terms("needle"), 10, Instant::now() + Duration::from_secs(3600), &ways[from..], &never, true, Some(ps2));
    let next2 = crate::ipc::find_words::next_after(&out2, &items, from);
    let mut seen: Vec<String> = out1.hits.iter().map(|h| h.handle.clone()).collect();
    seen.extend(out2.hits.iter().map(|h| h.handle.clone()));
    assert_eq!(seen, ["claude:c0", "claude:c1", "claude:c2"]);
    assert_eq!((out2.looked, out2.cut, next2), (2, None, None));
}

#[test]
fn dynamic_piece_single_record_exceeding_full_page_budget_advances_without_infinite_loop() {
    // c0 has 3 pieces (96 MiB > 64 MiB full page budget), no hit; c1 has 1 piece with a hit. Page 1 must NOT loop forever on c0!
    let items: Vec<ChatItem> = (0..2).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let ways = [Way::Spent, Way::Spent];
    let masks = [0b111u64, 0b01];
    let read_piece = |it: &ChatItem, _: u64| -> Result<Found, Refusal> {
        Ok(found(&it.provider_session, vec![said(false, if it.provider_session == "c1" { "a needle" } else { "miss" })]))
    };
    let never = |_: &ChatItem, _: Way| -> Result<Found, Refusal> { panic!("should use dynamic piece reader") };
    let (mut from, mut seen, mut steps) = (0usize, Vec::new(), 0usize);
    while steps < 10 {
        steps += 1;
        let ps = PieceSource { masks: &masks[from..], budget: 64 << 20, read_piece: &read_piece };
        let out = search_chats_in_with(&items[from..], &terms("needle"), 10, Instant::now() + Duration::from_secs(3600), &ways[from..], &never, true, Some(ps));
        let next = crate::ipc::find_words::next_after(&out, &items, from);
        seen.extend(out.hits.iter().map(|h| h.handle.clone()));
        let Some(next) = next else { break };
        from = items.iter().position(|it| handle_of(it) == next).unwrap() + 1;
    }
    assert_eq!(seen, ["claude:c1"]);
    assert_eq!(steps, 2, "page 1 reads c0 as far as budget goes and stops before c1; page 2 finds c1 and finishes");
}

#[test]
fn dynamic_piece_deadline_on_first_record_advances_next_after_and_reports_left_pieces() {
    // c0 is the FIRST record on the page (out.looked == 1) with 3 pieces (2, 1, 0): piece 2 misses, piece 1 hits deadline (leaving pieces 1 and 0 unread -> 2 left pieces).
    // Page 1 must NOT roll back out.looked to 0 (which would make next_after None and drop c1, c2); it must keep out.looked == 1, out.spent == 1, out.pieces_left == 2, out.cut == Some("time"),
    // and page 2 must advance to c1 and find both c1 and c2!
    let items: Vec<ChatItem> = (0..3).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let ways = [Way::Spent, Way::Spent, Way::Spent];
    let masks = [0b111u64, 0b01, 0b01];
    let never = |_: &ChatItem, _: Way| -> Result<Found, Refusal> { panic!("should use dynamic piece reader") };

    let read_p1 = |it: &ChatItem, k: u64| -> Result<Found, Refusal> {
        if it.provider_session == "c0" && k == 1 {
            std::thread::sleep(Duration::from_millis(60));
            return Err(Refusal::Unreadable);
        }
        Ok(found(&it.provider_session, vec![said(false, "miss")]))
    };
    let ps1 = PieceSource { masks: &masks, budget: bots_chats::HUGE_BYTES, read_piece: &read_p1 };
    let out1 = search_chats_in_with(&items, &terms("needle"), 10, Instant::now() + Duration::from_millis(30), &ways, &never, true, Some(ps1));
    let next1 = crate::ipc::find_words::next_after(&out1, &items, 0);
    assert_eq!(
        (out1.looked, out1.spent, out1.pieces_left, out1.cut, next1.as_deref()),
        (1, 1, 2, Some("time"), Some("claude:c0")),
        "first record on page hitting deadline advances past c0 and accounts for unread pieces 1 and 0"
    );

    let from = items.iter().position(|it| handle_of(it) == next1.as_deref().unwrap()).unwrap() + 1;
    let read_p2 = |it: &ChatItem, _: u64| -> Result<Found, Refusal> {
        Ok(found(&it.provider_session, vec![said(false, "a needle")]))
    };
    let ps2 = PieceSource { masks: &masks[from..], budget: bots_chats::HUGE_BYTES, read_piece: &read_p2 };
    let out2 = search_chats_in_with(&items[from..], &terms("needle"), 10, Instant::now() + Duration::from_secs(3600), &ways[from..], &never, true, Some(ps2));
    let next2 = crate::ipc::find_words::next_after(&out2, &items, from);
    let seen: Vec<&str> = out2.hits.iter().map(|h| h.handle.as_str()).collect();
    assert_eq!(seen, ["claude:c1", "claude:c2"]);
    assert_eq!((out2.looked, out2.cut, next2), (2, None, None));
}
