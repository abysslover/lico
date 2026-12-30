//! Tests of the revision of a board and the wait for its change (M27-P04c, `Boards::rev` and `Boards::wait_change`): a read changes nothing, every write that reaches the file raises the number, one board does not
//! wake the wait on another, and a wait ends at once, when the board changes or when its time is over. Each test works in a temporary folder of its own.

use super::cards::Ask;
use crate::testing::scratch;
use super::*;

const ID: &str = "ba9876543210";
const OTHER: &str = "0123456789ab";
const YES_NO: &str = r#"[{"id":"A","text":"yes"},{"id":"B","text":"no"}]"#;

fn ask(boards: &Boards, id: &str, title: &str) -> i64 {
    boards.with(id, |b| b.ask(&Ask { title, body: "", options: YES_NO, asker: "s1", ..Ask::default() }).map(|c| c.0.id)).unwrap()
}

#[test]
fn a_read_leaves_the_revision_alone_and_every_write_raises_it() {
    let state = scratch();
    let boards = Boards::new(&state);
    let first = boards.rev(ID);
    for _ in 0..3 {
        boards.with(ID, |b| b.tab_page(tabs::Tab::All, None, 50).map(|_| ())).unwrap();
        boards.with(ID, |b| b.tab_counts().map(|_| ())).unwrap();
    }
    assert_eq!(boards.rev(ID), first, "reading a board, again and again, changes nothing: an open Dashboard that is idle wakes nobody");
    let card = ask(&boards, ID, "one");
    let asked = boards.rev(ID);
    assert!(asked > first, "a card made");
    boards.with(ID, |b| b.answer(card, "A", "", "window").map(|_| ())).unwrap();
    let answered = boards.rev(ID);
    assert!(answered > asked, "an answer");
    boards.with(ID, |b| b.delivery_told(card, 5, false, false).map(|_| ())).unwrap();
    assert!(boards.rev(ID) > answered, "the telling moves the card from one tab to another: that is a change too");
}

#[test]
fn a_refused_write_that_changed_nothing_leaves_the_revision_alone_and_a_board_has_its_own_number() {
    let state = scratch();
    let boards = Boards::new(&state);
    let card = ask(&boards, ID, "one");
    let before = boards.rev(ID);
    let other = boards.rev(OTHER);
    assert_eq!(boards.with(ID, |b| b.answer(card, "Z", "", "window").map(|_| ())).err(), Some(Error::Refused("bad_option")));
    assert_eq!(boards.rev(ID), before, "an answer that was refused wrote nothing");
    ask(&boards, OTHER, "elsewhere");
    assert_eq!(boards.rev(ID), before, "a card of another project does not move this board");
    assert!(boards.rev(OTHER) > other);
}

#[test]
fn a_host_that_was_restarted_does_not_repeat_a_number_a_window_may_still_hold() {
    let state = scratch();
    let before = {
        let boards = Boards::new(&state);
        ask(&boards, ID, "one");
        ask(&boards, ID, "two");
        boards.rev(ID)
    };
    std::thread::sleep(Duration::from_millis(3));
    let after = Boards::new(&state).rev(ID);
    assert_ne!(after, before);
    assert!(after > before, "and the number goes on upward");
}

#[test]
fn a_wait_for_a_revision_that_is_not_the_current_one_ends_at_once() {
    let state = scratch();
    let boards = Boards::new(&state);
    let now = boards.rev(ID);
    let started = Instant::now();
    assert_eq!(boards.wait_change(ID, now.wrapping_sub(7), Duration::from_secs(30)), now);
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
}

#[test]
fn a_wait_on_a_board_that_does_not_change_lasts_its_time_and_says_the_same_number() {
    let state = scratch();
    let boards = Boards::new(&state);
    let now = boards.rev(ID);
    let started = Instant::now();
    assert_eq!(boards.wait_change(ID, now, Duration::from_millis(150)), now);
    assert!(started.elapsed() >= Duration::from_millis(140), "the wait was cut short: {:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_wait_ends_when_another_thread_changes_the_board_and_not_when_another_board_changes() {
    let state = scratch();
    let boards = Arc::new(Boards::new(&state));
    let now = boards.rev(ID);
    let writer = {
        let boards = boards.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            ask(&boards, OTHER, "noise on another board");
            std::thread::sleep(Duration::from_millis(100));
            ask(&boards, ID, "the card the window waits for");
        })
    };
    let started = Instant::now();
    let seen = boards.wait_change(ID, now, Duration::from_secs(20));
    let took = started.elapsed();
    writer.join().unwrap();
    assert!(seen > now);
    assert!(took >= Duration::from_millis(190), "the other board's card ended the wait: {took:?}");
    assert!(took < Duration::from_secs(10), "the change did not end the wait: {took:?}");
}

#[test]
fn a_board_that_is_purged_or_set_aside_ends_the_waits_on_it() {
    let state = scratch();
    let folder = scratch();
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    let id = project::for_folder(&state, &folder).unwrap().id;
    let boards = Boards::new(&state);
    ask(&boards, &id, "one");
    let now = boards.rev(&id);
    boards.aside(&id).unwrap();
    let aside = boards.rev(&id);
    assert!(aside > now, "set aside");
    ask(&boards, &id, "a new board");
    let again = boards.rev(&id);
    boards.purge(&id).unwrap();
    assert!(boards.rev(&id) > again, "purged");
}

#[test]
fn asking_again_for_a_delivery_that_already_waits_changes_nothing_so_a_waiting_card_does_not_wake_a_window_at_every_tick() {
    let state = scratch();
    let boards = Boards::new(&state);
    let card = ask(&boards, ID, "one");
    boards.with(ID, |b| b.answer(card, "A", "", "window").map(|_| ())).unwrap();
    boards.with(ID, |b| b.delivery_wait(card, 5).map(|_| ())).unwrap();
    let waiting = boards.rev(ID);
    for _ in 0..3 {
        boards.with(ID, |b| b.delivery_wait(card, 6).map(|_| ())).unwrap();
        boards.with(ID, |b| b.deliveries_live().map(|_| ())).unwrap();
    }
    assert_eq!(boards.rev(ID), waiting, "the tick of the host looks at the live deliveries again and again: that is not a change");
}
