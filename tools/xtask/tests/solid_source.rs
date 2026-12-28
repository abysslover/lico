//! What the measure of solid files reads of a source (`src/solid_surface.rs`, `src/solid_changes.rs`) and what it keeps of what it found (`src/solid_kept.rs`).

mod solid_tree;

use lico_xtask::solid_changes::{changes, names};
use lico_xtask::solid_kept::{read, short, write, End, Ended, Made};
use lico_xtask::solid_surface::{blanked, parts, push_test_lines, values};
use solid_tree::{scratch, KEEP_TEXT};
use std::collections::BTreeMap;
use std::fs;

#[test]
fn what_a_source_promises_its_bodies_and_its_tests_are_told_apart() {
    let text = r##"use std::fmt; // a comment with a brace {
pub struct S<'a> { name: &'a str, open: char, call: fn(u32) -> u32 }
/* a block { comment /* nested } */ still */
pub const OPEN: char = '{';
pub trait T {
    fn told(&self) -> String;
    fn said(&self) -> String {
        let brace = "} not the end {";
        format!(r#"raw " }} "#)
    }
}
impl S<'_> {
    pub fn one_line(&self) -> usize { self.name.len() }
    pub fn long(
        &self,
        more: usize,
    ) -> usize {
        self.name.len() + more
    }
}
impl Made for fn() -> u8 {
    const SIZE: usize = 1;
}
#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_holds() { assert_eq!(1 + 1, 2); }
}
#[test]
fn alone() {
    assert!(true);
}
"##;
    let got = parts(text).unwrap();
    assert_eq!(got.bodies, ["let brace = \"} not the end {\";", "format!(r#\"raw \" }} \"#)", "}", "self.name.len() + more", "}"]);
    assert_eq!(
        got.tests,
        ["#[cfg(test)]", "use std::collections::HashMap;", "#[cfg(test)]", "mod tests {", "use super::*;", "#[test]", "fn it_holds() { assert_eq!(1 + 1, 2); }", "}", "#[test]", "fn alone() {", "assert!(true);", "}"]
    );
    // the type of a function pointer opens no body: what stands in that `impl` is promised
    assert_eq!(
        got.promise,
        [
            "use std::fmt;", "pub struct S<'a> { name: &'a str, open: char, call: fn(u32) -> u32 }", "pub const OPEN: char = '{';", "pub trait T {", "fn told(&self) -> String;", "fn said(&self) -> String {", "}",
            "impl S<'_> {", "pub fn one_line(&self) -> usize { self.name.len() }", "pub fn long(", "&self,", "more: usize,", ") -> usize {", "}", "impl Made for fn() -> u8 {", "const SIZE: usize = 1;", "}",
        ]
    );
    assert!(parts("#![cfg(test)]\nfn helper() -> bool { true }\n").unwrap().promise.is_empty());
    assert!(parts("fn open() {\n").is_err(), "a source whose braces do not balance was read");
}

#[test]
fn the_texts_the_characters_and_the_numbers_of_the_bodies_are_counted_and_no_other() {
    let text = r##"pub const CAP: usize = 40;
pub fn said(n: usize, pair: (u8, u8)) -> String { format!("one line {n} 7") }
pub fn long(n: usize, pair: (u8, u8)) -> String {
    // a comment with "a text", 'c' and 99
    let wide = n + 12 + 0x1F + 1_000u64 as usize + pair.0 as usize; // 13
    for _ in 0..5 {}
    let half = 1.5e3 * 2.0;
    let gap = " ";
    let raw = r#"raw "text" 3"#;
    let two = "first
        second";
    let c = ('x', '\n', b'y');
    format!("{wide} {gap}{raw}{two} {half} {c:?} v2")
}
#[cfg(test)]
mod tests {
    #[test]
    fn it() { assert_eq!(super::long(1, (2, 3)).len(), 77, "seventy-seven"); }
}
"##;
    let got = values(text).unwrap();
    // no number of a promise, a comment, a text, a field of a pair or a name
    let numbers: BTreeMap<&str, u64> = got.iter().filter(|(k, _)| k.starts_with(|c: char| c.is_ascii_digit())).map(|(k, n)| (k.as_str(), *n)).collect();
    assert_eq!(numbers, BTreeMap::from([("12", 1), ("0x1F", 1), ("1_000u64", 1), ("0", 1), ("5", 1), ("1.5e3", 1), ("2.0", 1)]));
    let texts: Vec<&String> = got.keys().filter(|k| k.starts_with(['r', '"'])).collect();
    assert_eq!(texts, ["\" \"", "\"first\n        second\"", "\"{wide} {gap}{raw}{two} {half} {c:?} v2\"", "r#\"raw \"text\" 3\"#"]);
    assert_eq!(got.keys().filter(|k| k.starts_with('\'')).collect::<Vec<_>>(), ["'\\n'", "'x'", "'y'"]);
    assert_eq!(got.values().sum::<u64>(), 7 + 4 + 3);
    for (old, new) in [("\" \"", "\"  \""), ("0..5", "0..6"), ("'x'", "'z'"), ("second", "third"), ("2.0", "2.5"), ("0x1F", "0x2F"), ("{half}", "{half:.1}")] {
        assert_ne!(values(&text.replace(old, new)).unwrap(), got, "{old} {new}");
    }
    for (old, new) in [("= 40;", "= 41;"), ("and 99", "and 98"), ("pair.0", "pair.1"), ("3)).len(), 77", "4)).len(), 78"), ("let gap", "let gaps"), ("one line {n} 7", "one line {n} 8")] {
        assert_eq!(values(&text.replace(old, new)).unwrap(), got, "{old} {new}");
    }
}

#[test]
fn the_small_changes_leave_tests_comments_strings_and_declarations_alone() {
    let found = changes(KEEP_TEXT).unwrap();
    let got: Vec<_> = found.iter().map(|c| (c.line, c.kind, c.old.as_str(), c.new)).collect();
    assert_eq!(got, [(8, "gt", " > ", " <= "), (8, "plus", " + ", " - "), (9, "false", "false", "true"), (11, "plus_eq", " += ", " -= "), (12, "true", "true", "false")]);
    assert_eq!(found[0].column, 28);
    assert_eq!(found[0].made_in(KEEP_TEXT), KEEP_TEXT.replace(" > CAP", " <= CAP"), "nothing else of the source changes");
    let quiet = "const A: bool = true;\nfn f() -> bool {\n    let said = \"a == b && true\"; // x != y\n    assert!(1 == 1);\n    said.len() == 0\n}\n#[cfg(test)]\nmod tests {\n    fn helper() -> bool { 1 == 2 }\n}\n";
    assert_eq!(changes(quiet).unwrap().iter().map(|c| (c.line, c.kind)).collect::<Vec<_>>(), [(5, "eq")]);
}

/// Each kind of change once, where it stands and where only something like it does.
#[test]
fn every_kind_of_change_is_found_as_a_word_of_its_own_and_once_a_line() {
    for (line, kinds) in [
        ("a == b && c != d", vec![("eq", "a != b && c != d"), ("ne", "a == b && c == d"), ("and", "a == b || c != d")]),
        ("a <= b || c >= d", vec![("le", "a > b || c >= d"), ("ge", "a <= b || c < d"), ("or", "a <= b && c >= d")]),
        ("a < b - c", vec![("lt", "a >= b - c"), ("minus", "a < b + c")]),
        ("a -= 1", vec![("minus_eq", "a += 1")]),
        ("if !a.is_empty() { return; }", vec![("not", "if a.is_empty() { return; }"), ("empty", "if !a.len() > 0 { return; }"), ("return", "if !a.is_empty() { {} }")]),
        ("a.is_some(b.is_none(), c.is_ok(), d.is_err())", vec![("none", "a.is_some(b.is_some(), c.is_ok(), d.is_err())"), ("ok", "a.is_some(b.is_none(), c.is_err(), d.is_err())"), ("err", "a.is_some(b.is_none(), c.is_ok(), d.is_ok())")]),
        ("a.is_some()", vec![("some", "a.is_none()")]),
        ("true_a(false, is_true, true); continue; break;", vec![("true", "true_a(false, is_true, false); continue; break;"), ("false", "true_a(true, is_true, true); continue; break;"), ("continue", "true_a(false, is_true, true); break; break;"), ("break", "true_a(false, is_true, true); continue; continue;")]),
        ("Vec<u8>; a+b; my_return; elif !a; 1 -2", vec![]),
    ] {
        let source = format!("fn f() {{\n    {line}\n}}\n");
        let mut got: Vec<_> = changes(&source).unwrap().iter().map(|c| (c.kind, c.made_in(&source))).collect();
        let mut wanted: Vec<_> = kinds.iter().map(|(kind, line)| (*kind, format!("fn f() {{\n    {line}\n}}\n"))).collect();
        got.sort();
        wanted.sort();
        assert_eq!(got, wanted, "{line}");
    }
    for told in ["fn f(a: [u8; 1 + 2]);", "#[cfg(a == b)]", "use a; // true", "pub(crate) const A: bool = 1 == 2;", "static B: bool = true;", "debug_assert!(a == b);", "pub static C: u8 = 1 + 2;"] {
        assert!(changes(&format!("{told}\n")).unwrap().is_empty(), "{told}");
    }
}

/// What the measure reads of a source: its comments blanked, its texts and characters too unless they are asked for, every character at its place. The lexer takes the
/// plain runs of a source at once, so each form that ends such a run is stated here: a comment, a text that begins with a letter or a mark, a character, and what only
/// looks like one.
#[test]
fn the_lexer_blanks_comments_and_texts_and_keeps_the_place_of_every_character() {
    for (text, bare, kept) in [
        ("a // b\"x\" 'c'\nd", "a            \nd", "a            \nd"),                         // a comment to the end of its line, whatever stands in it
        ("a /* b /* c */ \"d\" */ e", "a                     e", "a                     e"),        // a comment inside a comment
        ("let s = \"a // b\"; t", "let s = \"      \"; t", "let s = \"a // b\"; t"),               // a text keeps its two ends
        ("r#\"a \"b\" // c\"# + 1", "\"             \" + 1", "r#\"a \"b\" // c\"# + 1"),           // a raw text ends at its own end only
        ("m('a', '\\n', b'x') + &'a str", "m(   ,     , b   ) + &'a str", "m('a', '\\n', b'x') + &'a str"), // characters; a lifetime is not one
        ("bar\"x\"", "bar\" \"", "bar\"x\""),                                                       // the last letter of a name begins no text
        ("b\"x\\\"y\" r\"z\\\" #", "\"     \" \"   \" #", "b\"x\\\"y\" r\"z\\\" #"),               // an escaped end; a raw text has no escape
        ("a // c\n/* x /* y */ z */ let s = \"q // r\"; let ch = 'a'; r#\"b \"c\"\"#\n", "a     \n                  let s = \"      \"; let ch =    ; \"        \"\n", "a     \n                  let s = \"q // r\"; let ch = 'a'; r#\"b \"c\"\"#\n"),
    ] {
        assert_eq!(blanked(text, false), bare, "{text}");
        assert_eq!(blanked(text, true), kept, "{text}");
        assert_eq!(bare.len(), text.len());
    }
}

#[test]
fn a_source_without_tests_adds_no_line_to_the_tests_of_its_component_even_when_it_cannot_be_read() {
    let of = |path: &str, text: &str| { let mut lines = Vec::new(); push_test_lines(path, text, false, &mut lines); lines };
    assert!(of("components/a/src/plain.rs", "pub fn f() -> u32 { 1 }\n").is_empty());
    assert!(of("components/a/src/plain.rs", "pub fn f() {\n").is_empty(), "no word of a test stands in it");
    assert_eq!(of("components/a/src/with.rs", "#[test]\nfn t()  {\n}\n"), ["components/a/src/with.rs: #[test]", "components/a/src/with.rs: fn t() {", "components/a/src/with.rs: }"]);
    assert_eq!(of("components/a/src/with.rs", "#[test]\nfn t() {\n"), [format!("components/a/src/with.rs: {}", lico_xtask::sha256::hex(b"#[test]\nfn t() {\n"))], "what cannot be read counts as a whole");
    assert_eq!(of("components/a/src/a_tests.rs", "fn t() { // why\n"), ["components/a/src/a_tests.rs: fn t() {"], "a file of tests counts whole, without its comments");
}

fn named(text: &str) -> BTreeMap<(usize, &'static str), String> {
    let found = changes(text).unwrap();
    let names = names(text, &found).unwrap();
    found.iter().map(|c| (c.line, c.kind)).zip(names).collect()
}

#[test]
fn what_a_measure_found_is_named_by_the_function_it_stands_in() {
    let text = "pub fn larger(a: i32, b: i32) -> bool {\n    a > b\n}\n\npub fn both(a: bool, b: bool) -> bool {\n    a && b\n}\n\npub fn one(a: i32) -> bool { a == 1 }\n\nimpl A {\n    fn is(&self) -> bool {\n        self.0 > 1\n    }\n}\n\nimpl B {\n    fn is(&self) -> bool {\n        self.0 > 1\n    }\n}\n";
    let was = named(text);
    assert_eq!(was.keys().copied().collect::<Vec<_>>(), [(2, "gt"), (6, "and"), (9, "eq"), (13, "gt"), (19, "gt")]);
    assert_eq!(was.values().collect::<std::collections::BTreeSet<_>>().len(), 5, "the same function under two heads is two places");
    let now = named(&text.replace("    a > b\n", "    let more = a;\n    more > b\n"));
    assert_ne!(now[&(3, "gt")], was[&(2, "gt")], "a function that changed has no change that was measured");
    for (after, before) in [((7, "and"), (6, "and")), ((10, "eq"), (9, "eq")), ((14, "gt"), (13, "gt")), ((20, "gt"), (19, "gt"))] {
        assert_eq!(now[&after], was[&before], "the functions below it moved by a line and are what they were");
    }
    assert_ne!(named(&text.replace("    a && b\n", "    a && b // both\n"))[&(6, "and")], was[&(6, "and")], "to the character: a comment inside a function makes it another text");
    assert_ne!(named(&text.replace("pub fn one(a: i32) -> bool { a == 1 }\n\n", ""))[&(11, "gt")], was[&(13, "gt")], "a line of the promise taken away before it: another place");
    let longer = "pub fn first(a: i32, b: i32) -> bool {\n    if a > b {\n        return true;\n    }\n    false\n}\n";
    assert_ne!(named(longer)[&(2, "gt")], named(&longer.replace("    false\n", "    a == 0\n"))[&(2, "gt")], "another line of its function changed, below it: the change is of another function now");
    // the names are those the records under the build root were always written with
    assert_eq!(named("fn f() {\n    let é = \"\\\"\u{1F600}\t\"; a == 1\n}\n")[&(2, "eq")], "7cc71131aaaa366576a65fdac11e265a");
}

#[test]
fn what_a_measure_found_is_taken_again_only_while_it_still_holds() {
    let (work, file) = (scratch("solid_kept"), "components/tiny/src/lib.rs");
    let tests = short(&["t.rs: fn a() {", "t.rs: assert!(larger(2, 1));", "t.rs: }"]);
    let found: BTreeMap<String, Ended> = [("n1", End::Noticed, vec![]), ("n2", End::NoEnd, vec!["tests::halves".to_string()]), ("n3", End::NoBuild, vec![])].map(|(name, end, left)| (name.to_string(), (end, left))).into();
    let mut all = found.clone();
    all.insert("n4".into(), (End::Survived, vec![]));
    all.insert("n5".into(), (End::Unknown, vec![]));
    let made = Made { promise: "promise", tests: &tests, tool: "tool" };
    write(&work, file, made, &all).unwrap();
    let nothing = BTreeMap::new();
    assert_eq!(read(&work, file, made), found, "what was noticed and what did not build is kept; a change that went unnoticed never is");
    let with = |tests: &[&[String]]| read(&work, file, Made { tests: &tests.concat(), ..made });
    assert_eq!(with(&[&tests, &short(&["t.rs: fn added() {}"])]), found, "tests were added: every test that noticed is still there");
    assert_eq!(with(&[&tests[..2]]), nothing, "a line of the tests taken away");
    assert_eq!(with(&[&tests[..1], &short(&["t.rs: assert!(true);"]), &tests[2..]]), nothing, "a line of the tests changed");
    write(&work, "components/tiny/src/twice.rs", Made { tests: &[&tests[..], &tests[2..]].concat(), ..made }, &all).unwrap();
    assert_eq!(read(&work, "components/tiny/src/twice.rs", made), nothing, "a line that stood there twice and stands there once was taken away");
    assert_eq!(read(&work, file, Made { promise: "another", ..made }), nothing);
    assert_eq!(read(&work, file, Made { tool: "another", ..made }), nothing);
    assert_eq!(read(&work, "components/tiny/src/other.rs", made), nothing);

    let kept = fs::read_dir(work.join("kept")).unwrap().flatten().map(|e| e.path()).find(|p| fs::read_to_string(p).unwrap().contains(file)).unwrap();
    let mut by_hand: serde_json::Value = serde_json::from_slice(&fs::read(&kept).unwrap()).unwrap();
    assert!(by_hand["ended"].get("n4").is_none() && by_hand["ended"].get("n5").is_none());
    by_hand["ended"]["n6"] = serde_json::json!(["survived", []]);
    fs::write(&kept, by_hand.to_string()).unwrap();
    assert_eq!(read(&work, file, made), found, "a line that says a change went unnoticed is not read as one that was noticed");
    let but = |name: &str, value: serde_json::Value| { let mut other = by_hand.clone(); other[name] = value; other.to_string() };
    for broken in ["{".to_string(), "[]".into(), "{\"format\": 1}".into(), but("ended", serde_json::json!({"n1": "noticed"})), but("tests", serde_json::json!([["a"]])), but("format", 2.into()), but("file", "another".into())] {
        fs::write(&kept, &broken).unwrap();
        assert_eq!(read(&work, file, made), nothing, "a file that cannot be read says nothing, and every change runs: {broken}");
    }
}
