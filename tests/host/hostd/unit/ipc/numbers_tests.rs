//! `numbers.read` (`M33-P21`): what is counted from the records of a home, that a second count adds only what is new, that an ask waits for the next number, and what is said of the sessions. The records
//! are written here; no folder of the machine is read.

use super::*;
use crate::test_shared::{Scratch, ONE, TWO};

fn answer(at: &str, id: &str, new: u64, out: u64) -> String {
    json!({"type": "assistant", "timestamp": at, "requestId": id, "message": {"id": id, "role": "assistant", "usage": {"input_tokens": new, "cache_read_input_tokens": 1000, "output_tokens": out}}}).to_string() + "\n"
}

/// A home with one conversation of Claude, and the folder of a state.
fn home(name: &str) -> (Scratch, PathBuf, PathBuf) {
    let dir = Scratch::new(name);
    let (record, state) = (dir.0.join("claude/projects/-work/0b6f9d5e-0000-4000-8000-000000000001.jsonl"), dir.0.join("state"));
    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    (dir, record, state)
}

fn seen(state: &Path) -> (u64, Option<(u64, u64)>, Value) {
    let all = table().0.lock().unwrap();
    let count = &all[state];
    (count.rev, count.running, days_json(&count.days))
}

#[test]
fn the_days_are_counted_from_the_records_and_a_second_count_adds_what_is_new() {
    let (dir, record, state) = home("numbers_days");
    let homes = [("claude", dir.0.join("claude"))];
    std::fs::write(&record, answer("2026-12-26T12:00:00Z", "a", 10, 1) + &answer("2026-12-27T12:00:00Z", "b", 20, 2)).unwrap();
    run(&state, &homes, now_secs());
    let (rev, running, days) = seen(&state);
    assert_eq!((running, &days[0]["used"], &days[1]["used"]), (None, &json!({"claude": [20, 1000, 2]}), &json!({"claude": [10, 1000, 1]})), "the newest day first: {days}");
    assert!(state.join(FILE).is_file(), "the sums are kept for the next start of the host");
    lico_usage::turn_used(&state, "agy", Used { fresh: 7, again: 6, out: 5 });
    let more = std::fs::read_to_string(&record).unwrap() + &answer("2026-12-27T12:30:00Z", "c", 5, 3);
    std::fs::write(&record, more).unwrap();
    run(&state, &homes, now_secs());
    let (later, _, days) = seen(&state);
    let of = |program: &str| days.as_array().unwrap().iter().map(|d| d["used"][program].clone()).filter(|u| !u.is_null()).collect::<Vec<_>>();
    assert_eq!((of("claude"), of("agy")), (vec![json!([25, 2000, 5]), json!([10, 1000, 1])], vec![json!([7, 6, 5])]), "a turn of a program without records stands beside them");
    assert!(later > rev, "whoever waits is told");
}

#[test]
fn an_ask_waits_for_a_number_it_has_not_seen_and_says_so_when_none_comes() {
    let dir = Scratch::new("numbers_wait");
    let shared = crate::test_shared::shared(&dir.0);
    let state = state_dir(&shared).unwrap().to_path_buf();
    change(&state, |c| c.running = Some((1, 9))); // a count runs, so an ask starts none
    let first = read(&shared, None, Duration::ZERO).unwrap();
    assert_eq!((&first["counting"], &first["days"]), (&json!({"read": 1, "of": 9}), &json!([])));
    let rev = first["rev"].as_u64().unwrap();
    let still = read(&shared, Some(rev), Duration::from_millis(30)).unwrap();
    assert_eq!(Value::Object(still), json!({"unchanged": true, "rev": rev}));
    let waiting = std::thread::spawn({
        let shared = shared.clone();
        move || read(&shared, Some(rev), Duration::from_secs(20)).unwrap()
    });
    change(&state, |c| (c.running, c.ended) = (None, Some(Instant::now())));
    let told = waiting.join().unwrap();
    assert_eq!((&told["counting"], told["rev"].as_u64() > Some(rev), told.get("sessions")), (&Value::Null, true, None), "the slow parts are only in the answer to a first ask");
}

#[test]
fn the_sessions_that_are_open_and_those_at_work_are_counted() {
    let world = crate::test_shared::world(&[ONE, TWO]);
    let state = state_dir(&world.shared).unwrap().to_path_buf();
    let all: Vec<_> = world.shared.sessions.read().unwrap().iter().cloned().collect();
    all[0].lock().unwrap().busy = true;
    let (sessions, index) = conversations(&world.shared, &state, &[]);
    assert_eq!((&sessions["open"], &sessions["working"]), (&json!(2), &json!(1)), "{sessions}");
    assert_eq!((&index["building"], &index["built"]), (&json!(false), &json!(0)), "no index was built: {index}");
}
