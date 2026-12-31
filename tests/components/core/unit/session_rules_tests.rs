//! The rules of a session that need no process: what counts as a conversation, what a restart restores, who said a line, how far a text was
//! forwarded, the states of an input, and what is written when the record fails.

use super::*;
use crate::kept::{Entry, Settings};
use std::path::PathBuf;

struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&self.0));
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("lico_session_{tag}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

/// A session of its own in `dir`, numbered so that every one has a record of its own.
fn session(dir: &Path, n: usize) -> Session {
    Session::new(format!("s{n:016x}"), false, dir, 1000, 100)
}

fn lines(s: &Session) -> Vec<String> {
    s.window_after(-1).into_iter().map(|(_, bytes)| String::from_utf8_lossy(&bytes).to_string()).collect()
}

#[test]
fn a_new_session_holds_no_conversation_and_each_sign_of_one_is_enough() {
    let dir = scratch("conversation");
    let fresh = session(&dir, 0);
    assert!(!fresh.unshown && !fresh.has_conversation());
    let signs: [(&str, &dyn Fn(&mut Session), bool); 7] = [
        ("a turn that finished", &|s| s.finished_seq = 0, true),
        ("a title", &|s| s.auto_title = Some("a title".into()), true),
        ("a name the person gave", &|s| s.settings.name = Some("a name".into()), true),
        ("an input that was accepted", &|s| s.accept_deferred_peer("r1", Origin::Host, 1), true),
        ("a line a person said", &|s| s.append(b">> hello".to_vec()), true),
        ("two lines nobody said", &|s| (0..2).for_each(|_| s.append(b"a line".to_vec())), false),
        ("three lines", &|s| (0..3).for_each(|_| s.append(b"a line".to_vec())), true),
    ];
    for (n, (what, change, is_one)) in signs.iter().enumerate() {
        let mut s = session(&dir, n + 1);
        change(&mut s);
        assert_eq!(s.has_conversation(), *is_one, "{what}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_turn_that_is_open_is_not_opened_again_and_closing_one_stamps_nothing() {
    let dir = scratch("busy");
    let mut s = session(&dir, 0);
    s.set_busy(true);
    assert!(s.busy && s.busy_since > 0 && s.last_event_at == s.busy_since);
    (s.busy_since, s.last_event_at) = (5, 6);
    s.set_busy(true);
    assert_eq!((s.busy_since, s.last_event_at), (5, 6), "the turn began when it was opened first");
    s.set_busy(false);
    s.set_busy(false);
    assert!(!s.busy);
    assert_eq!((s.busy_since, s.last_event_at), (5, 6));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn set_busy_preserves_resting_only_when_already_busy() {
    let dir = scratch("resting");
    let mut s = session(&dir, 0);
    s.busy = true;
    s.resting = true;
    s.set_busy(true);
    assert!(s.busy && s.resting, "repeated set_busy(true) while already busy must keep resting");
    s.set_busy(false);
    assert!(!s.busy && !s.resting, "set_busy(false) clears resting");
    s.resting = true;
    s.set_busy(true);
    assert!(s.busy && !s.resting, "transitioning from !busy to busy clears resting");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_session_that_stops_running_forgets_the_exchange_between_agents_and_only_its_end_forgets_what_the_person_allowed() {
    let dir = scratch("state");
    let mut s = session(&dir, 0);
    s.peer_turn.turns.push_back(crate::peer_turn::Turn::default());
    s.pending.keeps.push(("send", "s2".to_string()));
    s.last_active_at = 100;
    s.set_state(State::Disconnected);
    assert_eq!(s.last_active_at, 100, "disconnecting without messages never bumps last_active_at");
    assert!(s.peer_turn.turns.is_empty(), "the turns belonged to the process that is gone");
    assert_eq!(s.pending.keeps.len(), 1, "a session that may come back keeps what the person allowed");
    s.peer_turn.turns.push_back(crate::peer_turn::Turn::default());
    s.set_state(State::Running);
    assert_eq!(s.last_active_at, 100, "reconnecting without messages never bumps last_active_at");
    assert_eq!((s.peer_turn.turns.len(), s.pending.keeps.len()), (1, 1), "coming back forgets nothing");
    s.set_state(State::Exited);
    assert_eq!(s.last_active_at, 100, "exiting without messages never bumps last_active_at");
    assert!(s.peer_turn.turns.is_empty() && s.pending.keeps.is_empty(), "nobody is left to tell");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What went over to the program after a change is kept for a host that ends until the program took up the last of it, and a stop of the person is over with the turn (M36-P02).
#[test]
fn what_went_over_is_kept_until_the_last_of_it_is_taken_up_and_a_stop_ends_with_its_turn() {
    let dir = scratch("gone_over");
    let mut s = session(&dir, 0);
    s.set_state(State::Running);
    for id in ["r1", "r2"] {
        s.track_input(id);
        s.wait(id, format!("words of {id}"));
    }
    s.gone_over = true;
    s.advance_input("r1", InputState::Observed);
    assert!(s.gone_over && s.waiting.len() == 1);
    s.advance_input("r2", InputState::Observed);
    assert!(!s.gone_over && s.waiting.is_empty());
    s.gone_over = true;
    s.set_state(State::Disconnected);
    assert!(!s.gone_over, "it went with the program");
    s.set_state(State::Running);
    s.set_busy(true);
    s.stopping = true;
    s.set_busy(true);
    assert!(s.stopping, "the turn still runs");
    s.set_busy(false);
    assert!(!s.stopping);
    s.stopping = true;
    s.mark_finished();
    assert!(!s.stopping);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn heard_updates_last_active_at_only_during_an_open_turn_and_recovery_preserves_older_activity() {
    let dir = scratch("heard_and_recover");
    let mut s = session(&dir, 0);
    s.last_active_at = 500;
    s.last_event_at = 0;
    s.busy = false;
    s.heard();
    assert!(s.last_event_at > 500, "idle provider traffic still refreshes last_event_at");
    assert_eq!(s.last_active_at, 500, "idle provider handshake does not inflate last_active_at");
    s.busy = true;
    s.heard();
    assert!(s.last_active_at > 500, "activity during a busy turn advances last_active_at");
    let legacy = kept("s00000000000000e8", "claude", 12345);
    let (r0, _) = Session::recovered(&legacy, &dir, 1000, 4);
    assert_eq!(r0.last_active_at, 12345, "legacy entry with last_active_at=0 falls back to state_at");
    let dated = Entry { last_active_at: 700, ..kept("s00000000000000e9", "claude", 12345) };
    let (r1, _) = Session::recovered(&dated, &dir, 1000, 4);
    assert_eq!((r1.state_at, r1.last_active_at), (12345, 700), "recovery preserves last_active_at below a newer state_at");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_step_of_the_work_ends_what_is_said_to_the_person_in_the_middle_of_an_answer_to_another_session() {
    for (step, whole) in [("[tool] Read", true), ("$ make", true), ("a line of words", false)] {
        let dir = scratch("aside");
        let mut s = session(&dir, 0);
        s.peer_turn.begin_call("a", None, 1);
        s.record_input("r1", "a question", Origin::Session(1), 100);
        s.record_input("r2", "and what about me", Origin::Person, 100);
        s.peer_turn.taken(0);
        s.append(step.as_bytes().to_vec());
        s.peer_turn.push_line("the answer");
        assert_eq!(s.peer_turn.reply_buf == "the answer", whole, "{step}: the words to the person are not for the session that asked");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn no_line_is_written_for_a_deleted_session_and_a_record_that_failed_ends_the_session() {
    let dir = scratch("failed");
    let mut deleted = session(&dir, 0);
    deleted.append(b"one".to_vec());
    deleted.purged = true;
    deleted.append(b"two".to_vec());
    assert_eq!((deleted.next_seq, lines(&deleted)), (1, vec!["one".to_string()]));
    // a record that cannot be written: its folder is not there
    let folder = dir.join("not_there");
    let mut s = Session::new("s00000000000000f1".to_string(), false, &folder, 1000, 100);
    let reader = Sub::new(1 << 20);
    s.add_sub(&reader);
    s.input_tx = Some(std::sync::mpsc::sync_channel(1).0);
    s.append(b"one".to_vec());
    assert!(s.log_failed && s.state == State::Exited && s.input_tx.is_none(), "the session ended");
    assert_eq!((s.next_seq, s.bytes_total, lines(&s).len(), reader.drain().len()), (0, 0, 0, 0), "a line that is not in the record has no number and is shown to nobody");
    std::fs::create_dir_all(&folder).unwrap();
    s.append(b"two".to_vec());
    assert_eq!(s.next_seq, 0, "and nothing is written afterwards, though the record could be written now");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_look_of_a_session_says_text_only_for_a_session_of_text_and_holds_its_newest_lines() {
    let dir = scratch("snapshot");
    let mut bytes = session(&dir, 0);
    bytes.append(b"hello".to_vec());
    let look = Value::Object(bytes.snapshot());
    assert!(look.get("text").is_none());
    assert_eq!(look["lines"], json!([[0, "00000000 68656c6c6f"]]));
    let mut text = session(&dir, 1);
    text.text_mode = true;
    (0..SNAPSHOT_LINES + 5).for_each(|n| text.append(format!("line {n}").into_bytes()));
    let look = Value::Object(text.snapshot());
    assert_eq!(look["text"], true);
    assert_eq!((look["seq"].as_i64(), look["lines"].as_array().map(Vec::len)), (Some(SNAPSHOT_LINES as i64 + 4), Some(SNAPSHOT_LINES)));
    assert_eq!(look["lines"][0], json!([5, "line 5"]));
    let _ = std::fs::remove_dir_all(&dir);
}

fn kept(session: &str, provider: &str, state_at: u64) -> Entry {
    Entry {
        session: session.to_string(), provider: provider.to_string(), generation: 4, account: None, credential_generation: 0, provider_session: Some("thread-1".into()),
        state_at, last_active_at: 0, auto_title: None, mode: "auto", account_removed: false, settings: Settings::default(), tokens: None, tab_closed: true, waiting: Vec::new(), keeps_waiting: false, made_by: None, earlier: Vec::new(), contexts: Vec::new(), hops: (0, 0),
    }
}

#[test]
fn a_session_found_after_a_restart_has_its_newest_lines_no_process_and_the_title_of_the_first_thing_a_person_asked() {
    let dir = scratch("recovered");
    let said = ["an answer before any question", ">>    ", ">> the first thing asked", "an answer", ">> the second thing asked", "line 5", "line 6", "line 7", "line 8", "line 9"];
    for id in ["s00000000000000e1", "s00000000000000e2"] {
        let mut before = Session::new(id.to_string(), true, &dir, 1000, 100);
        said.iter().for_each(|line| before.append(line.as_bytes().to_vec()));
        before.sync_log();
    }
    let (s, _) = Session::recovered(&kept("s00000000000000e1", "claude", 12345), &dir, 1000, 4);
    assert!(!s.producing && s.text_mode && s.state == State::Disconnected && s.tab_closed);
    assert_eq!((s.provider, s.generation, s.state_at, s.codex_thread.as_deref()), ("claude", 4, 12345, Some("thread-1")));
    assert_eq!((s.next_seq, s.mem_start(), lines(&s)), (10, 6, said[6..].iter().map(|l| l.to_string()).collect()), "the newest lines are in memory, as many as the window holds");
    assert_eq!(s.auto_title.as_deref(), Some("the first thing asked"), "a prompt that shows nothing gives no title, and a later prompt does not replace the first");
    let before = now_secs();
    let (s, _) = Session::recovered(&kept("s00000000000000e2", "codex", 0), &dir, 1000, 4);
    assert_eq!(s.provider, "codex");
    assert!(s.state_at >= before && s.state_at <= now_secs(), "a session with no time of its state gets the time it was found");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_first_thing_a_person_says_names_the_conversation_and_nothing_else_does() {
    let dir = scratch("title");
    let mut s = session(&dir, 0);
    s.record_input("r1", "what another session wrote", Origin::Session(1), 100);
    s.record_input("r2", "what the host says", Origin::Host, 100);
    assert!(s.auto_title.is_none());
    s.record_input("r3", "what the person asked first", Origin::Person, 100);
    assert_eq!(s.auto_title.as_deref(), Some("what the person asked first"));
    s.record_input("r4", "what the person asked next", Origin::Person, 100);
    assert_eq!(s.auto_title.as_deref(), Some("what the person asked first"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_line_before_what_was_said_tells_who_said_it() {
    let dir = scratch("origin");
    let count = std::cell::Cell::new(0);
    let said = |origin: Origin| {
        count.set(count.get() + 1);
        let mut s = session(&dir, count.get());
        s.record_input("r1", "hello", origin, 100);
        lines(&s)
    };
    assert_eq!(said(Origin::Person), ["[person]", ">> hello"]);
    assert_eq!(said(Origin::Voice), ["[voice]", ">> hello"]);
    assert_eq!(said(Origin::Session(0)), ["[person]", ">> hello"], "a person's send that names a session is a person's");
    assert_eq!(said(Origin::Session(1)), ["[peer turn started]", ">> hello"]);
    assert_eq!(crate::flags::with_create_prompt(|| said(Origin::Session(1))), [">> hello"], "the first words of a session an agent asked for open no turn of an exchange");
    assert_eq!(said(Origin::PeerReply), ["[peer reply]", ">> hello"]);
    assert_eq!(said(Origin::PeerReplySession(2)), ["[peer reply]", ">> hello"]);
    assert_eq!(said(Origin::Host), ["[host notice]", ">> hello"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_text_of_the_person_is_told_from_those_of_others() {
    let dir = scratch("person_mark");
    for (n, origin) in [Origin::Session(1), Origin::PeerReply, Origin::Host].into_iter().enumerate() {
        let mut s = session(&dir, n);
        s.record_input("r1", "from another", origin, 100);
        s.record_input("r2", "mine", Origin::Person, 101);
        s.record_input("r3", "mine too", Origin::Person, 102);
        s.append(b"an answer".to_vec());
        s.record_input("r4", "last", Origin::Person, 104);
        let said = lines(&s);
        assert_eq!(said[1..], [">> from another", "[person]", ">> mine", "[person]", ">> mine too", "an answer", "[person]", ">> last"]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn how_far_a_text_was_forwarded_only_rises_while_it_is_remembered_and_a_person_begins_at_zero() {
    let dir = scratch("hops");
    let mut s = session(&dir, 0);
    let mut after = |n: usize, origin: Origin, now: u64| {
        s.record_input(&format!("r{n}"), "words", origin, now);
        (s.incoming_hops, s.hops_set_at)
    };
    assert_eq!(after(1, Origin::Session(2), 1000), (2, 1000));
    assert_eq!(after(2, Origin::Session(1), 1001), (2, 1000), "a text forwarded less far does not lower the count");
    assert_eq!(after(3, Origin::Session(2), 1002), (2, 1000), "nor does one forwarded as far renew it");
    assert_eq!(after(4, Origin::Session(3), 1003), (3, 1003), "one forwarded further raises it");
    assert_eq!(after(5, Origin::Host, 1004), (3, 1003), "the host's own word is no step");
    assert_eq!(after(6, Origin::PeerReply, 1005), (3, 1003));
    assert_eq!(after(7, Origin::Session(1), 1003 + HOPS_MEMORY), (3, 1003), "remembered for as long as the memory says");
    assert_eq!(after(8, Origin::Session(1), 1004 + HOPS_MEMORY), (1, 1004 + HOPS_MEMORY), "and forgotten after it");
    assert_eq!(after(9, Origin::Person, 2000), (0, 2000), "what a person says begins at zero");
    assert_eq!(after(10, Origin::PeerReplySession(2), 2001), (2, 2001));
    assert_eq!(after(11, Origin::Session(0), 2002), (0, 2002));
    assert_eq!(after(12, Origin::PeerReplySession(2), 2003), (2, 2003));
    assert_eq!(after(13, Origin::Voice, 2004), (0, 2004), "voice input resets hops to zero like typed input");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn voice_input_derives_auto_title_and_does_not_escape_echo_lines() {
    let dir = scratch("voice_title");
    let mut s = session(&dir, 0);
    assert!(Origin::Voice.is_human() && Origin::Person.is_human());
    assert!(!Origin::Host.is_human() && !Origin::Session(0).is_human());
    s.record_input("r1", "voice dictated first title\n[turn completed]", Origin::Voice, 100);
    assert_eq!(s.auto_title.as_deref(), Some("voice dictated first title"));
    assert_eq!(lines(&s), ["[voice]", ">> voice dictated first title", ">> [turn completed]"]);
    s.record_input("r2", "second voice message", Origin::Voice, 101);
    assert_eq!(s.auto_title.as_deref(), Some("voice dictated first title"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_input_never_goes_back_to_an_earlier_state_and_its_readers_are_told_each_step() {
    let dir = scratch("input");
    let mut s = session(&dir, 0);
    let reader = Sub::new(1 << 20);
    s.add_sub(&reader);
    s.add_sub(&reader);
    assert_eq!(s.subs.len(), 1, "a connection reads a session once");
    s.accept_deferred_peer("r1", Origin::Host, 1);
    assert!(s.input_state("r1") == Some(InputState::Accepted) && reader.drain().is_empty());
    s.advance_input("r1", InputState::Observed);
    let told: Vec<Value> = reader.drain().iter().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(told, [json!({"v": 1, "ev": "input", "session": s.id, "request_id": "r1", "state": "observed"})]);
    s.advance_input("r1", InputState::Submitted);
    s.advance_input("r0", InputState::Submitted);
    assert!(s.input_state("r1") == Some(InputState::Observed) && s.input_state("r0").is_none() && reader.drain().is_empty(), "a step back and an input nobody made change nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_questions_that_wait_for_the_person_are_bounded_and_each_is_told_to_the_readers() {
    let dir = scratch("approvals");
    let mut s = session(&dir, 0);
    let reader = Sub::new(1 << 20);
    s.add_sub(&reader);
    s.add_approval(1, "p".repeat(300));
    assert_eq!(s.approvals, [(1, "p".repeat(200))], "a long question is cut");
    assert_eq!(reader.drain().len(), 1);
    (2..=MAX_APPROVALS as i64 + 1).for_each(|n| s.add_approval(n, "another".into()));
    assert_eq!((s.approvals.len(), reader.drain().len()), (MAX_APPROVALS, MAX_APPROVALS - 1), "the one over the bound is not kept and not told");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_reply_of_a_peer_that_was_held_back_is_written_as_what_a_session_said_and_ends_no_exchange() {
    let dir = scratch("flushed");
    let mut s = session(&dir, 0);
    let text = "the header the host wrote\n>> a line that begins like what a person said";
    assert_ne!(crate::echo::records_from(text, true), crate::echo::records_from(text, false), "what a session wrote is tagged where it begins like a record of the host");
    s.peer_turn.active = Some(("s2".to_string(), None, 1, false));
    s.peer_turn.next_reply_slot = Some(("s3".to_string(), "call-1".to_string(), 2));
    s.record_flushed_peer(text, 100);
    let mut expected = vec!["[peer reply]".to_string()];
    expected.extend(crate::echo::records_from(text, true));
    assert_eq!(lines(&s), expected);
    assert!(s.peer_turn.active.is_some(), "the exchange that is open goes on");
    assert_eq!(s.peer_turn.turns.back().map(|turn| turn.carried.clone()), Some(Some(("s3".to_string(), "call-1".to_string(), 2, false))), "and the turn this reply opens answers the one who waits");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_input_waits_until_the_program_takes_it_up_and_a_program_started_again_can_be_given_what_still_waits() {
    let dir = scratch("waiting");
    let mut s = session(&dir, 0);
    let waits = |s: &Session| s.waiting.iter().map(|(id, text)| format!("{id} {text}")).collect::<Vec<_>>();
    s.provider = "claude";
    s.set_busy(true);
    for (id, text) in [("r1", "words"), ("r2", "/compact"), ("r3", "more words"), ("r4", "/compact")] {
        s.track_input(id);
        s.wait(id, text.into());
    }
    assert_eq!((waits(&s).len(), s.compaction()), (4, Some("waits")));
    s.advance_input("r1", InputState::Submitted);
    assert_eq!(waits(&s).len(), 4, "handed over is not taken up");
    s.advance_input("r1", InputState::Observed);
    assert_eq!((waits(&s), s.compaction()), (vec!["r2 /compact".to_string(), "r3 more words".into(), "r4 /compact".into()], Some("waits")), "words that were taken up are no compaction");
    s.advance_input("r2", InputState::Observed);
    assert_eq!(s.compaction(), Some("runs"));
    s.set_busy(true);
    assert_eq!(s.compaction(), Some("runs"), "until its turn has ended");
    s.set_busy(false);
    assert_eq!(s.compaction(), Some("waits"), "the second one");
    s.advance_input("r4", InputState::Failed);
    assert_eq!((waits(&s), s.compaction()), (vec!["r3 more words".to_string()], None), "one that the program refused neither waits nor runs");
    s.drop_waiting();
    assert!(s.waiting.is_empty());
    // the model of a local session is given the words as they are
    s.wait("r5", "/compact".into());
    s.provider = "local";
    assert_eq!(s.compaction(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_is_kept_for_a_program_is_bounded_by_number_and_by_bytes() {
    let dir = scratch("waiting_bounds");
    let (mut many, mut long) = (session(&dir, 0), session(&dir, 1));
    (0..1030).for_each(|n| { many.wait(&format!("r{n}"), "words".into()); });
    assert_eq!((many.waiting.len(), many.waiting[1023].0.as_str()), (1024, "r1023"), "the first ones are kept");
    long.wait("a", "x".repeat(1536 * 1024));
    long.wait("b", "x".repeat(512 * 1024 + 1));
    long.wait("c", "x".repeat(512 * 1024));
    assert_eq!(long.waiting.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["a", "c"], "2 MiB and not a byte more; a shorter one still fits");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_command_that_shortens_is_told_from_words_that_begin_like_it() {
    assert!(["/compact", "  /compact", "/compact keep the names", "/compact\nnow"].iter().all(|t| compacts(t)));
    assert!(!["/compaction", "compact", "please /compact", "", "/ compact"].iter().any(|t| compacts(t)));
}

#[test]
fn a_restart_brings_back_what_waited_and_who_made_the_session_with_the_steps_of_its_text() {
    let dir = scratch("kept_more");
    let entry = Entry { waiting: vec![("r1".into(), "words".into())], keeps_waiting: true, made_by: Some("s1".into()), hops: (3, 77), ..kept("s00000000000000f1", "claude", 1) };
    let (s, _) = Session::recovered(&entry, &dir, 1000, 4);
    assert!(s.keeps_waiting, "what a change left for the next start is still for it");
    assert_eq!((s.waiting, s.made_by.as_deref(), s.incoming_hops, s.hops_set_at), (entry.waiting, Some("s1"), 3, 77));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_choice_that_waits_is_kept_for_the_next_start_when_the_program_ends_and_dropped_with_the_session() {
    let dir = scratch("choice_ends");
    for (n, (state, effort, said)) in [(State::Disconnected, Some("high"), vec!["[effort: high]"]), (State::Exited, None, vec![])].into_iter().enumerate() {
        let mut s = session(&dir, n);
        s.provider = "claude";
        s.state = State::Running;
        s.choice.effort = Some("high".into());
        s.set_state(state);
        assert_eq!((s.settings.effort.as_deref(), s.choice.is_empty(), lines(&s)), (effort, true, said.into_iter().map(String::from).collect()), "the program ended: {}", state == State::Disconnected);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_session_remembers_each_conversation_it_went_on_from_once_and_never_the_one_it_holds() {
    let dir = scratch("went_on");
    let mut s = session(&dir, 0);
    s.provider = "claude";
    let numbers = |s: &Session| s.earlier.iter().map(|e| (e.provider.clone(), e.account.clone(), e.conversation.clone())).collect::<Vec<_>>();
    let one = |provider: &str, account: Option<&str>, conversation: &str| (provider.to_string(), account.map(String::from), conversation.to_string());
    s.holds("c1");
    s.holds("c1");
    assert!(numbers(&s).is_empty(), "the first conversation, said again, took the place of none");
    s.holds("c2");
    s.account = Some("work".into());
    s.holds("c3");
    assert_eq!((s.codex_thread.as_deref(), numbers(&s)), (Some("c3"), vec![one("claude", None, "c1"), one("claude", Some("work"), "c2")]), "the oldest first, each with the account it was under");
    s.went_on(None);
    s.went_on(Some("c3".into()));
    assert_eq!(numbers(&s).len(), 2, "the one it holds is not one before it");
    s.holds("c2");
    assert_eq!(numbers(&s), vec![one("claude", None, "c1"), one("claude", Some("work"), "c3")], "one that is taken up again is not earlier any more");
    let of_codex = crate::kept::Earlier { provider: "codex".into(), account: None, conversation: "c2".into() };
    s.went_on_from_all(vec![of_codex.clone(), of_codex]);
    assert_eq!(numbers(&s).iter().filter(|n| n.0 == "codex").count(), 1, "a number of another program is another conversation, and one is kept once: {:?}", numbers(&s));
    let many = (0..crate::kept::MOST_EARLIER).map(|n| crate::kept::Earlier { provider: "claude".into(), account: None, conversation: format!("m{n}") }).collect();
    s.went_on_from_all(many);
    assert_eq!((s.earlier.len(), s.earlier[0].conversation.as_str()), (crate::kept::MOST_EARLIER, "m0"), "the newest are kept");
    let entry = Entry { earlier: s.earlier.clone(), ..kept("s00000000000000f2", "claude", 1) };
    assert_eq!(Session::recovered(&entry, &dir, 1000, 4).0.earlier, s.earlier, "a restart keeps them");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the registry says after a host that ended in the middle of a change of the program (M36-P01).
#[test]
fn a_session_without_a_conversation_is_led_back_to_the_one_before_it_of_its_own_program() {
    let dir = scratch("led_back");
    let before = |provider: &str, conversation: &str| crate::kept::Earlier { provider: provider.into(), account: None, conversation: conversation.into() };
    let found = |held: Option<&str>, earlier: Vec<crate::kept::Earlier>| {
        let entry = Entry { provider_session: held.map(String::from), earlier, ..kept("s00000000000000f3", "claude", 1) };
        let s = Session::recovered(&entry, &dir, 1000, 4).0;
        (s.codex_thread.clone(), s.earlier.len())
    };
    assert_eq!(found(None, vec![before("claude", "c1"), before("claude", "c2")]), (Some("c2".into()), 1), "the newest, which is no earlier one any more");
    assert_eq!(found(Some("c3"), vec![before("claude", "c2")]), (Some("c3".into()), 1), "one that it holds stays");
    assert_eq!(found(None, vec![before("codex", "x1")]), (None, 1), "a number of another program is nothing to go on in");
    let of_another = crate::kept::Earlier { account: Some("a000001".into()), ..before("claude", "c1") };
    assert_eq!(found(None, vec![of_another]), (None, 1), "nor is one of another account, whose home this one does not read");
    // while the words for the new conversation are not given, the registry names none and the change leads back; after them the new one is the conversation
    let mut s = session(&dir, 7);
    (s.provider, s.told) = ("claude", Some(("c-1".into(), "the hand-over".into())));
    s.went_on(Some("c1".into()));
    s.codex_thread = Some("c2".into());
    assert!(s.kept_conversation().is_none());
    s.told = None;
    assert_eq!(s.kept_conversation(), Some("c2"));
    s.told = Some(("c-1".into(), "the hand-over".into()));
    s.leads_back();
    assert!(s.codex_thread.as_deref() == Some("c1") && s.earlier.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replies_held_back_wait_for_the_next_program_when_the_connection_is_lost_and_go_with_a_session_that_ended() {
    let dir = scratch("held_back");
    for (n, (state, waits)) in [(State::Disconnected, vec!["r1", "r2"]), (State::Exited, vec![])].into_iter().enumerate() {
        let mut s = session(&dir, n + 1);
        s.set_state(State::Running);
        for id in ["r1", "r2"] {
            s.peer_turn.deferred_replies.push_back(crate::peer_turn::DeferredReply { request_id: id.into(), send_text: format!("sent {id}"), shown_text: format!("shown {id}"), reply_slot: None });
        }
        s.set_state(state);
        let wanted: Vec<(String, String)> = waits.iter().map(|id| (id.to_string(), format!("sent {id}"))).collect();
        assert_eq!(s.waiting, wanted, "in the order they came");
        assert_eq!(lines(&s).iter().filter(|line| line.contains("shown r")).count(), waits.len(), "and each is in the record");
        assert!(s.peer_turn.deferred_replies.is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_program_that_ends_before_it_said_that_it_is_empty_is_waited_for_no_more_whoever_ended_it() {
    let dir = scratch("emptying");
    let ends = |n: usize, emptying: Option<i64>, going_on: bool| {
        let mut s = session(&dir, n);
        (s.state, s.emptying, s.going_on, s.cut) = (State::Running, emptying, going_on, true);
        s.set_state(State::Disconnected);
        (s.emptying, s.cut)
    };
    assert_eq!(ends(0, Some(3), false), (None, false), "the words that stand decide what the next start begins");
    assert_eq!(ends(1, None, false), (None, true), "nothing was asked");
    assert_eq!(ends(2, Some(3), true), (None, true), "the change that is under way decides about the work it cut");
    let _ = std::fs::remove_dir_all(&dir);
}
