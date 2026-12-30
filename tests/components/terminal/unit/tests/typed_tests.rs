//! Words that a program sends to a terminal (M31-P13): to an agent as a paste with the Enter behind it once the text stands in its box, to everything else as they are.

use super::*;
use crate::typed::for_agent;
use lico_vt::Modes;

/// The modes after a program wrote `bytes`.
fn after(bytes: &[u8]) -> Modes {
    let mut term = lico_vt::Term::with_scrollback(80, 24, 0);
    term.feed(bytes);
    term.modes()
}

fn asked() -> Modes {
    after(b"\x1b[?2004h")
}

#[test]
fn a_text_for_an_agent_is_a_paste_and_its_last_line_break_is_the_enter() {
    for (text, paste, enter) in [("go on\r", "go on", true), ("go on\n", "go on", true), ("go on", "go on", false), ("one\ntwo\r\n", "one\ntwo", true), ("/status\r", "/status", true)] {
        let typed = for_agent(text, &asked()).unwrap();
        assert_eq!((typed.paste, typed.enter), (format!("\x1b[200~{paste}\x1b[201~").into_bytes(), enter), "{text:?}");
    }
    for text in ["\r", "y", "2\r", "\x1b[A", "\x03", "\x1b[200~kept as it is\x1b[201~", ""] {
        assert!(for_agent(text, &asked()).is_none(), "{text:?} is keys, not words");
    }
    assert!(for_agent("go on\r", &after(b"")).is_none(), "the program does not know the brackets");
}

#[test]
fn a_text_stands_in_the_box_when_its_end_is_on_the_screen_however_the_lines_break_or_a_long_one_is_named() {
    let typed = for_agent("please read the report again, then go on\r", &asked()).unwrap();
    assert!(typed.stands("› please read the report again, th\n  en go on\n\n  gpt"));
    assert!(typed.stands("› [Pasted Content 3120 chars]") && typed.stands("❯ [Pasted text #1 +40 lines]"));
    assert!(!typed.stands("Do you want to proceed?\n❯ 1. Yes\n  2. No"), "a question takes no text");
    assert!(for_agent("보고서를 다시 읽고 계속해 주세요\r", &asked()).unwrap().stands("❯ 보고서를 다시 읽고 계속해\n  주세요"));
}

/// A terminal whose program is a script called `codex` that asks for the brackets and then does `body`.
fn codex(rig: &Rig, body: &str) -> String {
    let path = rig.dir.join("codex");
    lico_testkit::stand_in(&path, &format!("#!/bin/sh\nstty -icanon -echo -icrnl\nprintf '\\033[?2004hready\\n'\n{body}\n"));
    let opened = rig.call(json!({"op": "terminal.open", "cwd": rig.dir.to_string_lossy(), "shell": path.to_string_lossy()})).unwrap();
    let tab = opened["tab"].as_str().unwrap().to_string();
    rig.shows(&tab, "ready");
    tab
}

#[test]
fn an_agent_gets_the_text_in_brackets_and_then_an_enter_and_bytes_go_as_they_are() {
    let rig = Rig::new();
    let tab = codex(&rig, "cat -v");
    assert_eq!(rig.call(json!({"op": "terminal.input", "tab": tab, "text": "go on\r"})).unwrap()["written"], json!(6));
    rig.shows(&tab, "^[[200~go on^[[201~^M");
    rig.call(json!({"op": "terminal.input", "tab": tab, "data": lico_util::base64::base64_encode(b"by hand\r")})).unwrap();
    rig.shows(&tab, "^Mby hand^M");
}

#[test]
fn a_program_that_does_not_show_the_text_gets_no_enter_and_the_caller_is_told() {
    let rig = Rig::with_watchdog(40);
    let tab = codex(&rig, "head -c 17 > got\nprintf 'Proceed?\\n'\nhead -c 1 | cat -v");
    assert_eq!(rig.call(json!({"op": "terminal.input", "tab": tab, "text": "go on\r"})), Err("not_taken"));
    let shown = rig.shows(&tab, "Proceed?");
    assert!(!screen(&shown).contains("^M"), "the question was not answered: {}", screen(&shown));
    assert_eq!(std::fs::read(rig.dir.join("got")).unwrap(), b"\x1b[200~go on\x1b[201~");
}
