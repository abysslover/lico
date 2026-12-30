//! The time of a search of the conversations (`M25-P28c-5`): a record that is being read when the call's time comes is not waited for, whatever way it is read, and the search answers in time with what it has.

use super::tests::{found, item, said, terms};
use super::*;
use std::time::Duration;

const T0: u64 = 1_795_000_000;

#[test]
fn a_record_of_any_way_whose_read_ends_at_the_deadline_is_not_counted_and_the_call_ends_there() {
    let items: Vec<ChatItem> = (0..3).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    for interrupted in [Way::Plain, Way::Deep] {
        let read = |it: &ChatItem, way: Way| -> Result<Found, Refusal> {
            if way == interrupted {
                std::thread::sleep(Duration::from_millis(60)); // the reader stops at the deadline of its thread and says it could not read
                return Err(Refusal::Unreadable);
            }
            Ok(found(&it.provider_session, vec![said(false, "a needle")]))
        };
        let others = if interrupted == Way::Plain { Way::Deep } else { Way::Plain };
        let ways = [others, interrupted, others];
        let out = search_chats(&items, &terms("needle"), 10, Instant::now() + Duration::from_millis(30), &ways, &read);
        assert_eq!(
            (out.read, out.passed, out.looked, out.cut, out.matched),
            (1, 0, 1, Some("time"), 1),
            "{interrupted:?}: the one before was read; the one that the time came in is neither read nor passed nor looked at, and the one after is not tried"
        );
    }
}

#[test]
fn a_record_that_cannot_be_read_with_time_to_spare_is_passed_over_as_ever_and_the_search_goes_on() {
    let items: Vec<ChatItem> = (0..3).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let read = |it: &ChatItem, _: Way| -> Result<Found, Refusal> { if it.provider_session == "c1" { Err(Refusal::Unreadable) } else { Ok(found(&it.provider_session, vec![said(false, "a needle")])) } };
    let out = search_chats(&items, &terms("needle"), 10, Instant::now() + Duration::from_secs(3600), &[], &read);
    assert_eq!((out.read, out.passed, out.looked, out.cut, out.matched), (3, 1, 3, None, 2));
}

#[test]
fn the_narrowing_by_the_index_has_the_first_half_of_the_call_and_none_when_the_time_is_gone() {
    let now = Instant::now();
    assert_eq!(narrowing_time(now, now + Duration::from_secs(3)), now + Duration::from_millis(1500), "half of what the call has left");
    assert_eq!(narrowing_time(now, now), now, "no time left: none for the narrowing");
    assert_eq!(narrowing_time(now, now - Duration::from_secs(1)), now, "a deadline that has passed does not give it a time before now");
}

#[test]
fn a_record_is_read_bound_by_the_deadline_of_the_call_whatever_the_way_and_the_thread_has_none_after() {
    let items: Vec<ChatItem> = (0..3).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let deadline = Instant::now() + Duration::from_secs(3600);
    let seen = std::cell::RefCell::new(Vec::new());
    let read = |it: &ChatItem, way: Way| -> Result<Found, Refusal> {
        seen.borrow_mut().push((way, lico_records::testing::until_now()));
        Ok(found(&it.provider_session, vec![said(false, "a needle")]))
    };
    let huge = Way::Huge { pieces: 1, left: 0 };
    let ways = [Way::Plain, Way::Deep, huge];
    assert_eq!(lico_records::testing::until_now(), None, "no deadline before the search");
    let out = search_chats(&items, &terms("needle"), 10, deadline, &ways, &read);
    assert_eq!(out.read, 3);
    assert_eq!(*seen.borrow(), vec![(Way::Plain, Some(deadline)), (Way::Deep, Some(deadline)), (huge, Some(deadline))], "each read, of every way, is bound by the deadline of the call");
    assert_eq!(lico_records::testing::until_now(), None, "and the thread has none when the search is over");
}

#[test]
fn plain_or_deep_deadline_on_first_record_advances_next_after() {
    let items: Vec<ChatItem> = (0..3).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    for interrupted in [Way::Plain, Way::Deep] {
        let ways = [interrupted, Way::Plain, Way::Plain];
        let read_p1 = |it: &ChatItem, _: Way| -> Result<Found, Refusal> {
            if it.provider_session == "c0" {
                std::thread::sleep(Duration::from_millis(60));
                return Err(Refusal::Unreadable);
            }
            Ok(found(&it.provider_session, vec![said(false, "a needle")]))
        };
        let out1 = search_chats_in(&items, &terms("needle"), 10, Instant::now() + Duration::from_millis(30), &ways, &read_p1, true);
        let next1 = crate::ipc::find_words::next_after(&out1, &items, 0);
        assert_eq!(
            (out1.looked, out1.spent, out1.cut, next1.as_deref()),
            (1, 1, Some("time"), Some("claude:c0")),
            "{interrupted:?}: first record hitting deadline must advance past c0 so page 2 reaches c1 and c2"
        );
        let from = items.iter().position(|it| handle_of(it) == next1.as_deref().unwrap()).unwrap() + 1;
        let read_p2 = |it: &ChatItem, _: Way| -> Result<Found, Refusal> { Ok(found(&it.provider_session, vec![said(false, "a needle")])) };
        let out2 = search_chats_in(&items[from..], &terms("needle"), 10, Instant::now() + Duration::from_secs(3600), &ways[from..], &read_p2, true);
        let seen: Vec<&str> = out2.hits.iter().map(|h| h.handle.as_str()).collect();
        assert_eq!(seen, ["claude:c1", "claude:c2"]);
    }
}
