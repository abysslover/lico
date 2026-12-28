//! A conversation that is opened again shows for every saying the time it was said, and not the time of opening.

use lico_stage::accounts::account;
use lico_stage::{calls, lines, received, seeds, wait_until, Conn, Folder};
use serde_json::{json, Value};
use std::path::Path;

use crate::talks::common::{chats_host, home_of, host_of, own, path, place, text, valid};

/// Ten o'clock on the first of September 2026, UTC: long before any run of these tests.
pub const TEN: u64 = 1_788_256_800;
/// When the records were last written: a record of this moment would be a conversation that runs elsewhere.
pub const QUIET: u64 = 1_760_000_000;

/// So many seconds after ten on a day of September, as the programs write it, and in seconds since 1970.
pub fn moment(day: u64, seconds: u64) -> (String, u64) {
    (format!("2026-09-{day:02}T10:{:02}:{:02}.250Z", seconds / 60, seconds % 60), TEN + (day - 1) * 86_400 + seconds)
}

pub fn at(mut line: Value, moment: &(String, u64)) -> Value {
    line["timestamp"] = moment.0.clone().into();
    line
}

/// The time the host keeps for each of the first lines of a session: a run of times holds until the next one begins.
#[track_caller]
pub fn times(conn: &mut Conn, session: &str, count: usize) -> Vec<Option<u64>> {
    let reply = valid(conn, json!({"op": "stamps", "session": session, "from": 0, "until": count}));
    let runs: Vec<(u64, u64)> = reply["stamps"].as_array().unwrap().iter().map(|run| (run[0].as_u64().unwrap(), run[1].as_u64().unwrap())).collect();
    (0..count as u64).map(|seq| runs.iter().rev().find(|(first, _)| *first <= seq).map(|(_, second)| *second)).collect()
}

/// Waits until the record of a session holds `count` lines of what was said, and gives the record and where those lines are.
#[track_caller]
pub fn sayings(log: &Path, session: &str, count: usize, said: fn(&str) -> bool) -> (Vec<String>, Vec<usize>) {
    let of = |record: &[String]| record.iter().enumerate().filter(|(_, line)| said(line)).map(|(at, _)| at).collect::<Vec<_>>();
    wait_until(|| of(&lines(log, session)).len() >= count);
    let record = lines(log, session);
    let at = of(&record);
    assert_eq!(at.len(), count, "{record:?}");
    (record, at)
}

fn a_saying(line: &str) -> bool {
    line.contains("saying ")
}

pub fn role(n: u64) -> &'static str {
    if n % 2 == 0 { "user" } else { "assistant" }
}

#[test]
fn a_conversation_of_claude_opens_with_the_time_of_every_saying_and_its_first_line_with_the_first_of_them() {
    let folder = Folder::new();
    let project = place(&folder, "proj");
    let run = chats_host(&folder, vec![]);
    let mut conn = run.conn();
    let claude = account(&mut conn, "claude", "C");
    let moments: Vec<_> = (0..8).map(|n| moment(1 + n / 4, 300 * n)).collect();
    let record: Vec<Value> = (0..8).map(|n| at(seeds::claude_said(path(&project), role(n), &format!("saying {n}")), &moments[n as usize])).collect();
    seeds::record(&seeds::claude_place(&home_of(&folder, &claude, "claude"), "w", &own("cl-times")), &record, QUIET);
    let made = valid(&mut conn, json!({"op": "session.create", "kind": "claude", "account": claude, "cwd": project, "mode": "auto", "resume_latest": true}));
    assert_eq!(made["resumed"], true);
    let session = text(&made["session"]);
    let (lines, said) = sayings(&run.log, session, 8, a_saying);
    let times = times(&mut conn, session, lines.len());
    let want: Vec<Option<u64>> = moments.iter().map(|(_, second)| Some(*second)).collect();
    assert_eq!(said.iter().map(|at| times[*at]).collect::<Vec<_>>(), want, "{lines:?} {times:?}");
    assert_eq!(times[0], want[0], "the line that says it was resumed has the time of the first saying");
    assert!(times[..=said[7]].iter().all(|time| time.is_some() && *time <= want[7]), "no line up to the last saying has the time of opening: {times:?}");
}

#[test]
fn a_conversation_of_codex_opens_with_the_time_of_every_saying() {
    const ID: &str = "019a1111-2222-7000-8000-0000000000c3";
    let folder = Folder::new();
    let project = place(&folder, "proj");
    let run = chats_host(&folder, vec![]);
    let mut conn = run.conn();
    let codex = account(&mut conn, "codex", "X");
    let moments: Vec<_> = (0..6).map(|n| moment(1, 300 * n)).collect();
    let mut record = vec![at(json!({"type": "session_meta", "payload": {"id": ID, "cwd": project}}), &moments[0])];
    record.extend((1..6).map(|n| at(seeds::codex_said(role(n + 1), &format!("saying {n}")), &moments[n as usize])));
    seeds::record(&seeds::codex_place(&home_of(&folder, &codex, "codex"), "2026-09-01", ID), &record, QUIET);
    let made = valid(&mut conn, json!({"op": "session.create", "kind": "codex", "account": codex, "cwd": project, "mode": "auto", "resume_id": ID}));
    let session = text(&made["session"]);
    let (lines, said) = sayings(&run.log, session, 5, a_saying);
    let times = times(&mut conn, session, lines.len());
    assert_eq!(said.iter().map(|at| times[*at]).collect::<Vec<_>>(), moments[1..].iter().map(|(_, second)| Some(*second)).collect::<Vec<_>>(), "{lines:?} {times:?}");
}

#[test]
fn a_long_conversation_opens_with_its_end_and_not_with_its_front() {
    const COUNT: u64 = 700; // of a thousand letters each: far more than the 256 KiB that are read
    let folder = Folder::new();
    let project = place(&folder, "proj");
    let run = chats_host(&folder, vec![]);
    let mut conn = run.conn();
    let claude = account(&mut conn, "claude", "C");
    let record: Vec<Value> =
        (0..COUNT).map(|n| at(seeds::claude_said(path(&project), role(n), &format!("saying {n:04} {}", "x".repeat(1000))), &moment(1, n))).collect();
    let file = seeds::claude_place(&home_of(&folder, &claude, "claude"), "w", "cl-long");
    seeds::record(&file, &record, QUIET);
    assert!(std::fs::metadata(file).unwrap().len() > 600 << 10);
    let made = valid(&mut conn, json!({"op": "session.create", "kind": "claude", "account": claude, "cwd": project, "mode": "auto", "resume_latest": true}));
    let session = text(&made["session"]);
    let (lines, said) = sayings(&run.log, session, 24, a_saying);
    let numbers: Vec<u64> = said.iter().map(|at| lines[*at].split("saying ").nth(1).unwrap()[..4].parse().unwrap()).collect();
    assert!(numbers.is_sorted() && numbers.last() == Some(&(COUNT - 1)), "the last saying is the last one shown: {numbers:?}");
    assert!(numbers[0] > COUNT - 400, "what stands before it is its neighbours and not the front of the record: {numbers:?}");
    assert_eq!(times(&mut conn, session, lines.len()).last().unwrap(), &Some(moment(1, COUNT - 1).1));
}

#[test]
fn a_conversation_of_agy_opens_with_the_times_of_its_store() {
    const CONVERSATION: &str = "3f2a9c1e-7b4d-4e55-9a60-1d2c3b4a5f66";
    let folder = Folder::new();
    seeds::agy(&folder.join("home"), CONVERSATION, &seeds::agy_turns(40));
    let earlier = json!({CONVERSATION: [{"role": "user", "text": "earlier question"}, {"role": "agent", "text": "earlier answer"}]});
    std::fs::write(format!("{}.sessions", received(&folder, "agy").display()), earlier.to_string()).unwrap();
    let run = host_of(&folder, "agy");
    let mut conn = run.conn();
    let made = conn.ok(json!({"op": "session.create", "kind": "agy", "cwd": place(&folder, "work"), "resume_id": CONVERSATION}));
    wait_until(|| calls(&folder, "agy", "session/resume").iter().any(|params| params["sessionId"] == CONVERSATION));
    assert!(calls(&folder, "agy", "session/load").is_empty());
    let session = text(&made["session"]);
    // the words of the person, an answer, and the answer as it was shown, of the last eight turns
    let of_a_turn = |line: &str| ["question ", "answer ", "shown "].iter().any(|word| line.split(word).skip(1).any(|rest| rest.starts_with(|c: char| c.is_ascii_digit())));
    let (lines, said) = sayings(&run.log, session, 24, of_a_turn);
    let times = times(&mut conn, session, lines.len());
    let want: Vec<Option<u64>> = (32..40).flat_map(|n| [4, 5, 6].map(|second| Some(seeds::AGY_BASE + 14 * n + second))).collect();
    assert_eq!(said.iter().map(|at| times[*at]).collect::<Vec<_>>(), want, "{lines:?}");
    assert_eq!(times[0], want[0], "the line that says it was resumed has the time of the first saying");
    assert!(times[..=said[23]].is_sorted(), "{times:?}");
}
