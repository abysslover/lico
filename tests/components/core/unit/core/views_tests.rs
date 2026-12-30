//! Who reads the lines of a session: a view that attaches and is told where it stands, a connection that goes, one page of lines for a caller that holds
//! no stream, the replay that joins the live lines, and what the host says of itself.

use super::test_support::{add, empty_the_record, overflows, scratch, sent, seqs, shared};
use super::*;

const ID: &str = "s00000000000000a1";

#[test]
fn a_view_is_told_where_it_stands_and_what_it_missed() {
    let dir = scratch("attach");
    let shared = shared(&dir);
    add(&shared, ID, 10, 100);
    let told = |after: i64| view_attach(&shared, None, ID, None, after).unwrap();
    let body = told(7);
    assert_eq!((body["gap"].clone(), body["from"].clone(), body["missed"].clone()), (json!(false), json!(10), json!(2)));
    assert_eq!((body["session"].clone(), body["generation"].clone()), (json!(ID), json!(1)));
    assert!(body["view"].as_str().unwrap().starts_with('w') && body["snapshot"].is_object());
    assert_eq!(told(-1)["missed"], json!(10), "a view that has nothing missed every line");
    assert_eq!((told(9)["gap"].clone(), told(9)["missed"].clone()), (json!(false), json!(0)), "the newest line is a place to stand");
    let ahead = told(10);
    assert_eq!((ahead["gap"].clone(), ahead["from"].clone(), ahead["missed"].clone()), (json!(true), json!(10), Value::Null), "a line that was never said is no place to stand");
    assert_eq!(view_attach(&shared, None, ID, Some(2), 7).unwrap_err(), "stale_generation");
    assert_eq!(view_attach(&shared, None, "s0000000000000000", None, 7).unwrap_err(), "unknown_session");
    let views = shared.views.lock().unwrap();
    assert_eq!(views.len(), 5, "every answer made a view, no refusal did");
    assert!(views.values().all(|v| v.session == ID && v.conn.is_none() && v.gui_seq.is_none()));
    drop(views);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_line_before_the_oldest_kept_one_is_a_place_to_stand_and_the_one_before_it_is_a_gap() {
    let dir = scratch("oldest");
    let shared = shared(&dir);
    let session = Arc::new(Mutex::new(Session::new(ID.to_string(), false, &shared.cfg.log_dir, 10, 4)));
    shared.sessions.write().unwrap().push(session.clone());
    for n in 0..1200 {
        session.lock().unwrap().append(format!("line {n}").into_bytes());
    }
    let oldest = session.lock().unwrap().oldest();
    assert!(oldest > 1, "the record let go of its first lines, the oldest kept is {oldest}");
    let stands = view_attach(&shared, None, ID, None, oldest - 1).unwrap();
    assert_eq!((stands["gap"].clone(), stands["missed"].clone()), (json!(false), json!(1199 - (oldest - 1))));
    let gone = view_attach(&shared, None, ID, None, oldest - 2).unwrap();
    assert_eq!((gone["gap"].clone(), gone["missed"].clone()), (json!(true), Value::Null));
    let page = events(&shared, ID, oldest - 1).unwrap();
    assert_eq!((page["gap"].clone(), page["events"][0]["seq"].clone()), (json!(false), json!(oldest)));
    assert_eq!(events(&shared, ID, oldest - 2).unwrap()["gap"], json!(true));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_connected_view_gets_its_answer_before_any_line_and_leaves_when_it_is_detached() {
    let dir = scratch("connected");
    let shared = shared(&dir);
    let session = add(&shared, ID, 10, 100);
    let sub = Sub::new(1 << 20);
    let body = view_attach(&shared, Some((&sub, &Some(json!(7)))), ID, Some(1), 9).unwrap();
    session.lock().unwrap().append(b"line 10".to_vec());
    let got = sent(&sub);
    assert_eq!((got[0]["ok"].clone(), got[0]["id"].clone(), got[0]["view"].clone(), got[0]["from"].clone()), (json!(1), json!(7), body["view"].clone(), json!(10)));
    assert_eq!(seqs(&got[1..]), [10], "the lines said after the answer follow it");
    let view = body["view"].as_str().unwrap();
    assert!(shared.views.lock().unwrap()[view].conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, &sub)));
    let left = view_detach(&shared, view).unwrap();
    assert_eq!((left["view"].clone(), left["session"].clone(), left["seq"].clone()), (json!(view), json!(ID), json!(10)));
    session.lock().unwrap().append(b"line 11".to_vec());
    assert!(sent(&sub).is_empty() && session.lock().unwrap().subs.is_empty(), "a detached view hears nothing more");
    assert_eq!(view_detach(&shared, view).unwrap_err(), "unknown_view");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_connection_holds_sixty_four_views_and_the_views_of_no_connection_are_not_counted_as_its_own() {
    let dir = scratch("many");
    let shared = shared(&dir);
    add(&shared, ID, 3, 100);
    for _ in 0..MAX_VIEWS_PER_CONNECTION {
        view_attach(&shared, None, ID, None, 2).unwrap();
    }
    let (one, other) = (Sub::new(1 << 20), Sub::new(1 << 20));
    for n in 0..MAX_VIEWS_PER_CONNECTION {
        assert!(view_attach(&shared, Some((&one, &None)), ID, None, 2).is_ok(), "view {n} of the connection");
    }
    assert_eq!(view_attach(&shared, Some((&one, &None)), ID, None, 2).unwrap_err(), "busy");
    assert!(view_attach(&shared, Some((&other, &None)), ID, None, 2).is_ok(), "another connection has its own count");
    assert!(view_attach(&shared, None, ID, None, 2).is_ok(), "and a caller without a connection has none");
    assert_eq!(shared.views.lock().unwrap().len(), 2 * MAX_VIEWS_PER_CONNECTION + 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_view_of_no_connection_goes_ten_minutes_after_it_was_made_and_a_connected_one_stays() {
    let made = Instant::now();
    let view = |conn: Option<Arc<Sub>>| ViewEntry { session: ID.to_string(), conn, created: made, gui_seq: None };
    let after = |secs: u64| made + Duration::from_secs(secs);
    assert!(view_stays(&view(None), after(0)) && view_stays(&view(None), after(599)));
    assert!(!view_stays(&view(None), after(600)) && !view_stays(&view(None), after(100_000)));
    assert!(view_stays(&view(Some(Sub::new(64))), after(100_000)), "a view of a connection goes with its connection, not with time");
    let dir = scratch("expiry");
    let shared = shared(&dir);
    add(&shared, ID, 3, 100);
    let first = view_attach(&shared, None, ID, None, 2).unwrap();
    view_attach(&shared, None, ID, None, 2).unwrap();
    assert!(shared.views.lock().unwrap().contains_key(first["view"].as_str().unwrap()), "a view just made is still there when the next one is made");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_views_of_a_connection_that_went_are_removed_and_no_other() {
    let dir = scratch("dropped");
    let shared = shared(&dir);
    let (a, b) = (add(&shared, ID, 3, 100), add(&shared, "s00000000000000a2", 3, 100));
    let (gone, stays) = (Sub::new(1 << 20), Sub::new(1 << 20));
    view_attach(&shared, Some((&gone, &None)), ID, None, 2).unwrap();
    view_attach(&shared, Some((&gone, &None)), "s00000000000000a2", None, 2).unwrap();
    let kept = view_attach(&shared, Some((&stays, &None)), ID, None, 2).unwrap();
    let alone = view_attach(&shared, None, ID, None, 2).unwrap();
    drop_connection(&shared, &gone);
    let views = shared.views.lock().unwrap();
    let mut names: Vec<&str> = views.keys().map(String::as_str).collect();
    names.sort_unstable();
    let mut wanted = [kept["view"].as_str().unwrap(), alone["view"].as_str().unwrap()];
    wanted.sort_unstable();
    assert_eq!(names, wanted, "the view of the other connection and the view of no connection stay");
    drop(views);
    let readers: Vec<Arc<Sub>> = a.lock().unwrap().subs.clone();
    assert!(readers.len() == 1 && Arc::ptr_eq(&readers[0], &stays));
    assert!(b.lock().unwrap().subs.is_empty());
    assert_eq!(shared.sessions.read().unwrap().len(), 2, "the sessions go on");
    let _ = std::fs::remove_dir_all(&dir);
}

fn page(shared: &Shared, after: i64) -> (Value, Value, Vec<i64>) {
    let reply = events(shared, ID, after).unwrap();
    let list = reply["events"].as_array().unwrap();
    assert!(list.iter().all(|e| e["session"] == ID && e["generation"] == 1 && e["ev"] == "rec"));
    (reply["gap"].clone(), reply["from"].clone(), list.iter().map(|e| e["seq"].as_i64().unwrap()).collect())
}

#[test]
fn one_page_of_lines_comes_from_memory_or_from_the_record_and_begins_after_the_line_named() {
    let dir = scratch("page");
    let shared = shared(&dir);
    add(&shared, ID, 10, 4); // lines 6 to 9 are in memory, 0 to 5 only in the record
    assert_eq!(page(&shared, 6), (json!(false), json!(7), vec![7, 8, 9]));
    assert_eq!(page(&shared, 5), (json!(false), json!(6), vec![6, 7, 8, 9]), "the line before the first one in memory: all of memory");
    assert_eq!(page(&shared, 4), (json!(false), json!(5), vec![5]), "one line of the record: the page ends where memory begins");
    assert_eq!(page(&shared, 2), (json!(false), json!(3), vec![3, 4, 5]));
    assert_eq!(page(&shared, -1), (json!(false), json!(0), vec![0, 1, 2, 3, 4, 5]));
    assert_eq!(page(&shared, 9), (json!(false), json!(10), vec![]), "nothing was said after the newest line");
    let first = &events(&shared, ID, 2).unwrap()["events"][0];
    assert_eq!(first["data"], json!(lico_util::hex::hex(b"line 3")));
    assert!(first.get("text").is_none(), "the lines of this session are bytes, not text");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_asked_from_a_line_never_said_or_no_longer_readable_is_a_gap_with_the_picture_of_now() {
    let dir = scratch("gap");
    let shared = shared(&dir);
    let session = add(&shared, ID, 10, 4);
    let ahead = events(&shared, ID, 10).unwrap();
    assert_eq!((ahead["gap"].clone(), ahead["from"].clone(), ahead["events"].clone()), (json!(true), json!(10), json!([])));
    assert!(ahead["snapshot"].is_object() && ahead["generation"] == 1);
    assert_eq!(events(&shared, "s0000000000000000", 2).unwrap_err(), "unknown_session");
    empty_the_record(&shared, ID);
    let view = session.lock().unwrap().log_view();
    assert!(view.read(3, 6, 256).is_ok_and(|records| records.is_empty()), "the reader finds no line and says no error");
    let lost = events(&shared, ID, 2).unwrap();
    assert_eq!((lost["gap"].clone(), lost["from"].clone(), lost["events"].clone()), (json!(true), json!(10), json!([])));
    assert_eq!(page(&shared, 6), (json!(false), json!(7), vec![7, 8, 9]), "what is in memory is still given");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_replay_from_a_line_in_memory_sends_the_lines_after_it_and_joins_the_live_ones() {
    let dir = scratch("replay_memory");
    let shared = shared(&dir);
    let session = add(&shared, ID, 10, 4);
    for (cursor, wanted) in [(7, vec![8, 9]), (5, vec![6, 7, 8, 9]), (9, vec![])] {
        let sub = Sub::new(1 << 20);
        replay(&session, &sub, ID, cursor);
        let got = sent(&sub);
        assert_eq!((seqs(&got), overflows(&got), got.len()), (wanted.clone(), 0, wanted.len()), "from line {cursor}");
        assert!(session.lock().unwrap().subs.iter().any(|s| Arc::ptr_eq(s, &sub)), "from line {cursor} the reader hears the live lines");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_replay_from_a_line_of_the_record_reads_it_from_there_then_memory_with_no_line_twice_and_none_left_out() {
    let dir = scratch("replay_record");
    let shared = shared(&dir);
    let session = add(&shared, ID, 600, 4); // more than two chunks of the record before memory begins
    let sub = Sub::new(1 << 20);
    replay(&session, &sub, ID, 2);
    session.lock().unwrap().append(b"line 600".to_vec());
    let got = sent(&sub);
    assert_eq!(seqs(&got), (3..=600).collect::<Vec<i64>>());
    assert_eq!((overflows(&got), got.len()), (0, 598));
    assert_eq!(got[0]["data"], json!(lico_util::hex::hex(b"line 3")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_reader_that_falls_behind_in_a_replay_is_told_once_to_begin_again_and_does_not_join() {
    let dir = scratch("replay_behind");
    let shared = shared(&dir);
    let session = add(&shared, ID, 600, 4);
    // in memory: the second line no longer fits
    let small = Sub::new(150);
    replay(&session, &small, ID, 595);
    let got = sent(&small);
    assert_eq!((seqs(&got), overflows(&got)), (vec![596], 1));
    // in the record: it no longer fits in the first chunk of three, and the reader is not waited for after that
    let small = Sub::new(2000);
    let from = Instant::now();
    replay(&session, &small, ID, -1);
    let got = sent(&small);
    assert!(from.elapsed() < Duration::from_secs(3), "the replay went on for {:?} after the reader was dropped", from.elapsed());
    assert_eq!(overflows(&got), 1, "told once");
    assert_eq!(seqs(&got), (0..seqs(&got).len() as i64).collect::<Vec<i64>>(), "the lines it got are the first ones, in order");
    assert!(session.lock().unwrap().subs.is_empty(), "neither reader hears the live lines");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_reader_that_does_not_take_what_it_was_sent_is_told_to_begin_again_before_the_record_is_read() {
    let dir = scratch("replay_full");
    let shared = shared(&dir);
    let session = add(&shared, ID, 10, 4);
    let full = Sub::waiting(1000, Duration::from_millis(60)); // the rule of `Sub::new`, without its five seconds
    full.push(Arc::new(vec![b'x'; 600])); // more than half of what it may hold, and it takes nothing
    let from = Instant::now();
    replay(&session, &full, ID, 2);
    assert!(from.elapsed() >= Duration::from_millis(60), "the reader was waited for before it was given up: {:?}", from.elapsed());
    let got = full.drain();
    assert_eq!(got.len(), 2, "what waited, and one word: {got:?}");
    assert_eq!(serde_json::from_str::<Value>(&got[1]).unwrap(), json!({"v": 1, "ev": "overflow", "session": ID}));
    assert!(session.lock().unwrap().subs.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_replay_whose_lines_are_no_longer_in_the_record_tells_the_reader_to_begin_again() {
    let dir = scratch("replay_lost");
    let shared = shared(&dir);
    let session = add(&shared, ID, 10, 4);
    empty_the_record(&shared, ID);
    let sub = Sub::new(1 << 20);
    let (of, to) = (session.clone(), sub.clone());
    // on a thread of its own: a replay that read nothing and went on reading would otherwise hold this test
    assert!(within(Duration::from_secs(5), move || replay(&of, &to, ID, 2)), "the replay did not end in 5 s");
    let got = sent(&sub);
    assert_eq!((seqs(&got), overflows(&got), got.len()), (vec![], 1, 1));
    assert!(session.lock().unwrap().subs.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_host_counts_its_running_sessions_its_readers_its_views_and_the_bytes_of_its_records() {
    let dir = scratch("resources");
    let shared = shared(&dir);
    let (a, b, c) = (add(&shared, ID, 10, 100), add(&shared, "s00000000000000a2", 20, 100), add(&shared, "s00000000000000a3", 0, 100));
    b.lock().unwrap().set_state(State::Exited);
    let (one, two) = (Sub::new(1 << 20), Sub::new(1 << 20));
    view_attach(&shared, Some((&one, &None)), ID, None, 9).unwrap();
    view_attach(&shared, Some((&two, &None)), ID, None, 9).unwrap();
    view_attach(&shared, Some((&one, &None)), "s00000000000000a2", None, 19).unwrap();
    view_attach(&shared, None, ID, None, 9).unwrap();
    let said = resources(&shared).unwrap();
    assert_eq!((said["sessions"].clone(), said["running_sessions"].clone(), said["subscribers"].clone(), said["views"].clone()), (json!(3), json!(2), json!(3), json!(4)));
    let bytes = [a.lock().unwrap().disk_bytes(), b.lock().unwrap().disk_bytes(), c.lock().unwrap().disk_bytes()];
    assert!(bytes[0] > 0 && bytes[1] > bytes[0], "the records hold what was said: {bytes:?}");
    assert_eq!(said["log_bytes"], json!(bytes.iter().sum::<usize>()));
    assert_eq!((said["pid"].clone(), said["agents"].clone()), (json!(std::process::id()), json!([])), "no session of this state has a process");
    assert!(said["threads"].as_i64().unwrap() >= 1 && said["rss_kb"].as_i64().unwrap() > 0);
    let _ = std::fs::remove_dir_all(&dir);
}
