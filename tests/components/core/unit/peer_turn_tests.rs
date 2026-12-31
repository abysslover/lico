//! The rules of the state a session keeps of the exchange between agents: who is answered now, who waits, what a turn that ended tells, and what a cancelled call leaves.

use super::*;

/// What a finished turn tells, in one line a test can compare.
fn told(done: Option<PeerDone>) -> String {
    match done {
        None => "nothing".into(),
        Some(PeerDone::Reply { caller_id, from_id, from_label, call_id, round, reply_text, explicit_sent, settled, assistant_text, also }) => {
            let also: String = also.iter().map(|((who, cid, r), text)| format!(" also to {who} call {cid:?} round {r} text {text:?}")).collect();
            format!("reply to {caller_id} from {from_id}/{from_label} call {call_id:?} round {round} text {reply_text:?} sent {explicit_sent} settled {settled:?} said {assistant_text:?}{also}")
        }
        Some(PeerDone::AssistantTurn { from_id, assistant_text, settled }) => format!("turn of {from_id} said {assistant_text:?} settled {settled:?}"),
    }
}

fn call(caller: &str, id: Option<&str>, round: u32) -> (String, Option<String>, u32) {
    (caller.to_string(), id.map(str::to_string), round)
}

fn open(caller: &str, id: Option<&str>, round: u32, sent: bool) -> Option<(String, Option<String>, u32, bool)> {
    Some((caller.to_string(), id.map(str::to_string), round, sent))
}

fn slot(call_id: &str, round: u32) -> (String, String, u32) {
    ("s00000000000000aa".to_string(), call_id.to_string(), round)
}

fn carried(call_id: &str, round: u32, continued: bool) -> Option<(String, String, u32, bool)> {
    Some(("s00000000000000aa".to_string(), call_id.to_string(), round, continued))
}

fn of_call(call_id: &str, round: u32) -> Turn {
    Turn { carried: carried(call_id, round, false), ..Turn::default() }
}

/// A question of another session, as the host takes it: the call begins, then its input is with the program.
fn question(turn: &mut PeerTurn, caller: &str, id: &str) {
    turn.begin_call(caller, Some(id.into()), 1);
    turn.on_record_question();
}

/// What each turn that is still to end is for: a letter for the person, the caller of a question, the call of a reply, or nothing.
fn waiting(turn: &PeerTurn) -> Vec<String> {
    let name = |t: &Turn| t.ask.as_ref().map(|a| a.0.clone()).or(t.carried.as_ref().map(|c| c.1.clone())).unwrap_or_else(|| if t.person { "P" } else { "-" }.into());
    turn.turns.iter().map(name).collect()
}

fn finish(turn: &mut PeerTurn) -> String {
    told(turn.finish("me", "Me".to_string()))
}

#[test]
fn a_call_opens_a_turn_for_its_caller_and_the_lines_said_in_it_are_the_reply() {
    let mut turn = PeerTurn::default();
    assert!(!turn.is_answering("a") && turn.call_id_with("a").is_none());
    turn.begin_call("a", Some("c1".into()), 0);
    assert_eq!(turn.active, open("a", Some("c1"), 1, false), "a round is one at least, and nothing was sent yet");
    assert!(turn.is_answering("a") && !turn.is_answering("b"));
    assert_eq!(turn.call_id_with("a").as_deref(), Some("c1"));
    turn.push_line("first");
    turn.push_line("second");
    assert_eq!((turn.reply_buf.as_str(), turn.assistant_buf.as_str()), ("first\nsecond", "first\nsecond"), "one line break between two lines and none before the first");
    assert_eq!(finish(&mut turn), r#"reply to a from me/Me call Some("c1") round 1 text "first\nsecond" sent false settled [] said "first\nsecond""#);
    assert!(turn.active.is_none() && turn.reply_buf.is_empty() && turn.assistant_buf.is_empty() && !turn.is_answering("a"), "the turn is closed and holds nothing");
    assert_eq!(finish(&mut turn), "nothing");
}

#[test]
fn what_is_said_while_no_call_is_open_is_no_reply_and_such_a_turn_tells_only_when_it_names_someone() {
    let mut turn = PeerTurn::default();
    turn.push_line("just words");
    assert_eq!((turn.reply_buf.as_str(), turn.assistant_buf.as_str()), ("", "just words"), "nobody asked: there is no reply to fill");
    assert_eq!(finish(&mut turn), "nothing");
    turn.push_line("ask @reader what it found");
    assert_eq!(finish(&mut turn), r#"turn of me said "ask @reader what it found" settled []"#);
    turn.push_line("a\u{202e}b");
    assert!(!turn.assistant_buf.contains('\u{202e}'), "a line passes the same cleaning as every record before it is kept for another session");
}

#[test]
fn a_message_sent_to_the_caller_in_its_turn_is_marked_on_the_reply_and_one_to_another_session_is_not() {
    let mut turn = PeerTurn::default();
    assert_eq!(turn.note_outbound_to("a"), None, "no turn is open");
    turn.begin_call("a", Some("c1".into()), 4);
    assert_eq!(turn.note_outbound_to("b"), None);
    assert!(finish(&mut turn).contains("round 4 text \"\" sent false"), "a message to another session is no answer to the caller");
    turn.begin_call("a", Some("c1".into()), 4);
    assert_eq!(turn.note_outbound_to("a"), Some((Some("c1".to_string()), 4)), "the call and the round it answers");
    turn.push_line("@a here it is");
    turn.sent_in_turn = true;
    assert_eq!(finish(&mut turn), r#"reply to a from me/Me call Some("c1") round 4 text "@a here it is" sent true settled [] said """#, "what was sent in the turn is not told again as what was said");
    assert!(!turn.sent_in_turn, "the mark is of that turn alone");
}

#[test]
fn the_reply_and_what_was_said_are_bounded_and_a_line_over_the_bound_is_cut() {
    let mut turn = PeerTurn::default();
    turn.begin_call("a", None, 1);
    let long = "x".repeat(20 * 1024);
    turn.push_line(&long);
    assert_eq!((turn.assistant_buf.len(), turn.reply_buf.len()), (16 * 1024, 20 * 1024), "what was said holds 16 KiB, a reply 32 KiB");
    turn.push_line(&long);
    assert_eq!((turn.assistant_buf.len(), turn.reply_buf.len()), (16 * 1024, 32 * 1024));
    assert_eq!(turn.reply_buf.as_bytes()[20 * 1024], b'\n', "the second line begins after a line break and is cut at the bound");
    turn.push_line("more");
    assert_eq!((turn.assistant_buf.len(), turn.reply_buf.len()), (16 * 1024, 32 * 1024), "a full buffer takes no more, not even a line break");
}

#[test]
fn each_question_is_answered_by_its_own_turn_and_what_the_person_asks_between_them_by_none() {
    let mut turn = PeerTurn::default();
    question(&mut turn, "a", "c1");
    turn.on_record_input(true);
    question(&mut turn, "x", "c2");
    assert_eq!((turn.active.clone(), waiting(&turn)), (open("a", Some("c1"), 1, false), vec!["-".to_string(), "P".into(), "x".into()]), "the running turn's question is open, and the others wait in their own turns");
    turn.push_line("for a");
    assert_eq!(finish(&mut turn), r#"reply to a from me/Me call Some("c1") round 1 text "for a" sent false settled [] said "for a""#);
    assert!(turn.active.is_none(), "the person's turn answers no session");
    turn.push_line("a word for the person alone");
    assert_eq!(finish(&mut turn), "nothing");
    assert!(turn.is_answering("x") && turn.reply_buf.is_empty());
    turn.push_line("for x");
    assert_eq!(finish(&mut turn), r#"reply to x from me/Me call Some("c2") round 1 text "for x" sent false settled [] said "for x""#);
    assert!(turn.active.is_none() && turn.turns.is_empty());
}

#[test]
fn a_turn_that_only_waits_for_its_own_work_answers_who_asked_and_what_waited_goes_into_it() {
    let mut turn = PeerTurn::default();
    question(&mut turn, "a", "c1");
    turn.push_line("for a");
    question(&mut turn, "b", "c2");
    turn.last_waits();
    assert!(turn.answers_a_session());
    let done = turn.rests("me", "Me".into()).map(|done| matches!(done, PeerDone::Reply { ref caller_id, ref reply_text, .. } if caller_id == "a" && reply_text == "for a"));
    assert_eq!((done, turn.active.is_none(), turn.turns.len()), (Some(true), true, 2), "a has its answer, and the turn and the input that waited are still to end");
    turn.push_line("a word between");
    turn.merge_steered_turn();
    assert_eq!((turn.active.clone(), turn.reply_buf.as_str(), turn.turns.len()), (open("b", Some("c2"), 1, false), "", 1), "taken into the turn that is open");
    turn.push_line("for b");
    assert!(turn.rests("me", "Me".into()).is_some() && turn.rests("me", "Me".into()).is_none() && !turn.answers_a_session(), "each is answered once");
    assert_eq!((finish(&mut turn).as_str(), turn.turns.len()), ("nothing", 0), "the end of the turn is no second answer");
    turn.on_record_input(true);
    assert!(turn.rests("me", "Me".into()).is_none() && turn.turns.len() == 1, "a turn of the person owes no session anything");
    let mut turn = PeerTurn::default();
    turn.begin_call("c", Some("c3".into()), 1);
    turn.on_record_input(true);
    assert!(turn.rests("me", "Me".into()).is_none() && turn.active == open("c", Some("c3"), 1, false) && turn.turns.len() == 1, "a question that the program was not given yet has no answer");
}

#[test]
fn a_question_that_comes_while_a_turn_of_the_person_runs_waits_for_its_own_turn_or_for_its_words_to_be_taken_into_that_one() {
    let mut turn = PeerTurn::default();
    turn.on_record_input(true);
    turn.push_line("private");
    question(&mut turn, "a", "c1");
    assert!(turn.active.is_none() && turn.reply_buf.is_empty());
    turn.push_line("still private");
    turn.merge_steered_turn();
    assert_eq!((turn.active.clone(), turn.reply_buf.as_str(), turn.turns.len()), (open("a", Some("c1"), 1, false), "", 1), "taken into the running turn: what is said from here on is its answer");
    turn.push_line("for a");
    assert!(finish(&mut turn).contains(r#"text "for a" sent"#));
}

#[test]
fn a_second_caller_whose_words_went_into_the_same_turn_gets_what_was_said_after_them() {
    let mut turn = PeerTurn::default();
    question(&mut turn, "a", "c1");
    turn.push_line("one");
    question(&mut turn, "x", "c2");
    question(&mut turn, "a", "c3");
    turn.merge_steered_turn();
    turn.merge_steered_turn();
    assert!(turn.is_answering("a") && turn.is_answering("x") && !turn.is_answering("b"));
    assert_eq!((turn.call_id_with("x").as_deref(), turn.call_id_with("a").as_deref(), turn.call_id_with("b")), (Some("c2"), Some("c1"), None));
    turn.push_line("two");
    assert_eq!(finish(&mut turn), r#"reply to a from me/Me call Some("c1") round 1 text "one\ntwo" sent false settled [] said "one\ntwo" also to x call Some("c2") round 1 text "two""#);
    question(&mut turn, "a", "c1");
    question(&mut turn, "x", "c2");
    turn.merge_steered_turn();
    assert_eq!(turn.note_outbound_to("x"), Some((Some("c2".to_string()), 1)));
    assert!(!finish(&mut turn).contains("also"), "it has its answer already");
    assert!(turn.active.is_none() && turn.turns.is_empty(), "nobody is left who would get the next answer");
}

#[test]
fn what_is_said_to_the_person_in_the_middle_of_an_answer_is_not_in_it_and_the_work_after_it_is() {
    let mut turn = PeerTurn::default();
    question(&mut turn, "a", "c1");
    turn.push_line("begun");
    turn.on_record_input(true);
    turn.merge_steered_turn();
    turn.push_line("yes, dinner at seven");
    turn.work_goes_on();
    turn.push_line("done");
    assert!(finish(&mut turn).contains(r#"text "begun\ndone" sent"#));
    question(&mut turn, "a", "c1");
    turn.on_record_input(true);
    turn.merge_steered_turn();
    turn.push_line("yes, dinner at seven");
    let told = finish(&mut turn);
    assert!(told.contains(&format!("text {CUT_SHORT:?} sent")), "it is told that the answer is not whole, and why: {told}");
}

#[test]
fn the_words_that_a_program_took_up_belong_to_the_turn_that_runs() {
    let mut turn = PeerTurn::default();
    question(&mut turn, "a", "c1");
    turn.taken(0);
    turn.push_line("one");
    turn.on_record_input(true);
    turn.on_record_input(false);
    turn.taken(1);
    assert_eq!(waiting(&turn), ["-", "-"], "the first of the two is in the running turn, and the other still waits");
    turn.taken(0);
    assert_eq!((waiting(&turn), turn.reply_buf.as_str()), (vec!["-".to_string()], "one"));
    let mut own = PeerTurn::default();
    question(&mut own, "a", "c1");
    own.push_line("of a turn the program began by itself");
    own.taken(0);
    assert!(own.reply_buf.is_empty());
}

#[test]
fn a_call_id_that_comes_later_goes_to_the_newest_question_of_that_caller_that_has_none() {
    let mut turn = PeerTurn::default();
    for caller in ["a", "b"] {
        turn.begin_call(caller, None, 0);
        turn.on_record_question();
    }
    turn.begin_call("b", None, 1);
    turn.attach_call("b", "cb".into(), 0);
    assert_eq!(turn.queue, [call("b", Some("cb"), 1)], "the newest one, and a round is one at least");
    turn.attach_call("b", "cb2".into(), 4);
    assert_eq!(turn.turns[1].ask, Some(call("b", Some("cb2"), 4)), "then the one before it: a call that has its id keeps it");
    turn.attach_call("b", "cb3".into(), 5);
    assert_eq!((turn.queue[0].clone(), turn.turns[1].ask.clone(), turn.active.clone()), (call("b", Some("cb"), 1), Some(call("b", Some("cb2"), 4)), open("a", None, 1, false)), "no question of that caller waits without an id: nothing changes");
    turn.attach_call("a", "ca".into(), 0);
    assert_eq!(turn.active, open("a", Some("ca"), 1, false), "the caller of the running turn, when none of its questions waits");
    turn.queue.clear();
    turn.turns.truncate(1);
    for n in 0..10 { turn.begin_call(&format!("q{n}"), None, 1); }
    assert_eq!((turn.queue.len(), turn.queue.back().cloned()), (8, Some(call("q7", None, 1))), "eight callers wait at most, those that came first");
}

#[test]
fn a_cancelled_call_is_taken_out_of_every_place_that_names_it_and_no_other_call_is_touched() {
    let mut turn = PeerTurn::default();
    question(&mut turn, "a", "c1");
    question(&mut turn, "b", "c2");
    question(&mut turn, "c", "c3");
    turn.push_line("half an answer to a");
    turn.next_reply_slot = Some(slot("c2", 1));
    turn.deferred_replies.extend(["c2", "c3"].map(|id| DeferredReply { request_id: format!("r-{id}"), send_text: "sent".into(), shown_text: "shown".into(), reply_slot: Some(slot(id, 1)) }));
    turn.turns.extend([of_call("c2", 1), of_call("c3", 1)]);
    turn.begin_call("b", Some("c2".into()), 1);
    turn.hang_up("c2");
    assert_eq!((waiting(&turn), turn.queue.len()), (["-", "-", "c", "-", "c3"].map(String::from).to_vec(), 0), "a turn stays a turn, of no call");
    assert!(turn.next_reply_slot.is_none(), "the slot kept for the next input was of that call");
    assert_eq!(turn.deferred_replies.iter().map(|reply| reply.reply_slot.clone()).collect::<Vec<_>>(), [None, Some(slot("c3", 1))], "a reply that waits is still sent, to no call");
    assert_eq!((turn.active.clone(), turn.reply_buf.as_str()), (open("a", Some("c1"), 1, false), "half an answer to a"), "the running turn is of another call: it goes on");
    turn.hang_up("c1");
    assert!(turn.active.is_none() && turn.reply_buf.is_empty(), "the rest of that turn is for nobody, and not for the next caller");
    assert_eq!((finish(&mut turn), finish(&mut turn)), ("nothing".to_string(), "nothing".to_string()));
    assert!(turn.is_answering("c"), "which has its own turn");
}

#[test]
fn a_send_that_failed_takes_back_the_question_it_made_and_never_one_the_program_has() {
    let mut turn = PeerTurn::default();
    turn.begin_call("a", None, 1);
    turn.rollback_failed_send("nobody");
    assert!(turn.is_answering("a"), "another caller's failure changes nothing");
    turn.rollback_failed_send("a");
    assert!(turn.active.is_none());
    question(&mut turn, "a", "c1");
    turn.begin_call("b", None, 1);
    turn.rollback_failed_send("b");
    assert!(turn.queue.is_empty());
    turn.rollback_failed_send("a");
    assert!(turn.is_answering("a"), "its input is with the program: it was not the send that failed");
}

#[test]
fn an_input_carries_the_reply_slot_that_was_kept_for_it_and_the_turns_are_bounded() {
    let mut turn = PeerTurn { next_reply_slot: Some(slot("c5", 2)), ..PeerTurn::default() };
    turn.on_record_input(true);
    assert_eq!((waiting(&turn), turn.next_reply_slot.clone()), (vec!["P".to_string()], Some(slot("c5", 2))), "the slot is for the reply it was kept for, not for the person's words");
    assert!(!turn.answers_a_session());
    turn.on_record_input(false);
    assert!(turn.next_reply_slot.is_none() && turn.answers_a_session());
    turn.on_record_input(false);
    assert_eq!(waiting(&turn), ["P", "c5", "-"], "the slot is taken once");
    assert_eq!(finish(&mut turn), "nothing");
    assert_eq!(finish(&mut turn), r#"turn of me said "" settled ["c5"]"#, "the turn that carried a call tells that the call is settled, though nothing was said");
    (0..70).for_each(|_| turn.on_record_input(false));
    assert_eq!(turn.turns.len(), 64, "the turns that are still to end are bounded");
    turn.reset_process();
    assert!(turn.turns.is_empty() && turn.deferred_replies.is_empty(), "a program that ended has no turn to end and no reply to send");
}

#[test]
fn a_turn_whose_call_goes_on_in_another_round_does_not_tell_that_the_call_is_settled() {
    let mut turn = PeerTurn::default();
    turn.mark_burst_continued(7);
    turn.turns = [of_call("c5", 2), of_call("c6", 1)].into();
    turn.mark_burst_continued(7);
    assert_eq!((turn.turns[0].carried.clone(), turn.turns[1].carried.clone()), (carried("c5", 7, true), carried("c6", 1, false)), "the turn that ends next, with the round it goes on in");
    assert_eq!(finish(&mut turn), "nothing");
    turn.mark_burst_continued(1);
    assert_eq!(turn.turns[0].carried, carried("c6", 1, true));
    assert_eq!(told(turn.drop_active("me")), "nothing", "a turn that was stopped does not end it either");
}

#[test]
fn a_reply_that_steered_the_running_turn_gives_its_call_to_that_turn_and_two_calls_in_one_turn_both_end_with_it() {
    let mut turn = PeerTurn { turns: [of_call("c1", 1)].into(), ..PeerTurn::default() };
    turn.merge_steered_turn();
    assert_eq!(waiting(&turn), ["c1"], "one turn alone was steered by nothing");
    turn.turns = [Turn::default(), of_call("c2", 3), of_call("c1", 1), Turn::default()].into();
    turn.merge_steered_turn();
    assert_eq!(waiting(&turn), ["c2", "c1", "-"], "it is the next one that joined: an input that still waits keeps its call and its turn");
    turn.merge_steered_turn();
    assert_eq!(finish(&mut turn), r#"turn of me said "" settled ["c1", "c2"]"#);
}

#[test]
fn a_turn_that_is_dropped_ends_every_call_it_was_for_and_leaves_nothing_for_the_next() {
    let mut turn = PeerTurn::default();
    question(&mut turn, "a", "c1");
    question(&mut turn, "x", "c2");
    question(&mut turn, "b", "c3");
    turn.turns[0].carried = carried("c4", 1, false);
    turn.merge_steered_turn();
    turn.push_line("@x half an answer");
    turn.sent_in_turn = true;
    assert_eq!(told(turn.drop_active("me")), r#"turn of me said "" settled ["c4", "c1", "c2"]"#, "or they would stay open for good");
    assert_eq!((turn.active.clone(), turn.turns.len()), (open("b", Some("c3"), 1, false), 1), "b is answered now");
    assert!(turn.reply_buf.is_empty() && turn.assistant_buf.is_empty() && !turn.sent_in_turn);
    turn.at_rest();
    assert!(turn.active.is_none() && turn.turns.is_empty(), "nothing runs: nobody is answered, or the person's next answer would go there");
    assert_eq!(told(turn.drop_active("me")), "nothing", "a turn of no call");
    turn.begin_call("a", Some("c1".into()), 1);
    turn.at_rest();
    assert!(turn.is_answering("a"), "the question that is just coming");
}

#[test]
fn a_question_that_brings_a_reply_ends_the_call_of_that_reply_with_its_turn() {
    let mut turn = PeerTurn::default();
    turn.next_reply_slot = Some(slot("c1", 2));
    question(&mut turn, "a", "c2");
    assert_eq!(turn.turns[0].carried, carried("c1", 2, false), "no other round follows");
    assert!(finish(&mut turn).contains("settled [\"c1\"]"));
}

#[test]
fn a_question_taken_back_before_its_input_leaves_the_next_one_its_answer() {
    let cancel: fn(&mut PeerTurn) = |turn| turn.hang_up("c1");
    let failed: fn(&mut PeerTurn) = |turn| turn.rollback_failed_send("a");
    for take_back in [cancel, failed] {
        let mut turn = PeerTurn::default();
        turn.begin_call("a", Some("c1".into()), 1);
        turn.begin_call("b", Some("c2".into()), 1);
        take_back(&mut turn);
        assert_eq!(turn.active, None);
        turn.on_record_question();
        assert_eq!(turn.active, open("b", Some("c2"), 1, false));
    }
}

#[test]
fn what_the_person_was_told_last_is_there_once_and_an_answer_to_a_session_is_not_that() {
    let mut turn = PeerTurn::default();
    turn.push_line("Shall I go on?");
    finish(&mut turn);
    assert_eq!(turn.take_said().as_deref(), Some("\nShall I go on?"));
    assert!(turn.take_said().is_none(), "once");
    turn.begin_call("a", Some("c1".into()), 1);
    turn.push_line("Shall I go on, a?");
    finish(&mut turn);
    assert!(turn.take_said().is_none(), "what another session was told is no question to the person");
}

#[test]
fn resting_person_turn_moves_last_words_into_said_once_for_dashboard_check() {
    let mut turn = PeerTurn::default();
    turn.on_record_input(true);
    turn.push_line("어떻게 진행할까요?");
    assert!(turn.rests("s1", "S1".into()).is_none());
    assert_eq!(turn.take_said().as_deref(), Some("\n어떻게 진행할까요?"));
    assert!(turn.take_said().is_none(), "consumed once");
    assert!(turn.rests("s1", "S1".into()).is_none());
    assert!(turn.take_said().is_none(), "no duplicate capture without new output");
}

#[test]
fn of_a_long_turn_the_end_is_kept_and_nothing_goes_while_it_fits() {
    let mut turn = PeerTurn::default();
    turn.push_line(&"a".repeat(MAX_LAST_WORDS / 2 - 1));
    turn.push_line(&"b".repeat(MAX_LAST_WORDS / 2));
    assert_eq!(turn.last_words.len(), MAX_LAST_WORDS + 1, "both lines fit to the letter");
    turn.push_line("c");
    assert!(!turn.last_words.contains('a') && turn.last_words.ends_with("b\nc"), "the start goes first");
}

#[test]
fn only_a_word_of_the_person_after_a_hang_up_lets_the_session_write_again() {
    let mut turn = PeerTurn::default();
    assert!(!turn.person_since_hang_up, "a program that just began has heard nobody");
    turn.on_record_input(true);
    assert!(turn.person_since_hang_up);
    turn.hang_up("c1");
    assert!(!turn.person_since_hang_up, "what the person wrote before the hang-up does not count");
    turn.on_record_input(false);
    turn.on_record_question();
    assert!(!turn.person_since_hang_up, "nor do a notice of the host and the question of a session");
    turn.on_record_input(true);
    turn.on_record_input(false);
    assert!(turn.person_since_hang_up, "and it stays so");
}

#[test]
fn nothing_is_owed_only_when_no_question_no_reply_and_no_answer_is_left() {
    assert!(PeerTurn::default().owes_nothing());
    let mut asked = PeerTurn::default();
    asked.queue.push_back(call("a", Some("c1"), 1));
    assert!(!asked.owes_nothing(), "a question whose input is still to come");
    let mut told = PeerTurn::default();
    told.deferred_replies.push_back(DeferredReply { request_id: "r".into(), send_text: "sent".into(), shown_text: "shown".into(), reply_slot: None });
    assert!(!told.owes_nothing(), "a reply that waits for its turn");
    let answering = PeerTurn { active: open("a", None, 1, false), ..PeerTurn::default() };
    assert!(!answering.owes_nothing(), "the running turn answers a session");
}

#[test]
fn a_turn_is_the_only_thing_open_until_a_question_a_reply_or_a_second_turn_comes_and_it_may_owe_an_answer() {
    let mut turn = PeerTurn::default();
    assert!(turn.only_this_turn(), "nothing at all");
    question(&mut turn, "a", "c1");
    assert!(turn.only_this_turn() && !turn.owes_nothing(), "one turn, which owes an answer");
    turn.on_record_input(true);
    assert!(!turn.only_this_turn(), "a second turn waits behind it");
    let mut asked = PeerTurn::default();
    asked.queue.push_back(call("a", Some("c1"), 1));
    assert!(!asked.only_this_turn(), "a question whose input is still to come");
    let mut told = PeerTurn::default();
    told.deferred_replies.push_back(DeferredReply { request_id: "r".into(), send_text: "sent".into(), shown_text: "shown".into(), reply_slot: None });
    assert!(!told.only_this_turn(), "a reply that waits for its turn");
}

#[test]
fn an_input_that_waits_for_a_turn_of_its_own_keeps_it_when_a_later_one_joins_the_running_turn() {
    let mut turn = PeerTurn::default();
    turn.on_record_input(true);
    turn.on_record_input(false);
    turn.last_waits();
    assert!(turn.answers_a_session(), "so the question of a session that comes now waits behind it and does not overtake it");
    turn.next_reply_slot = Some(slot("c1", 1));
    turn.on_record_input(false);
    turn.last_waits();
    turn.on_record_input(true);
    assert_eq!(waiting(&turn), ["P", "-", "c1", "P"]);
    turn.merge_steered_turn();
    assert_eq!(waiting(&turn), ["P", "-", "c1"], "the person's words went into the running turn, not the replies before them");
    finish(&mut turn);
    assert_eq!(waiting(&turn), ["-", "c1"]);
    assert_eq!(finish(&mut turn), "nothing");
    assert!(finish(&mut turn).ends_with(r#"settled ["c1"]"#), "the call is over with the turn of its own reply");
    turn.last_waits();
    turn.on_record_input(false);
    turn.last_waits();
    assert!(!turn.answers_a_session(), "the running turn waits for nothing: a question goes into it");
}

#[test]
fn what_an_ended_turn_was_given_is_answered_behind_what_the_program_has_in_its_own_line() {
    let made = || {
        let mut turn = PeerTurn::default();
        question(&mut turn, "a", "c1"); // it runs
        question(&mut turn, "b", "c2"); // the program has it in its own line
        turn.on_record_input(true); // it waits at the host
        turn
    };
    let mut again = made();
    again.comes_behind(1, 2, true, 1); // a notice of the host, and the question of `a` once more
    again.goes_over(4);
    assert_eq!(waiting(&again), ["-", "-", "a", "P"]);
    assert!(again.is_answering("b") && !again.is_answering("a"), "the first that runs is the one the program had");
    finish(&mut again);
    finish(&mut again);
    assert!(again.is_answering("a"));
    let mut cut = made();
    cut.comes_behind(1, 1, false, 1); // a notice only: the turn that was cut goes on with the first
    cut.goes_over(3);
    assert!(cut.is_answering("a") && cut.is_answering("b"));
    assert_eq!(waiting(&cut), ["-", "-", "P"]);
    let mut none = made();
    none.comes_behind(0, 1, true, 2);
    assert_eq!(waiting(&none), ["-", "b", "P"], "with nothing in the program's own line they are the first");
    for (has, more) in [(0, 1), (1, 0)] {
        let mut same = made();
        same.comes_behind(has, more, false, 2 - has);
        assert_eq!(waiting(&same), ["-", "b", "P"], "nothing is put anywhere: {has} {more}");
    }
    let mut rests = PeerTurn::default();
    question(&mut rests, "b", "c2"); // the program has it in its own line, and no turn runs
    rests.on_record_input(true);
    rests.comes_behind(1, 1, false, 1);
    assert_eq!(waiting(&rests), ["-", "-", "P"], "the notice stands before what waits at the host");
}

#[test]
fn what_is_owed_goes_over_to_another_program_with_a_turn_for_each_input_that_waits() {
    // a turn runs that answers a; the person's words and a question of b wait behind it
    let mut turn = PeerTurn::default();
    question(&mut turn, "a", "c1");
    turn.push_line("half of it");
    turn.on_record_input(true);
    question(&mut turn, "b", "c2");
    assert_eq!(waiting(&turn), ["-", "P", "b"]);
    turn.goes_over(3);
    assert_eq!((waiting(&turn), turn.is_answering("a")), (vec!["-".to_string(), "P".into(), "b".into()], true), "the first input goes on with the turn that ran");
    turn.push_line("the rest");
    assert!(finish(&mut turn).starts_with(r#"reply to a from me/Me call Some("c1") round 1 text "half of it\nthe rest""#));
    assert_eq!(finish(&mut turn), "nothing");
    turn.push_line("yes");
    assert!(finish(&mut turn).starts_with("reply to b"));
    // no turn was known to run: the question that waits is not answered with the words of the first input
    let mut none = PeerTurn::default();
    question(&mut none, "a", "c1");
    none.goes_over(2);
    assert_eq!((waiting(&none), none.is_answering("a")), (vec!["-".to_string(), "a".into()], false));
    // a call that began, whose words come while the program is changed
    let mut late = PeerTurn::default();
    late.begin_call("a", Some("c1".into()), 1);
    late.goes_over(1);
    late.on_record_question();
    assert_eq!((waiting(&late), late.is_answering("a")), (vec!["-".to_string(), "a".into()], false));
    // what the program had taken into its turn has no input any more: it belongs to the first
    let mut taken = PeerTurn::default();
    taken.on_record_input(true);
    question(&mut taken, "a", "c1");
    taken.goes_over(1);
    assert!(taken.is_answering("a") && taken.turns.len() == 1);
}

#[test]
fn an_input_that_is_not_sent_has_no_turn_but_one_that_somebody_waits_for_keeps_it() {
    let mut turn = PeerTurn::default();
    turn.on_record_input(true);
    turn.on_record_input(true);
    question(&mut turn, "a", "c1");
    turn.not_sent(0);
    assert_eq!(waiting(&turn), ["P", "P", "a"], "it is no input of the person");
    turn.not_sent(1);
    turn.not_sent(7);
    assert_eq!(waiting(&turn), ["P", "a"]);

    // the words of the person that somebody waits for, or that carry the reply of a call
    turn.turns[0].ask = Some(call("a", Some("c2"), 1));
    turn.not_sent(1);
    turn.turns[0].ask = None;
    turn.turns[0].carried = Some(("a".into(), "c2".into(), 1, false));
    turn.not_sent(1);
    assert_eq!(turn.turns.len(), 2);
    turn.turns[0].carried = None;
    turn.not_sent(1);
    assert_eq!(turn.turns.len(), 1);
}

#[test]
fn a_session_that_goes_on_as_another_one_is_owed_and_owes_as_that_one() {
    let mut turn = PeerTurn::default();
    question(&mut turn, "old", "c1");
    question(&mut turn, "old", "c2");
    question(&mut turn, "b", "c3");
    turn.also.push((call("old", Some("c4"), 1), 0, false));
    turn.queue.push_back(call("old", Some("c5"), 1));
    turn.next_reply_slot = Some(("old".into(), "c6".into(), 1));
    turn.deferred_replies.push_back(DeferredReply { request_id: "r".into(), send_text: "s".into(), shown_text: "s".into(), reply_slot: Some(("old".into(), "c7".into(), 1)) });
    turn.goes_on_in("old", "new");
    assert_eq!(waiting(&turn), ["-", "new", "b"]);
    assert!(turn.active.as_ref().unwrap().0 == "new" && turn.also[0].0 .0 == "new" && turn.queue[0].0 == "new" && turn.next_reply_slot.as_ref().unwrap().0 == "new" && turn.deferred_replies[0].reply_slot.as_ref().unwrap().0 == "new");
}

/// The answer to a question of agy goes past what waits: with nothing under way it is the turn that runs, and answers nobody but the one it is of (M36-P08).
#[test]
fn an_input_that_goes_past_what_waits_is_the_turn_that_runs_or_the_next_after_it() {
    let mut turn = PeerTurn::default();
    question(&mut turn, "a", "c1"); // (its input waits)
    turn.on_record_input(true);
    turn.goes_past(1);
    assert!(turn.active.is_none(), "what is said now is no answer to it");
    assert_eq!(waiting(&turn), ["P", "a"]);
    turn.on_record_input(true);
    turn.goes_past(1);
    assert_eq!(waiting(&turn), ["P", "P", "a"]);
    turn.merge_steered_turn();
    assert_eq!(waiting(&turn), ["P", "a"], "it joined the turn that runs, and not what waits");
    turn.finish("me", "me".into());
    assert!(turn.active.as_ref().is_some_and(|asked| asked.0 == "a"));
}
