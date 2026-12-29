//! The change of the program for one with an empty context does not come to its end (M36-P01): the new program ends as soon as it begins, or begins no conversation, or the person closes the session meanwhile.
//! Nothing that Lico holds for the session is lost by it, and nothing begins that the person ended.

use lico_stage::flows::session_with_a_turn;
use lico_stage::{lines, wait_until, Conn, Folder, Host};
use serde_json::{json, Value};

use crate::talks::common::{begins_anew, generation_of, host_that_goes_on, input, known, laden, place, replies, said, tells, until_idle, until_said, valid, Laden};

fn renew(session: &str, generation: i64) -> Value {
    json!({"op": "session.renew", "session": session, "generation": generation})
}

/// What waited for a session is in the conversation it was in, and the work that was cut there goes on and is the answer that another session waits for.
#[track_caller]
fn all_of_it_goes_on_where_it_was(run: &Host, conn: &mut Conn, all: &Laden) {
    for words in ["echo: the first that waits", "echo: the second that waits", "echo: [peer reply from 'helps'"] {
        wait_until(|| said(&run.log, &all.works, words));
    }
    assert!(!lines(&run.log, &all.works).iter().any(begins_anew));
    wait_until(|| !replies(conn, &all.call).is_empty());
    assert!(replies(conn, &all.call)[0].to_string().contains("Go on with the work from where it stopped"));
}

/// What the stand-in of Claude was started with last.
fn last_start(folder: &Folder) -> String {
    let received = std::fs::read_to_string(folder.join("claude_received.txt")).unwrap();
    received.lines().rfind(|line| line.starts_with("ARGV ")).unwrap().to_string()
}

#[test]
fn a_program_that_ends_as_soon_as_it_begins_is_none_and_the_next_start_gets_all_that_waits() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let all = laden(&mut conn, &run.log, &project);
    let first = known(&folder, &all.works);
    let dies = folder.join("claude_received.txt.die");
    // (the one that runs is asked to empty its conversation and ends, and so does the new one)
    let ends = folder.join("claude_received.txt.die_at_clear");
    [&dies, &ends].iter().for_each(|at| std::fs::write(at, "").unwrap());
    let generation = generation_of(&mut conn, &all.works);
    conn.refused(renew(&all.works, generation));
    assert!(conn.session(&all.works)["state"] == "disconnected" && known(&folder, &all.works) == first, "it is said to be closed, and on the conversation it was in");
    std::fs::remove_file(&dies).unwrap();
    let generation = generation_of(&mut conn, &all.works);
    conn.ok(json!({"op": "session.resume", "session": all.works, "generation": generation}));
    all_of_it_goes_on_where_it_was(&run, &mut conn, &all);
    assert!(last_start(&folder).contains(&format!(r#""--resume","{first}""#)), "{}", last_start(&folder));
    // agy, which takes its time to say that it is there
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "agy", "painter");
    until_idle(&mut conn, &session);
    let first = known(&folder, &session);
    let dies = folder.join("agy_received.txt.die");
    std::fs::write(&dies, "").unwrap();
    conn.refused(renew(&session, generation));
    assert!(conn.session(&session)["state"] == "disconnected" && known(&folder, &session) == first);
    std::fs::remove_file(&dies).unwrap();
    let generation = generation_of(&mut conn, &session);
    conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
    tells(&mut conn, &session, "still here");
    until_said(&run.log, &session, "echo: still here");
    assert!(!lines(&run.log, &session).iter().any(begins_anew) && known(&folder, &session) == first);
}

#[test]
fn where_no_new_conversation_begins_the_program_takes_the_earlier_one_up_again_with_all_that_waits() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let all = laden(&mut conn, &run.log, &project);
    std::fs::write(folder.join("claude_received.txt.die_at_clear"), "").unwrap(); // (it ends when it is asked to empty its conversation, and a new one is started)
    let (painter, _) = session_with_a_turn(&mut conn, &run.log, &project, "agy", "painter");
    until_idle(&mut conn, &painter);
    for (kind, session) in [("claude", &all.works), ("agy", &painter)] {
        std::fs::write(folder.join(&format!("{kind}_received.txt.refuse_new")), "").unwrap();
        let (first, generation) = (known(&folder, session), generation_of(&mut conn, session));
        conn.refused(renew(session, generation));
        assert_eq!(conn.session(session)["state"], "running", "{kind}: it is used as before");
        assert_eq!(known(&folder, session), first, "{kind}");
    }
    all_of_it_goes_on_where_it_was(&run, &mut conn, &all);
    let first = known(&folder, &all.works);
    assert!(last_start(&folder).contains(&format!(r#""--resume","{first}""#)), "{}", last_start(&folder));
    tells(&mut conn, &painter, "still here");
    until_said(&run.log, &painter, "echo: still here");
    assert!(!lines(&run.log, &painter).iter().any(begins_anew));
}

#[test]
fn a_session_that_the_person_closes_while_it_is_reset_stays_closed_and_its_next_start_says_nothing_by_itself() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "agy", "painter");
    until_idle(&mut conn, &session);
    let first = known(&folder, &session);
    let hold = folder.join("agy_received.txt.hold");
    std::fs::write(&hold, "").unwrap();
    let mut other = run.conn();
    std::thread::scope(|scope| {
        let reset = scope.spawn(|| other.refused(renew(&session, generation)));
        wait_until(|| generation_of(&mut conn, &session) == generation + 1);
        conn.ok(input(&session, generation, "m1", "written meanwhile"));
        // (the window has not heard of the change)
        conn.ok(json!({"op": "session.close", "session": session, "generation": generation, "hide_tab": true}));
        assert_eq!(conn.session(&session)["state"], "disconnected", "at once, and not when the change is over");
        assert_eq!(conn.refused(input(&session, generation, "m2", "too late")), "session_disconnected");
        assert_eq!(reset.join().unwrap(), "session_disconnected");
    });
    std::fs::remove_file(&hold).unwrap();
    let now = conn.session(&session);
    assert!(now["state"] == "disconnected" && now["tab_closed"] == true && known(&folder, &session) == first, "{now}");
    conn.ok(json!({"op": "session.resume", "session": session, "generation": now["generation"]}));
    tells(&mut conn, &session, "still here");
    until_said(&run.log, &session, "echo: still here");
    let record = lines(&run.log, &session);
    assert!(!record.iter().any(begins_anew) && !record.iter().any(|line| line == "echo: written meanwhile"), "{record:?}");
}

#[test]
fn a_session_that_was_closed_is_reset_without_the_words_that_waited_when_it_was_closed() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    tells(&mut conn, &session, "slow:900");
    until_said(&run.log, &session, "tick 0");
    conn.ok(input(&session, generation, "m1", "an old word"));
    conn.ok(json!({"op": "session.close", "session": session, "generation": generation}));
    let generation = generation_of(&mut conn, &session);
    valid(&mut conn, renew(&session, generation));
    tells(&mut conn, &session, "a new word");
    wait_until(|| lines(&run.log, &session).iter().any(|line| line == "a new word")); // (the hand-over stood before it)
    let record = lines(&run.log, &session);
    assert!(record.iter().any(begins_anew) && !record.iter().any(|line| line == "echo: an old word"), "{record:?}");
}
