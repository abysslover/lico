//! Beside each block of a conversation the window shows when it was written: to the second where there is room, shorter where there is less, and with a `~` where nobody kept the time.

use lico_stage::accounts::account;
use lico_stage::{claude_args, lines, new_session, seeds, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use crate::talks::common::{input, next_second, on_the_clock, seconds, text, until_idle};

/// What the window has for the first true time when there is none.
const NEVER: i64 = i64::MAX;

/// A desk with a host of Claude and one session that has had a turn.
struct Told {
    desk: Desk,
    conn: Conn,
    session: String,
    generation: i64,
}

/// What the host of a desk is started with: Claude, and a log as text.
fn args(desk: &Desk) -> Vec<OsString> {
    [&claude_args(&desk.folder)[..], &["--text".into(), "--log-dir".into(), desk.state().join("log").into()]].concat()
}

#[track_caller]
fn told(words: &str) -> Told {
    let desk = Desk::new();
    desk.host(0, &args(&desk));
    let mut conn = desk.conn();
    let of = account(&mut conn, "claude", "Work");
    let (session, generation) = new_session(&mut conn, "claude", json!({"account": of, "mode": "auto", "name": "when"}));
    let mut told = Told { desk, conn, session, generation };
    told.turn("q1", words, 1);
    told
}

impl Told {
    fn log(&self) -> PathBuf {
        self.desk.state().join("log")
    }

    /// The person says `words`; then the session has had `turns` turns.
    #[track_caller]
    fn turn(&mut self, id: &str, words: &str, turns: usize) {
        self.conn.ok(input(&self.session, self.generation, id, words));
        wait_until(|| lines(&self.log(), &self.session).iter().filter(|line| *line == "[turn completed]").count() >= turns);
        until_idle(&mut self.conn, &self.session);
    }

    /// The window with the conversation in front.
    #[track_caller]
    fn shown(&self) -> Window {
        let window = self.desk.open();
        window.until(|u| u["tabs"]["items"].as_array().unwrap().len() == 1);
        window.click(window.tab_body(&self.session));
        window.until(|u| u["selected"] == *self.session && u["shown_lines"].as_array().unwrap().len() >= 2);
        window
    }

    /// The number after the one of the last line.
    fn end(&mut self) -> i64 {
        self.conn.session(&self.session)["seq"].as_i64().unwrap() + 1
    }
}

/// The times the window draws, from the top.
fn drawn(times: &Value) -> Vec<String> {
    times["drawn"].as_array().unwrap().iter().map(|row| text(&row[2]).to_string()).collect()
}

/// The second in which the clock of this computer shows `at`, looked for from `from` to `to`.
#[track_caller]
fn second_of(at: &str, from: u64, to: u64) -> u64 {
    (from..=to).find(|second| on_the_clock(*second) == at).unwrap_or_else(|| panic!("{at} is not between {} and {}", on_the_clock(from), on_the_clock(to)))
}

/// Whether a text has the form of `like`, in which a 0 stands for any digit.
fn formed(text: &str, like: &str) -> bool {
    text.chars().count() == like.chars().count() && text.chars().zip(like.chars()).all(|(c, l)| if l == '0' { c.is_ascii_digit() } else { c == l })
}

#[test]
fn the_window_learns_when_the_lines_it_holds_were_written_follows_new_ones_and_asks_for_nothing_it_knows() {
    let began = seconds();
    let mut told = told("First question");
    let window = told.shown();
    let end = told.end();
    let shown = window.until(|u| {
        let times = &u["times"];
        times["session"] == *told.session && times["pending"] == false && times["answered"].as_i64() >= Some(1) && times["lo"].as_i64().unwrap() <= u["first_seq"].as_i64().unwrap() && times["hi"] == end
    });
    let known = &shown["times"];
    assert!(known["runs"].as_i64() >= Some(1) && known["last_run"][0].as_i64().unwrap() < known["hi"].as_i64().unwrap(), "{known}");
    let (first, newest) = (known["first"].as_u64().unwrap(), known["newest"].as_u64().unwrap());
    assert!(began - 2 <= first && first <= newest && newest <= seconds() + 1, "{known} since {began}");
    assert_eq!(known["asked"], known["answered"], "one question at a time, and each is answered");

    let times = window.until(|u| u["times"]["gutter"].as_f64() > Some(0.0) && !drawn(&u["times"]).is_empty())["times"].clone();
    let texts = drawn(&times);
    assert!(texts.iter().all(|text| formed(text, "0000-00-00 00:00:00")), "{texts:?}");
    let at: Vec<u64> = texts.iter().map(|text| second_of(text, began - 2, seconds() + 2)).collect();
    let tops: Vec<f64> = times["drawn"].as_array().unwrap().iter().map(|row| row[0].as_f64().unwrap()).collect();
    assert!(at.is_sorted() && tops.is_sorted(), "{times}");
    assert!(texts.len() >= 2 && times["gutter"].as_f64() >= Some(21.0 * 8.0), "the line of the person and the answer are blocks of their own: {times}");

    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(window.ui()["times"]["asked"], known["asked"], "nothing is missing, so nothing is asked");

    next_second();
    told.turn("q2", "Second question", 2);
    let end = told.end();
    let after = window.until(|u| u["times"]["hi"] == end && u["times"]["pending"] == false)["times"].clone();
    assert!(after["asked"].as_i64() > known["asked"].as_i64() && after["asked"] == after["answered"], "{after}");
    assert_eq!(after["lo"].as_i64().unwrap(), known["lo"].as_i64().unwrap(), "what was known stays");
    assert!(after["newest"].as_u64() > Some(newest) && after["runs"].as_i64() > known["runs"].as_i64(), "{after}");
}

#[test]
fn a_narrower_window_shows_the_time_in_a_shorter_form_and_none_when_the_text_would_have_less_than_sixty_columns() {
    let told = told("First question");
    let window = told.shown();
    // the list takes 330 points, a column 8.5: 1100 points hold 89 columns, 1000 hold 77, 960 hold 73 and 900 hold 66
    let at = |width: u32, form: &str, like: &str| -> f64 {
        window.display.resize(window.id(), width, 700);
        let times = window.until(|u| u["times"]["form"] == form && (form == "none" || !drawn(&u["times"]).is_empty()))["times"].clone();
        assert!(drawn(&times).iter().all(|text| formed(text, like)), "{width}: {times}");
        let gutter = times["gutter"].as_f64().unwrap();
        assert_eq!(gutter > 0.0, form != "none", "{width}: {times}");
        gutter
    };
    let wide = at(1100, "full", "0000-00-00 00:00:00");
    let short = at(1000, "short", "00-00 00:00:00");
    let clock = at(960, "clock", "00:00:00");
    assert!(clock < short && short < wide, "{clock} {short} {wide}");
    at(900, "none", "");
    assert_eq!(drawn(&window.ui()["times"]), [""; 0]);
    assert_eq!(at(1100, "full", "0000-00-00 00:00:00"), wide, "the same window has the same gutter again");
}

#[test]
fn lines_whose_time_was_never_kept_show_about_when_with_a_tilde_and_the_ones_written_now_their_own_second() {
    let mut told = told("An old question");
    let long_ago = seconds() - 5 * 86_400;
    let (state, log) = (told.desk.state(), told.log());
    let file = state.join(format!("log.times/{}.times", told.session));
    let named = || {
        let all: Value = std::fs::read(state.join("registry/sessions.json")).ok().and_then(|all| serde_json::from_slice(&all).ok()).unwrap_or_default();
        all["sessions"].as_array().is_some_and(|all| all.iter().any(|one| one["session"] == *told.session && one["provider_session"].is_string()))
    };
    // the host has written down which conversation the session holds, so that it can go on
    wait_until(|| file.exists() && named());
    told.desk.stop_host();
    std::fs::remove_file(&file).unwrap(); // as beside a log of an older build
    let parts: Vec<PathBuf> = std::fs::read_dir(&log).unwrap().map(|e| e.unwrap().path()).filter(|path| path.extension().is_some_and(|kind| kind == "seg")).collect();
    assert!(!parts.is_empty());
    parts.iter().for_each(|part| seeds::changed_at(part, long_ago));
    told.desk.host(0, &args(&told.desk));
    told.conn = told.desk.conn();

    let window = told.shown();
    let times = window.until(|u| u["times"]["gutter"].as_f64() > Some(0.0) && u["times"]["pending"] == false && !drawn(&u["times"]).is_empty())["times"].clone();
    for text in drawn(&times) {
        second_of(text.strip_prefix('~').unwrap_or_else(|| panic!("no estimate: {text}")), long_ago - 2, long_ago + 2);
    }
    assert_eq!(times["approx_below"], NEVER, "every time is an estimate");

    let resumed = told.conn.ok(json!({"op": "session.resume", "session": told.session, "generation": told.generation}));
    told.generation = resumed["generation"].as_i64().unwrap();
    told.turn("q2", "A new question", 2);
    let guess = |text: &String| text.starts_with('~');
    let both = window.until(|u| drawn(&u["times"]).iter().any(guess) && !drawn(&u["times"]).iter().all(guess));
    let texts = drawn(&both["times"]);
    assert!(texts.iter().is_sorted_by_key(|text| !guess(text)), "the estimates come first: {texts:?}");
    for text in texts.iter().filter(|text| !guess(text)) {
        second_of(text, seconds() - 120, seconds() + 2);
    }
    let below = window.ui()["times"]["approx_below"].as_i64().unwrap();
    assert!((0..NEVER).contains(&below), "{below}");
}
