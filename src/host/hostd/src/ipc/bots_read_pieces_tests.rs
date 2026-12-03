//! The pieces of a long record in a search of the conversations (`M25-P28e`): what the call counts and what the answer says of the pieces that its budget left, tried on lists and records made here.

use super::tests::{bot, found, item, said, terms};
use super::*;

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
