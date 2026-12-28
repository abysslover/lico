//! Forms of source that are refused by their text. Each was written more than once before it was a rule. What a text cannot say is not refused: the helpers are the way.

use super::sources::{names, rust, text};
use lico_stage::repo;
use std::collections::BTreeMap;

type Sources = BTreeMap<String, String>;

fn sources(of: &[(&str, &str)]) -> Sources {
    of.iter().map(|(name, text)| (name.to_string(), text.to_string())).collect()
}

/// This file: the forms are in it, as texts to be refused.
const HERE: &str = "tests/stage/tests/all/tree/forms.rs";

/// `word` in `line` and not inside a longer name.
fn named(line: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(word).any(|(at, _)| !line[..at].ends_with(part) && !line[at + word.len()..].starts_with(part))
}

fn is_test(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap();
    path.starts_with("tests/") || path.contains("/tests/") || name.ends_with("tests.rs") || name.starts_with("tests_") || name.ends_with("_oracle.rs")
}

/// Where the tests at the end of a source begin.
fn own_tests(text: &str) -> Option<usize> {
    let mark = "#[cfg(test)]\n";
    text.match_indices(mark).map(|(at, _)| at).find(|at| {
        let next = text[at + mark.len()..].lines().next().unwrap_or("");
        let next = next.strip_prefix("pub(crate) ").or(next.strip_prefix("pub ")).unwrap_or(next);
        (*at == 0 || text[..*at].ends_with('\n')) && next.strip_prefix("mod ").and_then(|rest| rest.split_once(" {")).is_some_and(|(name, _)| !name.contains([' ', ';']))
    })
}

fn comment(line: &str) -> bool {
    line.trim_start().starts_with("//")
}

// ---- the place of a session tab ----
//
// A test presses a session tab at the place the kit reads from the settled window (`Window::tab`, `Window::tab_body`), never at one it worked out itself. The place changes when a tab is opened,
// closed or pinned, and the window learns of that by a list that comes when it comes: a place read before it is the place of another tab after it. One test of the commit gate pressed the tab of
// another session that way 8 times in 60 runs (2026-12-12).

/// ` + tab["close_rect"][0]`: with the left edge before it, the point between the two.
fn adds_the_close_button(rest: &str) -> bool {
    let other = rest.strip_prefix(" + ").and_then(|rest| rest.split_once("[\"close_rect\"][0]"));
    other.is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
}

fn pressed_by_hand(files: &Sources) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in files {
        for (n, line) in text.lines().enumerate() {
            if line.split("[\"rect\"][0]").skip(1).any(|rest| adds_the_close_button(&rest.replace(".as_f64()", "").replace(".unwrap()", ""))) {
                found.push(format!("{path}:{} works out the body of a tab by hand: use `tab_body`", n + 1));
            }
            let pressed = [".click(", ".clicks(", ".move(", ".drag("].iter().any(|press| line.split_once(press).is_some_and(|(_, rest)| rest.contains("[\"tabs\"][\"items\"]")));
            if pressed {
                found.push(format!("{path}:{} presses at a place it took from a list of tabs: use `tab` or `tab_body`", n + 1));
            }
        }
    }
    found
}

#[test]
fn no_test_works_out_the_place_of_a_session_tab() {
    let root = repo();
    let own = |name: &String| name.starts_with("tests/") && (name.ends_with(".rs") || name.ends_with(".py")) && ![HERE, "tests/stage/src/window.rs"].contains(&name.as_str()) && !name.ends_with("test_tab_press_rule.py");
    let files: Sources = names(&root).into_iter().filter(own).filter_map(|name| text(&root, &name).map(|text| (name, text))).collect();
    assert!(files.len() > 50, "the tests are read from the repository: {}", files.len());
    assert_eq!(pressed_by_hand(&files), [""; 0]);
}

#[test]
fn the_two_forms_of_a_place_worked_out_by_hand_are_named_and_the_functions_of_the_kit_pass() {
    let by_hand = "window.click(((tab[\"rect\"][0].as_f64() + tab[\"close_rect\"][0].as_f64()) / 2.0, 5.0));\n";
    let from_a_list = "let u = window.ui();\nwindow.click(centre(&u[\"tabs\"][\"items\"][0][\"rect\"]));\n";
    let fine = "window.click(window.tab_body(sid));\nwindow.click(centre(&window.tab(sid)[\"close_rect\"]));\nassert_eq!(window.ui()[\"tabs\"][\"items\"][0][\"session\"], sid);\n";
    let wanted = ["a.rs:1 works out the body of a tab by hand: use `tab_body`", "b.rs:2 presses at a place it took from a list of tabs: use `tab` or `tab_body`"];
    assert_eq!(pressed_by_hand(&sources(&[("a.rs", by_hand), ("b.rs", from_a_list), ("c.rs", fine)])), wanted);
}

// ---- an interrupted read of a socket ----
//
// A socket read with a time limit is not taken up again by the system when the process was stopped and went on, or the computer slept and woke: the read answers "interrupted", which says nothing
// of the other end. Read as any other error it was taken for a connection that ended, in four places that were found one after another. So in a source that names a socket every read is the subject
// of a `match` whose arms name `Interrupted`. The readers of the standard library that read again by themselves (`read_exact`, `read_to_end`, `read_line`) are not looked at, nor is test code.

/// Every read of a source that names a socket: its line, and what is wrong with it.
fn reads(text: &str) -> Vec<(usize, Option<&'static str>)> {
    let text = &text[..own_tests(text).unwrap_or(text.len())];
    if !named(text, "TcpStream") && !named(text, "UnixStream") {
        return Vec::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    let into_something = |line: &str| line.match_indices(".read(").any(|(at, call)| line[at + call.len()..].trim_start().starts_with(|c| c != ')'));
    let of = |n: usize| {
        let line = lines[n];
        let matched = line.trim_end().ends_with('{') && line.split_once(".read(").is_some_and(|(before, _)| named(before, "match"));
        let mut depth = 0;
        let mut block = lines[n..].iter().scan(false, |closed, line| {
            let last = std::mem::replace(closed, { depth += line.matches('{').count() as i64 - line.matches('}').count() as i64; depth <= 0 });
            (!last).then_some(*line)
        });
        if !matched {
            Some("reads a socket outside a `match`: an interrupted read is taken for whatever the other errors are taken for")
        } else if !block.any(|line| line.contains("Interrupted")) {
            Some("reads a socket in a `match` that does not name `Interrupted`: such a read says nothing of the other end, read again")
        } else {
            None
        }
    };
    (0..lines.len()).filter(|n| into_something(lines[*n]) && !comment(lines[*n])).map(|n| (n + 1, of(n))).collect()
}

fn unnamed_interruptions(files: &Sources) -> Vec<String> {
    files.iter().filter(|(path, _)| !is_test(path)).flat_map(|(path, text)| reads(text).into_iter().filter_map(move |(n, wrong)| wrong.map(|wrong| format!("{path}:{n} {wrong}")))).collect()
}

#[test]
fn every_read_of_a_socket_says_what_an_interrupted_read_is() {
    let files = rust(&repo());
    let product = files.iter().filter(|(path, _)| !is_test(path));
    let (count, looked_at) = product.fold((0, 0), |(count, found), (_, text)| (count + 1, found + reads(text).len()));
    assert!(count > 300 && looked_at >= 15, "the sources are read from the repository: {count} files, {looked_at} reads of a socket");
    let found = unnamed_interruptions(&files);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_two_forms_of_a_read_that_forgets_the_interruption_are_named() {
    let bare = "use std::net::TcpStream;\nfn f(mut s: TcpStream) {\n    let n = s.read(&mut buf).unwrap_or(0);\n}\n";
    let unnamed = "use std::os::unix::net::UnixStream;\nfn f(mut s: UnixStream) {\n    match s.read(&mut buf) {\n        Ok(0) | Err(_) => return,\n        Ok(n) => n,\n    };\n    // Interrupted\n}\n";
    let good = unnamed.replace("        Ok(0)", "        Err(e) if e.kind() == ErrorKind::Interrupted => {}\n        Ok(0)");
    let wanted = [
        "a.rs:3 reads a socket outside a `match`: an interrupted read is taken for whatever the other errors are taken for",
        "b.rs:3 reads a socket in a `match` that does not name `Interrupted`: such a read says nothing of the other end, read again",
    ];
    assert_eq!(unnamed_interruptions(&sources(&[("a.rs", bare), ("b.rs", unnamed), ("c.rs", &good), ("components/x/tests/contract.rs", bare), ("src/x_tests.rs", bare)])), wanted);
    assert_eq!(reads(&good), [(3, None)]);
    let not_looked_at = [
        bare.replace("TcpStream", "File"),
        "use std::net::TcpStream;\nlet g = lock.read();\n// s.read(&mut buf)\n".to_string(),
        "use std::net::TcpStream;\nfn f() {}\n\n#[cfg(test)]\nmod tests {\n    fn g(mut s: TcpStream) { s.read(&mut buf).unwrap(); }\n}\n".to_string(),
    ];
    assert!(not_looked_at.iter().all(|text| reads(text).is_empty()), "a file, a lock, a comment, the tests at the end of a source");
}

// ---- a program a test wrote itself ----
//
// The tests of one binary run in threads, and many start programs. A file the process writes is open for writing, for a moment, also in whatever another thread has just forked, and the system
// refuses to run a file that is open for writing anywhere: "Text file busy". The test then reads a stand-in that did not start as a computer that does not answer. Measured with 8 threads starting
// programs: about 240 of 2,000 programs written by the process itself could not be run at once, none of 2,000 written through a child. So a stand-in is written by `lico_testkit::stand_in` and a
// copy of a program is made by `lico_testkit::copied`. Refused in test code: a file made runnable within 8 lines after the same path was written, or after a line with the first line of a script; a
// file opened to be written with such a mode; a file copied by the process.

const NEAR: usize = 8;

/// The mode at the start of `text` (`0o755)`) lets the owner run the file.
fn runnable(text: &str) -> bool {
    let digits: Vec<char> = text.strip_prefix("0o").map(|rest| rest.chars().take_while(char::is_ascii_digit).collect()).unwrap_or_default();
    digits.len() >= 3 && digits[digits.len() - 3].to_digit(8).is_some_and(|owner| owner % 2 == 1) && text[2 + digits.len()..].starts_with(')')
}

/// The path that a line makes runnable.
fn made(line: &str) -> Option<&str> {
    let (path, mode) = line.split_once("set_permissions(")?.1.split_once("Permissions::from_mode(")?;
    let path = path.trim_end_matches("fs::").trim_end_matches("std::").trim_end().strip_suffix(',')?;
    runnable(mode).then(|| path.trim().trim_start_matches('&').trim_end_matches(".clone()"))
}

fn writes(line: &str, path: &str) -> bool {
    ["fs::write(", "File::create("].iter().filter_map(|call| line.split_once(call)).any(|(_, rest)| {
        rest.trim_start().trim_start_matches('&').strip_prefix(path).is_some_and(|end| [",", ")", ".clone()"].iter().any(|close| end.starts_with(close)))
    })
}

/// The lines of a source that are test code, with their numbers.
fn code_of_tests<'a>(path: &str, text: &'a str) -> Vec<(usize, &'a str)> {
    let whole = is_test(path) || ["test_support.rs", "testing.rs"].contains(&path.rsplit('/').next().unwrap());
    let from = if whole { Some(0) } else { own_tests(text) };
    from.map(|at| text.lines().enumerate().skip(text[..at].matches('\n').count()).map(|(n, line)| (n + 1, line)).collect()).unwrap_or_default()
}

fn programs_written_by_a_test(files: &Sources) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in files {
        let lines = code_of_tests(path, text);
        for (at, (n, line)) in lines.iter().enumerate().filter(|(_, (_, line))| !comment(line)) {
            if named(line, "fs::copy") && line.contains("fs::copy(") {
                found.push(format!("{path}:{n} copies a file itself: a copy of a program is a program, use lico_testkit::copied"));
            }
            if line.split_once("OpenOptions").is_some_and(|(_, rest)| rest.match_indices(".mode(").any(|(at, call)| runnable(&rest[at + call.len()..]))) {
                found.push(format!("{path}:{n} opens a file to write it as a program: use lico_testkit::stand_in"));
            }
            let Some(program) = made(line) else { continue };
            let near = &lines[at.saturating_sub(NEAR)..at];
            if near.iter().any(|(_, before)| writes(before, program) || (before.contains("\"#!/") && !named(before, "stand_in"))) {
                found.push(format!("{path}:{n} makes a file it wrote itself a program: use lico_testkit::stand_in"));
            }
        }
    }
    found
}

#[test]
fn no_test_writes_or_copies_a_program_itself() {
    let mut files = rust(&repo());
    files.remove(HERE);
    let with_tests = files.iter().filter(|(path, text)| !code_of_tests(path, text).is_empty()).count();
    let through_a_child: usize = files.values().map(|text| text.matches("lico_testkit::stand_in(").count() + text.matches("lico_testkit::copied(").count()).sum();
    assert!(with_tests > 300 && through_a_child >= 40, "the sources are read from the repository: {with_tests} with tests, {through_a_child} programs through a child");
    let found = programs_written_by_a_test(&files);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_forms_of_a_program_that_a_test_wrote_itself_are_named_and_the_helper_passes() {
    let itself = |path: &str, n: usize| vec![format!("{path}:{n} makes a file it wrote itself a program: use lico_testkit::stand_in")];
    let found = |path: &str, text: &str| programs_written_by_a_test(&sources(&[(path, text)]));
    let written = "fn f() {\n    std::fs::write(&p, \"#!/bin/sh\\nexit 0\\n\").unwrap();\n    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();\n}\n";
    let plain = written.replace("#!/bin/sh", "echo");
    let created = "fn f() {\n    let mut file = File::create(p.clone()).unwrap();\n    file.write_all(text).unwrap();\n    fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();\n}\n";
    let by_another = "fn f() {\n    dir.write(name, \"#!/bin/sh\\ntouch mark\\n\");\n    let program = dir.path().join(name);\n    std::fs::set_permissions(&program, Permissions::from_mode(0o500)).unwrap();\n}\n";
    let opened = "fn f() {\n    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o700).open(&bin).unwrap();\n}\n";
    let copied = "fn f() {\n    std::fs::copy(\"/usr/bin/true\", &path).unwrap();\n}\n";
    assert_eq!(found("a_tests.rs", written), itself("a_tests.rs", 3));
    assert_eq!(found("a_tests.rs", &plain), itself("a_tests.rs", 3), "what is written need not look like a script");
    assert_eq!(found("x/tests/contract.rs", created), itself("x/tests/contract.rs", 4));
    assert_eq!(found("b_tests.rs", by_another), itself("b_tests.rs", 4));
    assert_eq!(found("c_tests.rs", opened), ["c_tests.rs:2 opens a file to write it as a program: use lico_testkit::stand_in"]);
    assert_eq!(found("test_support.rs", copied), ["test_support.rs:2 copies a file itself: a copy of a program is a program, use lico_testkit::copied"]);
    assert_eq!(found("d.rs", &format!("{copied}\n#[cfg(test)]\nmod tests {{\n{written}}}\n")), itself("d.rs", 9), "the tests at the end of a source are test code, what is above them is not");
    assert!(found("e.rs", &[written, copied, opened].concat()).is_empty());

    let helper = "fn f() {\n    lico_testkit::stand_in(&p, \"#!/bin/sh\\nexit 0\\n\");\n    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();\n    lico_testkit::copied(&p, &q);\n}\n";
    let modes = "fn f() {\n    std::fs::create_dir_all(&at).unwrap();\n    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o700)).unwrap();\n    std::fs::write(&note, text).unwrap();\n    std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o640)).unwrap();\n    std::fs::write(&other, text).unwrap();\n    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o700)).unwrap();\n    // std::fs::copy(a, b)\n}\n";
    let far = written.replace("unwrap();\n    std::fs::set", &format!("unwrap();\n{}    std::fs::set", "    let _ = 1;\n".repeat(NEAR)));
    for (path, text) in [("f_tests.rs", helper), ("g_tests.rs", modes), ("h_tests.rs", &far)] {
        assert_eq!(found(path, text), [""; 0], "the helper, the mode of a folder or of a file that is only read, a write far above");
    }
}
