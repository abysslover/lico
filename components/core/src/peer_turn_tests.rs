//! The rules of the state a session keeps of the exchange between agents: who is answered now, who waits, what a turn that ended tells, and what a cancelled call leaves.

use super::*;

/// What a finished turn tells, in one line a test can compare.
fn told(done: Option<PeerDone>) -> String {
    match done {
        None => "nothing".into(),
        Some(PeerDone::Reply { caller_id, from_id, from_label, call_id, round, reply_text, explicit_sent, settled_burst_call, assistant_text }) => {
            format!("reply to {caller_id} from {from_id}/{from_label} call {call_id:?} round {round} text {reply_text:?} sent {explicit_sent} settled {settled_burst_call:?} said {assistant_text:?}")
        }
        Some(PeerDone::AssistantTurn { from_id, assistant_text, settled_burst_call }) => format!("turn of {from_id} said {assistant_text:?} settled {settled_burst_call:?}"),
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

fn finish(turn: &mut PeerTurn) -> String {
    told(turn.finish("me", "Me".to_string()))
}

#[test]
fn a_call_opens_a_turn_for_its_caller_and_the_lines_said_in_it_are_the_reply() {
    let mut turn = PeerTurn::default();
    assert!(!turn.is_answering("a") && turn.active_call_id().is_none());
    turn.begin_call("a", Some("c1".into()), 0);
    assert_eq!(turn.active, open("a", Some("c1"), 1, false), "a round is one at least, and nothing was sent yet");
    assert!(turn.is_answering("a") && !turn.is_answering("b"));
    assert_eq!(turn.active_call_id().as_deref(), Some("c1"));
    turn.push_line("first");
    turn.push_line("second");
    assert_eq!((turn.reply_buf.as_str(), turn.assistant_buf.as_str()), ("first\nsecond", "first\nsecond"), "one line break between two lines and none before the first");
    assert_eq!(finish(&mut turn), r#"reply to a from me/Me call Some("c1") round 1 text "first\nsecond" sent false settled None said "first\nsecond""#);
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
    assert_eq!(finish(&mut turn), r#"turn of me said "ask @reader what it found" settled None"#);
    turn.push_line("a\u{202e}b");
    assert!(!turn.assistant_buf.contains('\u{202e}'), "a line passes the same cleaning as every record before it is kept for another session");
}

#[test]
fn the_same_caller_calling_again_changes_its_own_turn_and_another_caller_waits_behind_it() {
    let mut turn = PeerTurn::default();
    turn.begin_call("a", Some("c1".into()), 2);
    turn.push_line("half an answer");
    turn.begin_call("a", None, 9);
    assert_eq!(turn.active, open("a", Some("c1"), 2, false), "a call of the same caller that names no call id changes nothing");
    turn.begin_call("a", Some("c2".into()), 3);
    assert_eq!(turn.active, open("a", Some("c2"), 3, false), "one that names a call id is that call from now on");
    assert!(turn.queue.is_empty() && turn.reply_buf == "half an answer", "the caller that is answered now never waits behind itself, and its reply goes on");
    turn.begin_call("b", None, 0);
    assert_eq!(turn.queue, [call("b", None, 1)]);
    assert_eq!(turn.active, open("a", Some("c2"), 3, false));
    for n in 0..10 {
        turn.begin_call(&format!("q{n}"), None, 1);
    }
    assert_eq!(turn.queue.len(), 8, "eight callers wait at most: the ninth is not kept");
    assert_eq!((turn.queue.front().cloned(), turn.queue.back().cloned()), (Some(call("b", None, 1)), Some(call("q6", None, 1))), "those that came first are the ones kept");
}

#[test]
fn a_call_id_that_comes_later_goes_to_the_newest_waiting_call_of_that_caller_that_has_none() {
    let mut turn = PeerTurn::default();
    turn.begin_call("a", None, 1);
    turn.begin_call("b", None, 1);
    turn.begin_call("b", None, 1);
    turn.attach_call("b", "cb".into(), 0);
    assert_eq!(turn.queue, [call("b", None, 1), call("b", Some("cb"), 1)], "the newest one, and a round is one at least");
    turn.attach_call("b", "cb2".into(), 4);
    assert_eq!(turn.queue, [call("b", Some("cb2"), 4), call("b", Some("cb"), 1)], "then the one before it: a call that has its id keeps it");
    turn.attach_call("b", "cb3".into(), 5);
    assert_eq!(turn.queue, [call("b", Some("cb2"), 4), call("b", Some("cb"), 1)]);
    assert_eq!(turn.active, open("a", None, 1, false), "no call of that caller waits without an id, and the open turn is another caller's: nothing changes");
    turn.attach_call("a", "ca".into(), 0);
    assert_eq!(turn.active, open("a", Some("ca"), 1, false), "the caller of the open turn, when none of its calls waits");
    turn.attach_call("nobody", "cx".into(), 1);
    assert_eq!((turn.active.clone(), turn.queue.len()), (open("a", Some("ca"), 1, false), 2));
}

#[test]
fn a_cancelled_call_is_taken_out_of_every_place_that_names_it_and_no_other_call_is_touched() {
    let mut turn = PeerTurn::default();
    turn.begin_call("a", Some("c1".into()), 1);
    turn.begin_call("b", Some("c2".into()), 2);
    turn.begin_call("c", Some("c3".into()), 3);
    turn.push_line("half an answer to a");
    turn.next_reply_slot = Some(slot("c2", 1));
    for id in ["c2", "c3"] {
        turn.deferred_replies.push_back(DeferredReply { request_id: format!("r-{id}"), send_text: "sent".into(), shown_text: "shown".into(), reply_slot: Some(slot(id, 1)) });
    }
    turn.turn_fifo = [carried("c2", 1, false), carried("c3", 1, false), None].into();
    turn.cancel_call("c2");
    assert_eq!(turn.queue, [call("c", Some("c3"), 3)]);
    assert!(turn.next_reply_slot.is_none(), "the slot kept for the next input was of that call");
    assert_eq!(turn.deferred_replies.iter().map(|reply| reply.reply_slot.clone()).collect::<Vec<_>>(), [None, Some(slot("c3", 1))], "a reply that waits is still sent, to no call");
    assert_eq!(turn.turn_fifo, [None, carried("c3", 1, false), None], "its turn stays a turn, of no call");
    assert_eq!((turn.active.clone(), turn.reply_buf.as_str()), (open("a", Some("c1"), 1, false), "half an answer to a"), "the open turn is of another call: it goes on");
    turn.next_reply_slot = Some(slot("c3", 2));
    turn.cancel_call("c1");
    assert_eq!((turn.active.clone(), turn.reply_buf.as_str(), turn.queue.len()), (open("c", Some("c3"), 3, false), "", 0), "the open turn was of that call: the next one is opened, with an empty reply");
    assert_eq!(turn.next_reply_slot, Some(slot("c3", 2)));
    assert_eq!(turn.deferred_replies[1].reply_slot, Some(slot("c3", 1)));
    turn.cancel_call("never made");
    assert_eq!((turn.active.clone(), turn.turn_fifo.clone()), (open("c", Some("c3"), 3, false), [None, carried("c3", 1, false), None].into()));
}

#[test]
fn a_send_that_failed_takes_back_the_call_it_made_and_never_one_that_was_already_answered() {
    let mut turn = PeerTurn::default();
    turn.begin_call("a", None, 1);
    turn.begin_call("b", None, 1);
    turn.rollback_failed_send("b");
    assert_eq!((turn.active.clone(), turn.queue.len()), (open("a", None, 1, false), 0), "the call that waited last was that one");
    turn.push_line("an answer began");
    turn.rollback_failed_send("a");
    assert_eq!(turn.active, open("a", None, 1, false), "the open turn has a reply by now: it was not the send that failed");
    turn.reply_buf.clear();
    turn.begin_call("c", Some("cc".into()), 2);
    turn.rollback_failed_send("nobody");
    assert_eq!((turn.active.clone(), turn.queue.clone()), (open("a", None, 1, false), [call("c", Some("cc"), 2)].into()), "another caller's failure changes nothing");
    turn.rollback_failed_send("a");
    assert_eq!((turn.active.clone(), turn.queue.len()), (open("c", Some("cc"), 2, false), 0), "the open turn of that caller, with no word of a reply yet, gives way to the next");
    turn.rollback_failed_send("c");
    assert!(turn.active.is_none());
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
    assert_eq!(finish(&mut turn), r#"reply to a from me/Me call Some("c1") round 4 text "@a here it is" sent true settled None said """#, "what was sent in the turn is not told again as what was said");
    assert!(!turn.sent_in_turn, "the mark is of that turn alone");
}

#[test]
fn the_turn_that_ends_opens_the_next_call_that_waits_with_nothing_of_the_one_before() {
    let mut turn = PeerTurn::default();
    turn.begin_call("a", Some("c1".into()), 1);
    turn.begin_call("b", Some("c2".into()), 5);
    turn.note_outbound_to("a");
    turn.push_line("for a");
    assert!(finish(&mut turn).starts_with(r#"reply to a from me/Me call Some("c1") round 1 text "for a" sent true"#));
    assert_eq!((turn.active.clone(), turn.queue.len(), turn.reply_buf.as_str()), (open("b", Some("c2"), 5, false), 0, ""), "b is answered now, and nothing was sent to it yet");
    turn.push_line("for b");
    assert_eq!(finish(&mut turn), r#"reply to b from me/Me call Some("c2") round 5 text "for b" sent false settled None said "for b""#);
    assert!(turn.active.is_none());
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
fn an_input_of_a_person_ends_the_exchange_and_one_of_a_session_carries_its_call_into_its_turn() {
    let mut turn = PeerTurn::default();
    turn.begin_call("a", Some("c1".into()), 1);
    turn.begin_call("b", None, 1);
    turn.push_line("half");
    turn.sent_in_turn = true;
    turn.next_reply_slot = Some(slot("c5", 2));
    turn.turn_fifo.push_back(carried("c4", 1, false));
    turn.deferred_replies.push_back(DeferredReply { request_id: "r1".into(), send_text: "sent".into(), shown_text: "shown".into(), reply_slot: None });
    turn.on_record_input(true);
    assert!(turn.active.is_none() && turn.queue.is_empty() && turn.reply_buf.is_empty() && turn.assistant_buf.is_empty() && !turn.sent_in_turn && turn.next_reply_slot.is_none());
    assert_eq!(turn.turn_fifo, [None, None], "the turns that are still to end stay turns, of no call, and the person's own turn is one more");
    assert_eq!(turn.deferred_replies.len(), 1, "a reply that waits for the end of the turn is still sent");
    turn.next_reply_slot = Some(slot("c5", 2));
    turn.on_record_input(false);
    assert_eq!((turn.turn_fifo.back().cloned(), turn.next_reply_slot.clone()), (Some(carried("c5", 2, false)), None), "the slot is taken once, by the turn of that input");
    turn.on_record_input(false);
    assert_eq!(turn.turn_fifo.back(), Some(&None), "an input with no slot kept for it is a turn of no call");
    assert_eq!((finish(&mut turn), finish(&mut turn)), ("nothing".to_string(), "nothing".to_string()), "the two turns of no call end and tell nothing");
    assert_eq!(finish(&mut turn), r#"turn of me said "" settled Some("c5")"#, "the turn that carried a call tells that the call is settled, though nothing was said");
    for _ in 0..70 {
        turn.on_record_input(false);
    }
    assert_eq!(turn.turn_fifo.len(), 64, "the turns that are still to end are bounded");
    turn.reset_process();
    assert!(turn.turn_fifo.is_empty() && turn.deferred_replies.is_empty(), "a program that ended has no turn to end and no reply to send");
}

#[test]
fn a_turn_whose_call_goes_on_in_another_round_does_not_tell_that_the_call_is_settled() {
    let mut turn = PeerTurn::default();
    turn.mark_burst_continued(7);
    turn.mark_burst_settled();
    assert!(turn.turn_fifo.is_empty(), "no turn is open: nothing to mark");
    turn.turn_fifo = [carried("c5", 2, false), carried("c6", 1, false)].into();
    turn.mark_burst_continued(7);
    assert_eq!(turn.turn_fifo, [carried("c5", 7, true), carried("c6", 1, false)], "the turn that ends next, with the round it goes on in");
    assert_eq!(finish(&mut turn), "nothing");
    turn.mark_burst_settled();
    assert_eq!(turn.turn_fifo, [carried("c6", 1, true)], "its round stays what it was");
    assert_eq!(finish(&mut turn), "nothing");
    turn.turn_fifo = [None].into();
    turn.mark_burst_continued(3);
    assert_eq!(turn.turn_fifo, [None], "a turn of no call has nothing to go on");
}

#[test]
fn an_input_that_steered_the_running_turn_gives_its_call_to_that_turn_and_is_no_turn_of_its_own() {
    let mut turn = PeerTurn::default();
    turn.turn_fifo = [carried("c1", 1, false)].into();
    turn.merge_steered_turn();
    assert_eq!(turn.turn_fifo, [carried("c1", 1, false)], "one turn alone was steered by nothing");
    turn.turn_fifo = [None, carried("c2", 3, false)].into();
    turn.merge_steered_turn();
    assert_eq!(turn.turn_fifo, [carried("c2", 3, false)], "the running turn had no call: it takes the call of the input that steered it");
    turn.turn_fifo = [carried("c1", 1, false), carried("c2", 3, false)].into();
    turn.merge_steered_turn();
    assert_eq!(turn.turn_fifo, [carried("c1", 1, false)], "the running turn keeps its own call");
    turn.turn_fifo = [None, None, carried("c2", 3, false)].into();
    turn.merge_steered_turn();
    assert_eq!(turn.turn_fifo, [None, carried("c2", 3, false)], "it is the next one that joined: an input that still waits keeps its call and its turn");
}

#[test]
fn a_turn_that_is_dropped_tells_nothing_and_opens_the_next_call_that_waits() {
    let mut turn = PeerTurn::default();
    turn.begin_call("a", Some("c1".into()), 1);
    turn.begin_call("b", Some("c2".into()), 2);
    turn.push_line("@x half an answer");
    turn.sent_in_turn = true;
    turn.turn_fifo = [carried("c1", 1, false), None].into();
    turn.drop_active();
    assert_eq!((turn.active.clone(), turn.queue.len(), turn.turn_fifo.clone()), (open("b", Some("c2"), 2, false), 0, [None].into()), "its turn is gone and b is answered now");
    assert!(turn.reply_buf.is_empty() && turn.assistant_buf.is_empty() && !turn.sent_in_turn, "nothing of the dropped turn is left for the next");
    turn.drop_active();
    assert!(turn.active.is_none() && turn.turn_fifo.is_empty());
}
