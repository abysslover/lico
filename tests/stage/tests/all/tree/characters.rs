//! No tracked text file holds a character that draws as nothing, or as something other than what it is: a control character (but tab, line feed and carriage return), a format character
//! (zero-width, bidirectional, word joiner, byte-order mark, tags), a line or paragraph separator, a space that is not the ASCII one, or a default-ignorable code point (variation
//! selectors, Hangul fillers). Such a character in a source reads as one thing and means another, and a reviewer does not see it. What needs one writes it as an escape.
//!
//! Nor does one hold the middle dot (U+00B7), written or spelled as an escape: the owner's rule of 2026-11-26 asks for a slash in its place, in every document and in all code. A file that has
//! to speak of the character names it. Neither rule has an exception.

use super::sources::{git, texts, write};
use lico_stage::{repo, Folder};

/// The format characters of Unicode 15.0.
const FORMAT: [(u32, u32); 21] = [
    (0xAD, 0xAD), (0x600, 0x605), (0x61C, 0x61C), (0x6DD, 0x6DD), (0x70F, 0x70F), (0x890, 0x891), (0x8E2, 0x8E2), (0x180E, 0x180E), (0x200B, 0x200F), (0x202A, 0x202E), (0x2060, 0x2064),
    (0x2066, 0x206F), (0xFEFF, 0xFEFF), (0xFFF9, 0xFFFB), (0x110BD, 0x110BD), (0x110CD, 0x110CD), (0x13430, 0x1343F), (0x1BCA0, 0x1BCA3), (0x1D173, 0x1D17A), (0xE0001, 0xE0001), (0xE0020, 0xE007F),
];
const SPACE: [(u32, u32); 6] = [(0xA0, 0xA0), (0x1680, 0x1680), (0x2000, 0x200A), (0x202F, 0x202F), (0x205F, 0x205F), (0x3000, 0x3000)];
/// What is drawn as nothing and is of another kind.
const IGNORABLE: [(u32, u32); 11] = [
    (0x34F, 0x34F), (0x115F, 0x1160), (0x17B4, 0x17B5), (0x180B, 0x180F), (0x2065, 0x2065), (0x3164, 0x3164), (0xFE00, 0xFE0F), (0xFFA0, 0xFFA0), (0xFFF0, 0xFFF8), (0x1D173, 0x1D17A),
    (0xE0000, 0xE0FFF),
];

/// Why this character is refused.
fn reason(c: char) -> Option<&'static str> {
    let within = |ranges: &[(u32, u32)]| ranges.iter().any(|(low, high)| (*low..=*high).contains(&(c as u32)));
    match c {
        '\t' | '\r' | '\n' | ' '..='~' | '\u{ac00}'..='\u{d7a3}' => None,
        _ if c.is_control() => Some("Cc"),
        _ if within(&FORMAT) => Some("Cf"),
        '\u{2028}' => Some("Zl"),
        '\u{2029}' => Some("Zp"),
        _ if within(&SPACE) => Some("Zs"),
        _ if within(&IGNORABLE) => Some("default-ignorable"),
        _ => None,
    }
}

fn hidden_in(texts: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in texts {
        let mut line = 1;
        for c in text.chars() {
            if let Some(why) = reason(c) {
                found.push(format!("{path}:{line}: U+{:04X} ({why})", c as u32));
            }
            line += usize::from(c == '\n');
        }
    }
    found
}

/// The two digits and the name of the middle dot, in pieces: this file is looked at too.
const DIGITS: &str = concat!("b", "7");
const NAME: &str = concat!("mid", "dot");

/// The escape of the middle dot that `text` begins with.
fn spelled(text: &str) -> Option<&str> {
    let low = text.get(..text.len().min(24)).unwrap_or(text).to_ascii_lowercase();
    let end = |rest: &str, close: &str| rest.trim_start_matches('0').strip_prefix(DIGITS).filter(|rest| rest.starts_with(close)).map(|rest| low.len() - rest.len() + close.len());
    let braced = || low.strip_prefix("\\u{").and_then(|rest| end(rest, "}"));
    let short = || low.starts_with(&format!("\\u00{DIGITS}")).then_some(6);
    let long = || text.starts_with("\\U").then(|| low.starts_with(&format!("\\u000000{DIGITS}"))).filter(|is| *is).map(|_| 10);
    let named = || low.starts_with(&format!("&{NAME};")).then_some(NAME.len() + 2);
    let numbered = || low.strip_prefix("&#18").is_some_and(|rest| rest.starts_with("3;")).then_some(6);
    let hexed = || low.strip_prefix("&#x").and_then(|rest| end(rest, ";"));
    braced().or_else(short).or_else(long).or_else(named).or_else(numbered).or_else(hexed).map(|length| &text[..length])
}

fn middle_dots_in(texts: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in texts {
        for (n, line) in text.split('\n').enumerate() {
            found.extend(line.chars().filter(|c| *c as u32 == 0xB7).map(|_| format!("{path}:{}: U+00B7", n + 1)));
            found.extend(line.match_indices(['\\', '&']).filter_map(|(at, _)| spelled(&line[at..])).map(|escape| format!("{path}:{}: U+00B7 spelled {escape}", n + 1)));
        }
    }
    found
}

#[test]
fn no_source_file_holds_a_character_that_is_not_seen_or_a_middle_dot() {
    let texts = texts(&repo());
    assert!(texts.len() > 1000, "the files are read from the repository: {}", texts.len());
    let found = [hidden_in(&texts), middle_dots_in(&texts)].concat();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// How many characters are refused for each reason: the tables above cannot lose or gain one unseen.
#[test]
fn the_characters_that_are_refused_are_those_of_unicode_15() {
    let count = |why: &str| (0..=0x10FFFF).filter_map(char::from_u32).filter(|c| reason(*c) == Some(why)).count();
    assert_eq!(["Cc", "Cf", "Zl", "Zp", "Zs", "default-ignorable"].map(count), [62, 170, 1, 1, 16, 4036]);
}

#[test]
fn a_hidden_character_is_named_with_its_file_and_line_in_any_kind_of_file_and_escapes_and_usual_text_are_left_alone() {
    let folder = Folder::new();
    let root = folder.path();
    write(root, &[
        ("tests/a.txt", "x = 1\nname = 'a\u{200b}b'\n"),
        ("table.json", "{\"k\": \"\u{202e}\"}\n"),
        ("gui.rs", "fn f() {}\nfn g() {}\nlet s = \"\u{2028}\";\n"),
        ("note.md", "a\u{3000}b and a tab\there, a bell \u{7}\n"),
        ("escaped.rs", "'\\u{202e}'\n\u{d55c}\u{ae00} text, an en dash \u{2013} and quotes \u{201c}\u{201d}\n"),
        ("private/mine.txt", "\u{200b}\n"),
        ("build/x.txt", "\u{200b}\n"),
        ("build-release.sh", "#!/bin/sh\n\u{200b}echo built\n"),
        ("image.bin", "\0\u{200b}"),
    ]);
    std::fs::write(root.join("latin.txt"), b"\xff\xfe broken").unwrap();
    let wanted = ["build-release.sh:2: U+200B (Cf)", "gui.rs:3: U+2028 (Zl)", "note.md:1: U+3000 (Zs)", "note.md:1: U+0007 (Cc)", "table.json:1: U+202E (Cf)", "tests/a.txt:2: U+200B (Cf)"];
    assert_eq!(hidden_in(&texts(root)), wanted);
}

#[test]
fn a_middle_dot_is_named_as_it_is_written_and_a_slash_its_name_and_other_dots_are_left_alone() {
    let folder = Folder::new();
    let root = folder.path();
    let (dot, short, long, old) = (char::from(0xB7), format!("\\u{{{DIGITS}}}"), format!("\\u{{00{}}}", DIGITS.to_uppercase()), format!("\\u00{DIGITS}"));
    let (wide, number, hexed) = (format!("\\U000000{DIGITS}"), format!("&#18{};", 3), format!("&#x0{DIGITS};"));
    write(root, &[
        ("a.rs", &format!("let a = \"C{dot}name\";\nlet b = \"a {short} b {long} c\";\n")),
        ("b.txt", &format!("\"B{old}\" and {wide}\n")),
        ("page.html", &format!("<p>a &{NAME}; b {number} {hexed}</p>\n")),
        ("fine.md", "B/name, a / b / c, U+00B7 by its name, a bullet \u{2022}, a full stop. \\u{25b7} and \\u{1b7}\n"),
        ("private/mine.txt", &format!("{dot}\n")),
        ("image.bin", &format!("\0{dot}")),
    ]);
    let said = |path: &str, line: usize, escape: &str| format!("{path}:{line}: U+00B7 spelled {escape}");
    let named = format!("&{NAME};");
    let wanted = [
        "a.rs:1: U+00B7".to_string(), said("a.rs", 2, &short), said("a.rs", 2, &long), said("b.txt", 1, &old), said("b.txt", 1, &wide),
        said("page.html", 1, &named), said("page.html", 1, &number), said("page.html", 1, &hexed),
    ];
    assert_eq!(middle_dots_in(&texts(root)), wanted);
}

#[test]
fn a_tracked_file_is_looked_at_as_it_is_now_and_one_that_is_gone_is_not() {
    let folder = Folder::new();
    let root = folder.path();
    write(root, &[("committed.txt", "a\u{200b}b\n"), ("dot.txt", "ok\n"), ("space.txt", "ok\n"), ("gone.txt", "ok\n")]);
    git(root, &["init", "-q"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "first"]);
    write(root, &[("dot.txt", &format!("a{}b\n", char::from(0xB7))), ("space.txt", "x\u{200b}y\n"), ("new.txt", "\u{200b} nobody tracks this\n")]);
    std::fs::remove_file(root.join("gone.txt")).unwrap();
    assert_eq!(hidden_in(&texts(root)), ["committed.txt:1: U+200B (Cf)", "space.txt:1: U+200B (Cf)"]);
    assert_eq!(middle_dots_in(&texts(root)), ["dot.txt:1: U+00B7"]);
    write(root, &[("committed.txt", "ab\n")]);
    git(root, &["checkout", "--", "dot.txt", "space.txt", "gone.txt"]);
    assert!(hidden_in(&texts(root)).is_empty() && middle_dots_in(&texts(root)).is_empty());
}
