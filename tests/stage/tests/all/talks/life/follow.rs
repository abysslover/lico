//! A conversation that another program drives is followed: what is said there appears in its tab here with the time it was said, while a window shows it, and Lico's own box opens again when
//! that program is gone. The other program is a process of the test, or the test itself with the store of agy open.

use lico_stage::accounts::account;
use lico_stage::agy::{knows, opened};
use lico_stage::agy_store::Step;
use lico_stage::proc::Proc;
use lico_stage::{claude_args, host, lines, seeds, Conn, Desk, Folder, Host, Programs, Start};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{keeps_open, names_it, noticed, NOTICED};
use crate::talks::chats::times::{at, moment, role, times, QUIET, TEN};
use crate::talks::common::{home_of, on_the_clock, own, own_number, path, place, said, text, valid};

/// The host looks every quarter of a second, not every two or three.
const QUICK: [(&str, &str); 2] = [("LICO_FOLLOW_EVERY_MS", "250"), ("LICO_HELD_KEEP_MS", "250")];
/// Long after the times of the store, so that no time of opening is taken for it.
const LATE: u64 = 1_764_100_000;

/// What must not come is given six looks of the host.
fn six_looks() {
    std::thread::sleep(Duration::from_millis(1500));
}

/// A session on a conversation that another program may drive.
struct Followed {
    conn: Conn,
    session: String,
    /// The window that shows it.
    window: Option<Conn>,
    /// The record or the store of the program.
    file: PathBuf,
    project: PathBuf,
    run: Host,
    folder: Folder,
}

impl Followed {
    fn said(&self, part: &str) -> bool {
        said(&self.run.log, &self.session, part)
    }

    #[track_caller]
    fn until_said(&self, part: &str) {
        noticed(|| self.said(part));
    }

    #[track_caller]
    fn shown(&mut self) {
        let mut window = self.run.conn();
        window.ok(json!({"op": "subscribe", "session": self.session, "after": -1, "snapshot": true}));
        self.window = Some(window);
    }

    fn held(&mut self) -> bool {
        !self.conn.session(&self.session)["held_by"].is_null()
    }

    #[track_caller]
    fn until_held(&mut self, held: bool) {
        noticed(|| self.held() == held);
    }

    /// The lines that hold `part`, each with the time the host has for it.
    #[track_caller]
    fn timed(&mut self, part: &str) -> Vec<(String, Option<u64>)> {
        let record = lines(&self.run.log, &self.session);
        let times = times(&mut self.conn, &self.session, record.len());
        record.into_iter().zip(times).filter(|(line, _)| line.contains(part)).collect()
    }
}

fn quick(programs: Programs, folder: &Folder) -> Start {
    let start = Start::default().args(["--text", "--state-dir"]).arg(folder.join("state")).args(programs.args(folder));
    QUICK.iter().fold(start, |start, (name, value)| start.env(name, *value))
}

/// A conversation of agy with three turns in its store, opened here and shown by a window.
#[track_caller]
fn of_agy() -> Followed {
    let id = own_number("7c1d5e90-2a6b-4f38-8b17");
    let folder = Folder::new();
    let file = seeds::agy(&folder.join("home"), &id, &seeds::agy_turns(3));
    knows(&folder, &[&id]);
    let start = QUICK.iter().fold(Start::default().args(Programs::new().with(&folder, "agy", &[]).args(&folder)), |start, (name, value)| start.env(name, *value));
    let run = host(&folder, start);
    let mut conn = run.conn();
    let project = place(&folder, "work");
    let made = conn.ok(json!({"op": "session.create", "kind": "agy", "cwd": project, "resume_id": id}));
    noticed(|| !opened(&folder).is_empty());
    let session = text(&made["session"]).to_string();
    let mut one = Followed { conn, session, window: None, file, project, run, folder };
    one.until_said(">> question 2");
    assert_eq!(opened(&one.folder), [("session/resume".to_string(), Some(id))], "asked for once, never begun anew and never loaded");
    one.shown();
    one
}

/// The other program: it appends to the store and never folds its log back into the file.
fn writer_of(file: &Path) -> Connection {
    let writer = Connection::open(file).unwrap();
    writer.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    writer
}

/// The same conversation, open in another program too.
#[track_caller]
fn of_agy_elsewhere() -> (Connection, Followed) {
    let mut one = of_agy();
    let writer = writer_of(&one.file);
    writer.query_row("SELECT count(*) FROM steps", [], |_| Ok(())).unwrap(); // the file is opened by the first question
    one.until_held(true);
    (writer, one)
}

fn add(writer: &Connection, step: Step) {
    writer.execute("INSERT INTO steps (idx, step_type, status, step_payload) VALUES (?, ?, ?, ?)", params![step.idx, step.kind, step.status, step.payload]).unwrap();
}

#[test]
fn what_another_program_writes_into_a_conversation_of_agy_appears_with_its_time_and_an_answer_still_being_written_is_waited_for() {
    let (writer, mut one) = of_agy_elsewhere();
    let before = lines(&one.run.log, &one.session).len();
    add(&writer, Step::person(15, Some(LATE), "late question"));
    add(&writer, Step::program(16, Some(LATE + 3), Some("late plain"), None, Some("late shown")));
    one.until_said("late shown");
    assert!(one.said(">> late question") && !one.said("late plain"), "the answer as the program shows it, as when the conversation is opened");
    assert!(lines(&one.run.log, &one.session).len() > before);
    let seconds = |found: Vec<(String, Option<u64>)>| found.into_iter().map(|(_, second)| second).collect::<Vec<_>>();
    assert_eq!((seconds(one.timed("late question")), seconds(one.timed("late shown"))), (vec![Some(LATE)], vec![Some(LATE + 3)]), "each once");

    add(&writer, Step::program(17, Some(LATE + 10), Some("p"), None, Some("half an answer")).with_status(1));
    add(&writer, Step::tool(18, Some(LATE + 11), "TOOL-OUTPUT-NEVER-SHOWN"));
    six_looks();
    assert!(!one.said("half an answer"));
    let whole = Step::program(17, Some(LATE + 10), Some("p"), None, Some("a whole answer"));
    writer.execute("UPDATE steps SET status = 3, step_payload = ? WHERE idx = 17", params![whole.payload]).unwrap();
    one.until_said("a whole answer");
    assert!(!one.said("half an answer") && !one.said("TOOL-OUTPUT"), "a tool's output is no saying");
}

#[test]
fn what_is_said_while_no_window_shows_the_conversation_comes_with_its_time_when_one_does() {
    let (writer, mut one) = of_agy_elsewhere();
    add(&writer, Step::person(15, Some(LATE), "said while a window looked"));
    one.until_said("said while a window looked");
    one.window = None;
    std::thread::sleep(Duration::from_millis(500)); // two looks: none falls between the end of the window and what is said next
    add(&writer, Step::person(16, Some(LATE + 20), "said while nobody looked"));
    six_looks();
    assert!(!one.said("said while nobody looked"), "a session that no window shows is not read");
    one.shown();
    one.until_said("said while nobody looked");
    assert_eq!(one.timed("said while nobody looked").iter().map(|(_, second)| *second).collect::<Vec<_>>(), [Some(LATE + 20)]);
    assert_eq!(one.timed("said while a window looked").len(), 1, "nothing twice");
}

#[test]
fn more_than_one_look_takes_comes_in_its_order_and_each_saying_once() {
    let (mut writer, mut one) = of_agy_elsewhere();
    let all = writer.transaction().unwrap();
    (0..45).for_each(|n| add(&all, Step::person(20 + n, Some(LATE + 100 + n as u64), &format!("burst {n:02}")))); // a look takes 40
    all.commit().unwrap();
    one.until_said("burst 44");
    let burst: Vec<(String, Option<u64>)> = one.timed("burst ").into_iter().map(|(line, second)| (line[line.find("burst").unwrap()..].to_string(), second)).collect();
    assert_eq!(burst, (0..45).map(|n| (format!("burst {n:02}"), Some(LATE + 100 + n))).collect::<Vec<_>>());
}

#[test]
fn a_conversation_that_no_other_program_has_open_is_not_followed() {
    let mut one = of_agy();
    assert!(!one.held());
    let writer = writer_of(&one.file);
    add(&writer, Step::person(15, Some(LATE), "said by no one we know"));
    drop(writer);
    six_looks();
    assert!(!one.held() && !one.said("said by no one we know"), "Lico's own program writes the record of its own session");
}

fn claude_line(project: &Path, role: &str, text: &str, moment: Option<&(String, u64)>) -> String {
    let said = seeds::claude_said(path(project), role, text);
    format!("{}\n", moment.map_or(said.clone(), |moment| at(said, moment)))
}

fn append(file: &Path, words: &str) {
    std::fs::OpenOptions::new().append(true).open(file).unwrap().write_all(words.as_bytes()).unwrap();
}

/// A conversation of Claude with four old sayings, opened here, shown by a window, and on the command line of another program.
#[track_caller]
fn of_claude(name: &str) -> (Proc, Followed) {
    let (id, folder) = (own(name), Folder::new());
    let project = place(&folder, "proj");
    let run = host(&folder, quick(Programs::new().with(&folder, "claude", &[]), &folder));
    let mut conn = run.conn();
    let claude = account(&mut conn, "claude", "C");
    let file = seeds::claude_place(&home_of(&folder, &claude, "claude"), "w", &id);
    let record: Vec<Value> = (0..4).map(|n| at(seeds::claude_said(path(&project), role(n), &format!("first saying {n}")), &moment(1, 60 * n))).collect();
    seeds::record(&file, &record, QUIET);
    let made = valid(&mut conn, json!({"op": "session.create", "kind": "claude", "account": claude, "cwd": project, "mode": "auto", "resume_id": id}));
    let mut one = Followed { conn, session: text(&made["session"]).to_string(), window: None, file, project, run, folder };
    one.until_said("first saying 3");
    one.shown();
    let other = names_it(&id);
    one.until_held(true);
    (other, one)
}

#[test]
fn what_another_program_appends_to_a_record_of_claude_appears_with_its_time_and_half_a_line_is_waited_for() {
    let (_other, mut one) = of_claude("cl-follow");
    let last = claude_line(&one.project, "user", "second saying 2", Some(&moment(2, 120)));
    let (half, rest) = last.split_at(40);
    append(&one.file, &[&claude_line(&one.project, "user", "second saying 0", Some(&moment(2, 0))), &claude_line(&one.project, "assistant", "second saying 1", None), half].concat());
    one.until_said("second saying 1");
    six_looks();
    assert!(!one.said("second saying 2"));
    append(&one.file, rest);
    one.until_said("second saying 2");
    let second: Vec<_> = one.timed("second saying").into_iter().map(|(_, second)| second).collect();
    assert_eq!(second, [0, 0, 120].map(|n| Some(moment(2, n).1)), "each once; one without a time takes that of the one before it");
    assert_eq!(one.timed("first saying").len(), 4);
}

#[test]
fn a_record_of_claude_is_followed_no_longer_once_the_other_program_is_closed() {
    let (other, mut one) = of_claude("cl-follow-left");
    drop(other);
    one.until_held(false);
    append(&one.file, &claude_line(&one.project, "user", "after the other left", Some(&moment(3, 0))));
    six_looks();
    assert!(!one.said("after the other left"));
}

#[test]
fn what_another_program_appends_to_a_record_of_codex_appears_with_its_time() {
    let (id, folder) = (own_number("019a1111-2222-7000-8000"), Folder::new());
    let project = place(&folder, "proj");
    let run = host(&folder, quick(Programs::new().with(&folder, "codex", &[]), &folder));
    let mut conn = run.conn();
    let codex = account(&mut conn, "codex", "X");
    let file = seeds::codex_place(&home_of(&folder, &codex, "codex"), "2026-09-01", &id);
    let of = |n: u64, words: &str, moment: &(String, u64)| at(seeds::codex_said(role(n + 1), words), moment);
    let head = at(json!({"type": "session_meta", "payload": {"id": id, "cwd": project}}), &moment(1, 0));
    seeds::record(&file, &[head, of(1, "first saying 1", &moment(1, 60)), of(2, "first saying 2", &moment(1, 120))], QUIET);
    let made = valid(&mut conn, json!({"op": "session.create", "kind": "codex", "account": codex, "cwd": project, "mode": "auto", "resume_id": id}));
    let mut one = Followed { conn, session: text(&made["session"]).to_string(), window: None, file, project, run, folder };
    one.until_said("first saying 2");
    one.shown();
    let _other = keeps_open(&one.file);
    one.until_held(true);
    append(&one.file, &format!("{}\n", at(json!({"type": "event_msg", "payload": {"type": "agent_message", "message": "event only"}}), &moment(1, 3540))));
    six_looks();
    assert!(!one.said("event only"), "an event is the twin of a message that comes in its own time");
    append(&one.file, &format!("{}\n{}\n", of(1, "second saying 1", &moment(2, 0)), of(2, "second saying 2", &moment(2, 60))));
    one.until_said("second saying 2");
    let second: Vec<_> = one.timed("second saying").into_iter().map(|(_, second)| second).collect();
    assert_eq!(second, [0, 60].map(|n| Some(moment(2, n).1)), "each once");
}

/// With the times of the person: the other tests look sooner, so only this one sees how often the host really looks.
#[test]
fn the_tab_of_a_conversation_held_elsewhere_grows_with_the_times_it_was_said_and_the_box_opens_when_the_other_program_is_gone() {
    let id = &own("cl-follow-window")[..];
    let desk = Desk::new();
    let project = place(&desk.folder, "proj");
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let claude = account(&mut conn, "claude", "Work");
    let file = seeds::claude_place(&desk.state().join("accounts").join(&claude).join("claude"), "w", id);
    let record: Vec<Value> = (0..4).map(|n| at(seeds::claude_said(path(&project), role(n), &format!("first saying {n}")), &moment(1, 300 * n + 7))).collect();
    seeds::record(&file, &record, QUIET);
    let made = valid(&mut conn, json!({"op": "session.create", "kind": "claude", "account": claude, "cwd": project, "mode": "auto", "resume_id": id}));
    let session = text(&made["session"]);
    let window = desk.open();
    window.until(|u| u["tabs"]["items"].as_array().unwrap().len() == 1);
    window.click(window.tab_body(session));
    let shows = |u: &Value, part: &str| u["shown_lines"].as_array().unwrap().iter().any(|line| line.to_string().contains(part));
    window.until(|u| u["selected"] == session && shows(u, "first saying 3"));

    let other = names_it(id);
    window.until_upto(NOTICED, |u| text(&u["header"]).contains("읽기 전용"));
    let late = [(3, "second saying 0"), (69, "second saying 1")];
    let words: Vec<String> = late.iter().enumerate().map(|(n, (second, words))| claude_line(&project, role(n as u64), words, Some(&moment(2, *second)))).collect();
    append(&file, &words.concat());
    window.until_upto(NOTICED, |u| shows(u, "second saying 1"));
    let clock = late.map(|(second, _)| on_the_clock(TEN + 86_400 + second));
    let drawn = |u: &Value| u["times"]["drawn"].as_array().unwrap().iter().map(|row| text(&row[2]).to_string()).collect::<Vec<_>>();
    let ready = |u: &Value| u["times"]["session"] == session && u["times"]["pending"] == false && u["times"]["gutter"].as_f64() > Some(0.0);
    let rows = drawn(&window.until_upto(NOTICED, |u| ready(u) && clock.iter().all(|time| drawn(u).contains(time))));
    let today = on_the_clock(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());
    assert!(rows.iter().all(|row| row[..10] != today[..10]), "every line has the time it was said: {rows:?}");

    drop(other);
    window.until_upto(NOTICED, |u| !text(&u["header"]).contains("읽기 전용"));
}
