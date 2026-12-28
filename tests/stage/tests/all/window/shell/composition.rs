//! Korean typed through a real input method (ibus, Hangul, the two-set keyboard).

use lico_stage::{echoes, host, wait_until, Desk, Folder, Start, Window};
use serde_json::Value;
use std::time::{Duration, Instant};

pub const KEYS: [&str; 20] = ["d", "k", "s", "s", "u", "d", "g", "k", "t", "p", "d", "y", "space", "g", "k", "s", "r", "m", "f", "space"];
pub const TEXT: &str = "안녕하세요 한글 ";

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// The `ime` events of the window until none has come for `quiet`, at most `limit`.
fn heard(window: &Window, quiet: u64, limit: u64) -> Vec<Value> {
    let (end, mut last) = (Instant::now() + Duration::from_millis(limit), Instant::now());
    let mut all = Vec::new();
    while Instant::now() < end && last.elapsed() < Duration::from_millis(quiet) {
        if let Some(event) = window.event(Duration::from_millis(50)).filter(|e| e["ev"] == "ime") {
            all.push(event);
            last = Instant::now();
        }
    }
    all
}

/// Nothing that is committed is ever taken back or written again while the person types, whatever the speed and whether output comes in meanwhile, and the text is what the keys spell.
#[test]
fn a_korean_sentence_survives_fast_typing() {
    the_sentence_arrives_whole([("normal", 80, 0), ("fast", 8, 0)]);
}

#[test]
fn a_korean_sentence_survives_fast_typing_under_output() {
    the_sentence_arrives_whole([("under output", 40, 1), ("fast under output", 8, 1)]);
}

/// Each run is a label, the milliseconds between two keys and how many sessions write meanwhile.
fn the_sentence_arrives_whole(runs: [(&str, u64, u32); 2]) {
    let desk = Desk::new(); // the display and its input method, for the two runs; each has its own host and window
    desk.with_input_method();
    for (label, delay, producing) in runs {
        desk.input_method_again();
        let folder = Folder::new();
        let host = host(&folder, Start { sessions: 1, producing, history: 500, retain: 2048, ..Start::default() });
        let window = desk.candidate_of(&host.socket, &[]);
        window.send(&format!("show {}", host.sessions[0]));
        window.expect("state", Some("subscribed"));
        pause(300); // the window makes its input context after it is ready, and does not say when
        window.focus();
        pause(500);
        heard(&window, 200, 1000);
        window.display.keys(&["shift+space"], Duration::from_millis(12)); // from Latin to Hangul
        heard(&window, 300, 1000);
        window.display.keys(&KEYS, Duration::from_millis(delay));
        let mut events = heard(&window, 400, 4000);
        window.send("text");
        events.extend(heard(&window, 250, 2000));

        let mut committed = String::new();
        for event in events.iter().filter(|e| e["kind"] == "text") {
            let text = event["text"].as_str().unwrap();
            assert!(text.starts_with(&committed), "{label}: {committed:?} became {text:?}");
            committed = text.into();
        }
        assert_eq!(committed, TEXT, "{label}: {events:?}");
        let by_method = events.iter().filter(|e| e["kind"] == "preedit" || e["kind"] == "text").count();
        assert!(by_method > KEYS.len() / 2, "{label}: the input method took no part: {events:?}");
    }
}

/// A syllable that is being composed when the person goes to another session belongs to the one it was typed for.
#[test]
fn a_composition_never_reaches_the_session_the_person_goes_to() {
    let folder = Folder::new();
    let host = host(&folder, Start { sessions: 2, history: 3, ..Start::default() });
    let (first, second) = (&host.sessions[0], &host.sessions[1]);
    let desk = Desk::beside(&host);
    desk.with_input_method();
    let window = desk.candidate(&[]);
    let show = |session: &str| {
        window.send(&format!("show {session}"));
        window.expect("state", Some("subscribed"));
        pause(150);
        window.focus();
        pause(150);
    };
    let keys = |words: &[&str]| window.display.keys(words, Duration::from_millis(60));
    show(first);
    wait_until(|| window.status()["view_resident"] == true);
    keys(&["shift+space"]);
    pause(150);
    keys(&["d", "k", "s", "s", "u", "d"]); // 안 is committed, 녕 is being composed
    pause(200);
    show(second);
    keys(&["g", "k", "Return"]); // 하
    wait_until(|| !echoes(&host.log, second).is_empty());
    show(first);
    keys(&["Return"]); // sends the draft that is there again
    wait_until(|| !echoes(&host.log, first).is_empty());
    assert_eq!((echoes(&host.log, first), echoes(&host.log, second)), (vec!["안녕".to_string()], vec!["하".to_string()]));
}
