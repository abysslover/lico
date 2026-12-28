//! The window shows a turn that is open: a clock in the header, in the list and as the last line, which runs while nothing arrives and goes with the turn; a word of silence; a button and a key
//! that stop it.

use lico_stage::{centre, claude_args, host, lines, new_session, received, wait_until, Conn, Desk, Folder, Host, Shot, Start, Window};
use serde_json::{json, Value};
use std::time::Duration;

use crate::talks::common::{input, text};

/// A window that shows the one session of a host of Claude.
struct Seen {
    window: Window,
    conn: Conn,
    session: String,
    generation: i64,
    run: Host,
    folder: Folder,
}

/// `said` is what the session answers before the window opens; the window shows it once it has `count` lines.
#[track_caller]
fn seen(stall: Option<&str>, said: &str, count: usize) -> Seen {
    let folder = Folder::new();
    let start = Start::default().args(claude_args(&folder));
    let run = host(&folder, stall.into_iter().fold(start, |start, seconds| start.env("LICO_STALL_S", seconds)));
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, "claude", json!({}));
    if !said.is_empty() {
        conn.ok(input(&session, generation, "first", said));
        wait_until(|| lines(&run.log, &session).iter().any(|line| line == "[turn completed]"));
    }
    let desk = Desk::beside(&run);
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let window = desk.candidate(&["--ui"]);
    window.until(|u| u["frame"]["frames"].as_u64() >= Some(1));
    window.focus();
    window.show(&session, count);
    Seen { window, conn, session, generation, run, folder }
}

impl Seen {
    #[track_caller]
    fn begin(&mut self, id: &str, words: &str) {
        self.conn.ok(input(&self.session, self.generation, id, words));
    }

    fn count(&self, line: &str) -> usize {
        lines(&self.run.log, &self.session).iter().filter(|one| *one == line).count()
    }
}

/// The number between `word` and `unit`, with the minutes before it when there are some. No letter follows the unit.
fn count_after(text: &str, word: &str, unit: &str) -> Option<u64> {
    let rest = text.split_once(word)?.1;
    let (minutes, rest) = match rest.split_once(" m ").and_then(|(minutes, rest)| Some((minutes.parse::<u64>().ok()?, rest))) {
        Some(both) => both,
        None => (0, rest),
    };
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    let behind = rest[end..].strip_prefix(unit)?;
    (!behind.starts_with(char::is_alphabetic)).then_some(minutes * 60 + rest[..end].parse::<u64>().ok()?)
}

fn clock(u: &Value) -> Option<u64> {
    count_after(text(&u["header"]), "working ", " s")
}

/// The rows under the header, right of the list, in which two pictures differ.
fn below_the_header(a: &Shot, b: &Shot) -> usize {
    (40..a.height).filter(|y| (340..a.width).any(|x| a.at(x, *y) != b.at(x, *y))).count()
}

#[test]
fn a_clock_runs_while_nothing_arrives_and_goes_with_the_turn() {
    let mut w = seen(None, "hello", 3);
    let before = w.window.ui();
    assert!(clock(&before).is_none() && before["activity_line"] == "", "{}", before["header"]);
    w.begin("q", "quiet:42"); // long enough to see the clock run for two seconds
    let first = w.window.until(|u| clock(u).is_some());
    w.window.quiet(Duration::from_millis(120));
    let shot = w.window.shot();
    let at = clock(&first).unwrap();
    w.window.until(|u| clock(u) >= Some(at + 2));
    w.window.quiet(Duration::from_millis(120));
    let later = w.window.shot();
    let second = w.window.ui();
    assert!(clock(&second) >= Some(at + 2), "{} then {}", first["header"], second["header"]);
    let line = text(&second["activity_line"]);
    let inside = line.split_once('(').and_then(|(_, rest)| rest.split_once(" s)")).map(|(count, _)| count);
    assert!(line.starts_with("… working") && inside.is_some_and(|count| count.parse::<u64>().is_ok()), "{line}");
    assert!(count_after(text(&second["list_text"]), "working ", "s").is_some(), "the list says it too: {}", second["list_text"]);
    assert!(!w.window.lines().iter().any(|line| line.to_string().contains("working")), "it is no line of the conversation");
    assert!(!shot.without_total_line().differing_rows(&later.without_total_line()).is_empty(), "the screen did not change");
    assert!(below_the_header(&shot, &later) > 0, "only the header changed, and not the last line of the conversation");
    let frames = second["frame"]["frames"].as_u64().unwrap() - first["frame"]["frames"].as_u64().unwrap();
    assert!((1..=16).contains(&frames), "{frames} frames in about three seconds: at most four a second");

    wait_until(|| w.count("[turn completed]") == 2);
    let gone = w.window.until(|u| u["activity_line"] == "" && clock(u).is_none());
    assert!(text(&gone["header"]).contains("idle") && !text(&gone["list_text"]).contains("working"), "{} {}", gone["header"], gone["list_text"]);
    // the times of the last lines come a moment after them, and are drawn then
    w.window.until(|u| u["times"]["pending"] == false && u["times"]["hi"].as_i64() == Some(u["first_seq"].as_i64().unwrap() + u["lines_buffered"].as_i64().unwrap()));
    w.window.quiet(Duration::from_millis(150));
    let still = w.window.shot().without_total_line();
    std::thread::sleep(Duration::from_millis(1150)); // longer than a clock would need to tick
    assert_eq!(still.differing_rows(&w.window.shot().without_total_line()), [0; 0], "nothing works and nothing arrives, yet the screen moves");
}

#[test]
fn a_session_that_works_and_has_been_silent_is_said_to_be_silent() {
    let mut w = seen(Some("2"), "", 0);
    w.begin("t", "quiet:35");
    let quiet = w.window.until(|u| text(&u["header"]).contains("no output for"));
    assert!(count_after(text(&quiet["header"]), "no output for ", " s").is_some(), "{}", quiet["header"]);
    assert!(text(&quiet["activity_line"]).contains("no output for"), "{}", quiet["activity_line"]);
    assert!(count_after(text(&quiet["list_text"]), "silent ", "s").is_some(), "{}", quiet["list_text"]);
    let after = w.window.until(|u| !text(&u["header"]).contains("no output for") && text(&u["header"]).contains("idle"));
    assert_eq!(after["activity_line"], "");
}

#[test]
fn the_button_and_the_escape_key_stop_the_turn_and_the_header_counts_what_runs_in_the_background() {
    let mut w = seen(None, "bg:2", 2);
    wait_until(|| w.conn.session(&w.session)["background"] == 2);
    let still = json!({"runs": false, "rect": null});
    let idle = w.window.until(|u| text(&u["header"]).contains("waiting | BG: 2"));
    assert_eq!(idle["turn_stop"], still);
    assert!(text(&idle["activity_line"]).starts_with("… waiting for 2 tasks that it started"), "{}", idle["activity_line"]);
    for n in 1..=2 {
        w.begin(&format!("h{n}"), "hang");
        let runs = w.window.until(|u| !u["turn_stop"]["rect"].is_null() && u["activity_line"] != "");
        match n {
            1 => w.window.click(centre(&runs["turn_stop"]["rect"])),
            _ => w.window.key("Escape"),
        }
        wait_until(|| w.count("[turn stopped]") == n);
        let after = w.window.until(|u| u["turn_stop"] == still);
        assert_eq!(after["selected"], *w.session, "the conversation stays open");
    }
    assert_eq!(std::fs::read_to_string(received(&w.folder, "claude")).unwrap().matches(r#""subtype":"interrupt""#).count(), 2);
    w.window.key("Escape"); // nothing runs: it goes to the first page
    w.window.until(|u| u["selected"] == "");
}
