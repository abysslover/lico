//! Tests of the rules of the telling (M27-P02): which step each state of a delivery and of the session takes, and the words of the notice. Pure: no session, no clock.

use super::*;
use crate::cards::Ask;
use crate::testing::scratch;
use crate::Board;

const IDLE: Stand = Stand::Idle { over_limit: false, can_compact: false };
const IDLE_BIG: Stand = Stand::Idle { over_limit: false, can_compact: true };
const RED: Stand = Stand::Idle { over_limit: true, can_compact: false };

fn delivery(state: &str, told: i64, change_due: bool) -> Delivery {
    Delivery { card: 1, lineage: "s1".into(), answered_at: 0, told, last_told_at: 0, state: state.into(), first_ack_at: 0, compacted: false, turns_started: 0, told_option: if told > 0 { "A".into() } else { String::new() }, change_due }
}

fn pending() -> Delivery {
    delivery("pending", 0, false)
}

#[test]
fn a_session_at_work_is_told_at_once_and_an_idle_one_is_told_or_compacted_first() {
    assert_eq!(plan(&pending(), Stand::Busy, false), Step::Tell, "folded into the turn that runs");
    assert_eq!(plan(&pending(), IDLE, false), Step::Tell);
    assert_eq!(plan(&pending(), IDLE_BIG, false), Step::Compact, "an idle session is a finished task: compact, then tell");
}

#[test]
fn a_session_over_the_limit_is_never_woken_or_compacted_and_the_card_waits() {
    assert_eq!(plan(&pending(), RED, false), Step::Wait);
    assert_eq!(plan(&delivery("waiting", 0, false), RED, false), Step::Nothing, "already waiting: nothing to write again");
    let both = Stand::Idle { over_limit: true, can_compact: true };
    assert_eq!(plan(&pending(), both, false), Step::Wait, "over the limit wins over compaction");
}

#[test]
fn no_live_session_means_waiting_and_a_delivery_that_waits_is_told_when_a_session_comes() {
    assert_eq!(plan(&pending(), Stand::Gone, false), Step::Wait);
    assert_eq!(plan(&delivery("waiting", 0, false), Stand::Gone, false), Step::Nothing);
    assert_eq!(plan(&delivery("waiting", 0, false), IDLE, false), Step::Tell, "a successor session of the lineage takes it");
    assert_eq!(plan(&delivery("waiting", 0, false), Stand::Busy, false), Step::Tell);
}

#[test]
fn a_session_that_waits_for_the_persons_answer_is_not_typed_into() {
    assert_eq!(plan(&pending(), Stand::Blocked, false), Step::Nothing);
    assert_eq!(plan(&delivery("told", 1, true), Stand::Blocked, false), Step::Nothing, "neither the answer nor a change");
}

/// M27-P04 (D12): the P02 pinned a second and third telling a minute apart and a stall after ten minutes. A delivery counts as read now: whatever the session does and however long it takes, a told
/// delivery is never told again and never stalls. This test replaces the two P02 tests that pinned the repeat and the stall.
#[test]
fn a_told_delivery_counts_as_read_it_is_never_told_again_and_never_stalls() {
    for state in ["told", "seen", "started", "done"] {
        for stand in [Stand::Busy, Stand::Gone, Stand::Blocked, IDLE, IDLE_BIG, RED] {
            assert_eq!(plan(&delivery(state, 1, false), stand, false), Step::Nothing, "{state} {stand:?}");
            assert_eq!(plan(&delivery(state, 3, false), stand, false), Step::Nothing, "{state} {stand:?}");
        }
    }
}

#[test]
fn an_answer_that_was_acknowledged_before_it_was_told_is_left_alone() {
    for state in ["seen", "started", "done"] {
        assert_eq!(plan(&delivery(state, 0, false), Stand::Busy, false), Step::Nothing, "{state}: the asker read it in a list and acknowledged: nothing to tell");
    }
}

/// M27-P04 (D13): a change is one line, into a turn that runs, never waking or compacting anyone.
#[test]
fn a_change_is_told_only_into_a_turn_that_runs_and_never_wakes_compacts_or_reaches_a_session_that_cannot_take_it() {
    for state in ["told", "seen", "started"] {
        assert_eq!(plan(&delivery(state, 1, true), Stand::Busy, false), Step::Change, "{state}");
        for stand in [IDLE, IDLE_BIG, RED, Stand::Gone, Stand::Blocked] {
            assert_eq!(plan(&delivery(state, 1, true), stand, false), Step::Nothing, "{state} {stand:?}: a change never wakes a session");
        }
    }
    assert_eq!(plan(&delivery("told", 1, false), Stand::Busy, false), Step::Nothing, "nothing due, nothing told");
    assert_eq!(plan(&delivery("done", 1, true), Stand::Busy, false), Step::Nothing, "a card the asker finished is not told of a change");
    assert_eq!(plan(&delivery("pending", 0, true), Stand::Busy, false), Step::Tell, "a delivery never told gets its one telling, whole, and not a line");
}

fn card_and_answer(options: &str, option: &str, note: &str, not_approved: &str) -> (Card, Answer) {
    let dir = scratch();
    let mut b = Board::open(&dir.join("board.sqlite")).unwrap();
    let id = b.ask(&Ask { title: "Deploy the build?", options, not_approved, asker: "s1", ..Ask::default() }).unwrap().0.id;
    let card = b.answer(id, option, note, "terminal").unwrap();
    (card, b.answer_get(id).unwrap())
}

const OPTIONS: &str = r#"[{"id":"A","text":"ship it"},{"id":"B","text":"wait"}]"#;

#[test]
fn the_notice_names_the_card_the_choice_in_the_options_words_and_what_to_do_next() {
    let (card, answer) = card_and_answer(OPTIONS, "A", "", "");
    let text = told_text("09:30", &card, &answer);
    assert_eq!(
        text,
        format!("[from lico | 09:30 | decision {id}]\nYour card {id}, \"Deploy the build?\": the person chose A (ship it).\nAct on it, then reply with the tool decision (action ack, card {id}, seen).", id = card.id)
    );
}

#[test]
fn the_notice_carries_the_note_and_what_the_card_did_not_approve_and_never_says_it_is_again() {
    let (card, answer) = card_and_answer(OPTIONS, "B", "after the 3rd", "no schema change");
    let text = told_text("09:31", &card, &answer);
    assert!(!text.contains("Again"), "there is no second telling any more (M27-P04): {text}");
    assert!(text.contains("chose B (wait). Their note: \"after the 3rd\"."), "{text}");
    assert!(text.contains("\nNot approved: no schema change\n"), "{text}");
    let (card, answer) = card_and_answer(OPTIONS, "other", "do half of it", "");
    assert!(told_text("09:32", &card, &answer).contains("the person chose their own words. Their note: \"do half of it\"."));
}

#[test]
fn a_long_note_is_cut_at_a_character_and_the_agent_is_told_where_to_read_the_rest() {
    let note = "한".repeat(NOTE_CUT); // three bytes each: the cut falls inside a character
    let (card, answer) = card_and_answer(OPTIONS, "other", &note, "");
    let text = told_text("09:33", &card, &answer);
    assert!(text.contains("(cut here; the tool decision, action get, card"), "{text}");
    assert!(text.len() < NOTE_CUT + 400, "the notice stays small: {}", text.len());
    assert!(text.contains("한한한"));
}

fn answer_of(option: &str, note: &str) -> Answer {
    Answer { card: 12, option: option.into(), note: note.into(), by: "window".into(), at: 0, rev: 2, tell: true }
}

#[test]
fn a_change_is_one_line_with_the_option_told_before_and_the_one_that_stands_and_never_the_card() {
    let text = change_text("09:40", 12, "B", &answer_of("C", ""), false);
    assert_eq!(text, "[from lico | 09:40 | decision 12]\nDecision 12 changed by the owner: was B, now C.");
    let text = change_text("09:40", 12, "B", &answer_of("C", "told you in the chat\nafter the 3rd"), false);
    assert_eq!(text, "[from lico | 09:40 | decision 12]\nDecision 12 changed by the owner: was B, now C. Note: told you in the chat after the 3rd.");
    assert_eq!(text.lines().count(), 2, "the host's header and one line");
    assert!(text.is_ascii() && !text.contains("Your card") && !text.contains("Act on it"), "{text}");
}

#[test]
fn a_change_back_to_the_option_the_session_was_told_is_confirmed_not_a_change_to_itself() {
    assert_eq!(change_text("09:41", 12, "B", &answer_of("B", ""), false), "[from lico | 09:41 | decision 12]\nDecision 12 changed by the owner: was B, confirmed.");
    assert!(change_text("09:41", 12, "B", &answer_of("B", "same, with a reason"), false).ends_with("was B, confirmed. Note: same, with a reason."));
}

#[test]
fn a_long_note_of_a_change_is_cut_at_a_character_and_points_to_the_tool() {
    let note = "한".repeat(CHANGE_NOTE_CUT); // three bytes each: the cut falls inside a character
    let text = change_text("09:42", 12, "A", &answer_of("other", &note), false);
    assert!(text.contains("(cut here; the tool decision, action get, card 12,"), "{text}");
    assert!(text.len() < CHANGE_NOTE_CUT + 200, "the line stays short: {}", text.len());
    assert!(text.contains("한한한"));
}

#[test]
fn a_compaction_is_over_when_the_session_was_busy_and_is_idle_again_or_when_it_never_started_within_the_moment() {
    assert_eq!(compaction(1_000, 0, false, false), Compaction::Running, "just sent: give the program a moment to start");
    assert_eq!(compaction(COMPACT_START_MS, 0, false, false), Compaction::Over, "never seen at work: it was quick, or the command was not taken: tell");
    assert_eq!(compaction(5_000, 0, false, true), Compaction::Running);
    assert_eq!(compaction(5_000, 0, true, true), Compaction::Running);
    assert_eq!(compaction(5_000, 0, true, false), Compaction::Over, "busy before, idle now");
    assert_eq!(compaction(COMPACT_PATIENCE_MS, 0, true, true), Compaction::GaveUp, "a compaction that does not end is not waited for");
}

#[test]
fn the_line_for_a_new_session_names_each_waiting_card_and_the_choice_and_nothing_else() {
    let (first, a1) = card_and_answer(OPTIONS, "A", "", "");
    let (second, a2) = card_and_answer(OPTIONS, "other", "later", "");
    let text = waiting_text("10:05", &[(first.clone(), a1), (second.clone(), a2)]);
    assert_eq!(
        text,
        format!(
            "[from lico | 10:05 | decisions]\nThe person answered cards of an earlier session of this project, and nobody has been told:\n- card {a}, \"Deploy the build?\": A (ship it). Read it with the tool decision (action get, card {a}).\n- card {b}, \"Deploy the build?\": their own words. Read it with the tool decision (action get, card {b}).\n",
            a = first.id,
            b = second.id
        )
    );
}

fn automatic(b: &mut Board, title: &str) -> i64 {
    b.ask(&Ask { title, options: OPTIONS, recommendation: "A. it is small", not_approved: "pushing", asker: "s1", ..Ask::default() }).unwrap().0.id
}

#[test]
fn an_automatic_decision_is_told_as_one_with_the_wish_to_go_on_asking() {
    let dir = scratch();
    let mut b = Board::open(&dir.join("board.sqlite")).unwrap();
    let id = automatic(&mut b, "Deploy the build?");
    b.decide_open().unwrap();
    let (card, answer) = (b.card_get(id).unwrap(), b.answer_get(id).unwrap());
    let text = told_text("02:14", &card, &answer);
    assert!(text.contains("decided automatically while the person is away: A (ship it), the option you recommended.") && !text.contains("the person chose"), "{text}");
    for part in ["Not approved: pushing\n", "It counts as their answer.", "Keep asking a card for each choice that is theirs, as often as when they sit here", "action ack, card"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(waiting_text("02:15", &[(card, answer)]).contains("A (ship it) (decided automatically while they are away)"));
}

#[test]
fn a_correction_of_an_automatic_decision_wakes_a_session_that_rests_and_asks_for_what_was_built_on_it() {
    let due = delivery("told", 1, true);
    assert_eq!((plan(&due, IDLE, true), plan(&due, Stand::Busy, true)), (Step::Change, Step::Change));
    for stand in [RED, Stand::Gone, Stand::Blocked] {
        assert_eq!(plan(&due, stand, true), Step::Nothing, "{stand:?}");
    }
    let text = change_text("08:00", 12, "A", &answer_of("B", "not yet"), true);
    assert!(text.contains("changed by the owner: was A, now B. Note: not yet. It was decided automatically while they were away, and is not what they want: put right"), "{text}");
    assert!(!change_text("08:00", 12, "A", &answer_of("A", ""), true).contains("not what they want"), "one that is kept asks for nothing");
    let again = change_text("02:20", 12, "A", &Answer { by: "auto".into(), ..answer_of("B", "") }, false);
    assert_eq!(again, "[from lico | 02:20 | decision 12]\nDecision 12 decided automatically again: was A, now B.");
}
