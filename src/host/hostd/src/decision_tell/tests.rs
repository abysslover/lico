//! Tests of the rules of the telling (M27-P02): which step each state of a delivery and of the session takes, and the words of the notice. Pure: no session, no clock.

use super::*;
use crate::board::cards::Ask;
use crate::board::db_tests::scratch;
use crate::board::Board;

const IDLE: Stand = Stand::Idle { over_limit: false, can_compact: false };
const IDLE_BIG: Stand = Stand::Idle { over_limit: false, can_compact: true };
const RED: Stand = Stand::Idle { over_limit: true, can_compact: false };

fn delivery(state: &str, told: i64, first_told_at: i64, last_told_at: i64) -> Delivery {
    Delivery { card: 1, lineage: "s1".into(), answered_at: 0, told, last_told_at, first_told_at, state: state.into(), first_ack_at: 0, compacted: false, turns_started: 0 }
}

fn pending() -> Delivery {
    delivery("pending", 0, 0, 0)
}

#[test]
fn a_session_at_work_is_told_at_once_and_an_idle_one_is_told_or_compacted_first() {
    assert_eq!(plan(5, &pending(), Stand::Busy), Step::Tell, "folded into the turn that runs");
    assert_eq!(plan(5, &pending(), IDLE), Step::Tell);
    assert_eq!(plan(5, &pending(), IDLE_BIG), Step::Compact, "an idle session is a finished task: compact, then tell");
}

#[test]
fn a_session_over_the_limit_is_never_woken_or_compacted_and_the_card_waits() {
    assert_eq!(plan(5, &pending(), RED), Step::Wait);
    assert_eq!(plan(5, &delivery("waiting", 0, 0, 0), RED), Step::Nothing, "already waiting: nothing to write again");
    let both = Stand::Idle { over_limit: true, can_compact: true };
    assert_eq!(plan(5, &pending(), both), Step::Wait, "over the limit wins over compaction");
}

#[test]
fn no_live_session_means_waiting_and_a_delivery_that_waits_is_told_when_a_session_comes() {
    assert_eq!(plan(5, &pending(), Stand::Gone), Step::Wait);
    assert_eq!(plan(5, &delivery("waiting", 0, 0, 0), Stand::Gone), Step::Nothing);
    assert_eq!(plan(5, &delivery("waiting", 0, 0, 0), IDLE), Step::Tell, "a successor session of the lineage takes it");
    assert_eq!(plan(5, &delivery("waiting", 0, 0, 0), Stand::Busy), Step::Tell);
}

#[test]
fn a_session_that_waits_for_the_persons_answer_is_not_typed_into() {
    assert_eq!(plan(5, &pending(), Stand::Blocked), Step::Nothing);
    assert_eq!(plan(5, &delivery("told", 1, 0, 0), Stand::Blocked), Step::Nothing);
}

#[test]
fn a_retelling_is_a_minute_apart_at_most_three_and_only_into_a_turn_that_runs() {
    let told = |n: i64, at: i64| delivery("told", n, 1_000, at);
    assert_eq!(plan(1_000 + GAP_MS - 1, &told(1, 1_000), Stand::Busy), Step::Nothing, "not before a minute");
    assert_eq!(plan(1_000 + GAP_MS, &told(1, 1_000), Stand::Busy), Step::Tell);
    assert_eq!(plan(1_000 + 2 * GAP_MS, &told(2, 1_000 + GAP_MS), Stand::Busy), Step::Tell);
    assert_eq!(plan(1_000 + 3 * GAP_MS, &told(3, 1_000 + 2 * GAP_MS), Stand::Busy), Step::Nothing, "the third was the last");
    for stand in [IDLE, IDLE_BIG, RED] {
        assert_eq!(plan(1_000 + GAP_MS, &told(1, 1_000), stand), Step::Nothing, "a re-telling never wakes or compacts a session: {stand:?}");
    }
}

#[test]
fn ten_minutes_after_the_first_telling_without_an_acknowledgement_the_delivery_stalls_whatever_the_session_does() {
    let told = delivery("told", 3, 1_000, 121_000);
    assert_eq!(plan(1_000 + STALL_MS - 1, &told, Stand::Busy), Step::Nothing);
    for stand in [Stand::Busy, IDLE, RED, Stand::Gone, Stand::Blocked] {
        assert_eq!(plan(1_000 + STALL_MS, &told, stand), Step::Stall, "{stand:?}");
    }
    assert_eq!(plan(1_000 + STALL_MS, &delivery("pending", 0, 0, 0), IDLE), Step::Tell, "the ten minutes run from the first telling, not from the answer");
}

#[test]
fn a_delivery_that_was_acknowledged_or_stalled_is_left_alone() {
    for state in ["seen", "started", "done", "stalled"] {
        assert_eq!(plan(9_999_999, &delivery(state, 2, 1_000, 61_000), Stand::Busy), Step::Nothing, "{state}");
    }
}

fn card_and_answer(options: &str, option: &str, note: &str, not_approved: &str) -> (Card, Answer) {
    let mut b = Board::open(&scratch().join("board.sqlite")).unwrap();
    let id = b.ask(&Ask { title: "Deploy the build?", options, not_approved, asker: "s1", ..Ask::default() }).unwrap().0.id;
    let card = b.answer(id, option, note, "terminal").unwrap();
    (card, b.answer_get(id).unwrap())
}

const OPTIONS: &str = r#"[{"id":"A","text":"ship it"},{"id":"B","text":"wait"}]"#;

#[test]
fn the_notice_names_the_card_the_choice_in_the_options_words_and_what_to_do_next() {
    let (card, answer) = card_and_answer(OPTIONS, "A", "", "");
    let text = told_text("09:30", &card, &answer, None);
    assert_eq!(
        text,
        format!("[from lico | 09:30 | decision {id}]\nYour card {id}, \"Deploy the build?\": the person chose A (ship it).\nAct on it, then reply with the tool decision (action ack, card {id}, seen).", id = card.id)
    );
}

#[test]
fn the_notice_carries_the_note_and_what_the_card_did_not_approve_and_says_when_it_is_again() {
    let (card, answer) = card_and_answer(OPTIONS, "B", "after the 3rd", "no schema change");
    let text = told_text("09:31", &card, &answer, Some((2, 3)));
    assert!(text.contains("Again (2 of 3): Your card"), "{text}");
    assert!(text.contains("chose B (wait). Their note: \"after the 3rd\"."), "{text}");
    assert!(text.contains("\nNot approved: no schema change\n"), "{text}");
    let (card, answer) = card_and_answer(OPTIONS, "other", "do half of it", "");
    assert!(told_text("09:32", &card, &answer, None).contains("the person chose their own words. Their note: \"do half of it\"."));
}

#[test]
fn a_long_note_is_cut_at_a_character_and_the_agent_is_told_where_to_read_the_rest() {
    let note = "한".repeat(NOTE_CUT); // three bytes each: the cut falls inside a character
    let (card, answer) = card_and_answer(OPTIONS, "other", &note, "");
    let text = told_text("09:33", &card, &answer, None);
    assert!(text.contains("(cut here; the tool decision, action get, card"), "{text}");
    assert!(text.len() < NOTE_CUT + 400, "the notice stays small: {}", text.len());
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
