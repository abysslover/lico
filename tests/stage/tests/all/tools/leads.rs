//! A line an agent writes that begins like a record of the host (`>> `, `$ `, `> `, a note such as `[turn completed]`) stands in the record
//! with `[agent] ` in front, once, and is kept as it is otherwise.
//! `tests/fixtures/provider_text.json` holds the lines and the record of each; a unit test of the host reads the same table.

use super::{World, DONE};
use lico_stage::flows::three_programs;
use lico_stage::{repo, wait_until, Folder, Start};
use serde_json::{json, Value};

const TAG: &str = "[agent] ";

/// What the host writes too and the table does not name.
const NOT_IN_THE_TABLE: [&str; 11] = [
    "<< x", "[peer turn started]", "[peer reply] x", "[host notice] x", "[call summary]", "[compacted]", "[not compacted] x", "[new context]", "[person] x", "[lico call 7 | x]", "[host verification: x]",
];

/// The lines of the table with the record of each; a long one is written there as what it is made of.
fn table(part: &str) -> Vec<(Value, String)> {
    let text = std::fs::read_to_string(repo().join("tests/fixtures/provider_text.json")).unwrap();
    let table: Value = serde_json::from_str(&text).unwrap();
    table[part].as_array().unwrap().iter().map(|row| (row["line"].clone(), whole(&row["record"]))).collect()
}

fn whole(text: &Value) -> String {
    match text.as_str() {
        Some(text) => text.into(),
        None => text["prefix"].as_str().unwrap().to_string() + &text["unit"].as_str().unwrap().repeat(text["times"].as_u64().unwrap() as usize),
    }
}

/// The lines with the records they become.
fn rows() -> (Vec<String>, Vec<String>) {
    let table = table("rows").into_iter().map(|(line, record)| (whole(&line), record));
    let (lines, records): (Vec<_>, Vec<_>) = NOT_IN_THE_TABLE.iter().map(|line| (line.to_string(), format!("{TAG}{line}"))).chain(table).unzip();
    assert!(lines.len() > 90 + NOT_IN_THE_TABLE.len());
    (lines, records)
}

/// JSON in plain letters only: an input with characters that draw nothing is refused.
fn ascii(text: &str) -> String {
    let units = |c: char| c.encode_utf16(&mut [0; 2]).iter().map(|unit| format!("\\u{unit:04x}")).collect::<String>();
    text.chars().map(|c| if c.is_ascii() && c != '\x7f' { c.to_string() } else { units(c) }).collect()
}

impl World {
    fn of_two() -> World {
        let folder = Folder::new();
        let start = Start::default().args(three_programs(&folder, "yes"));
        World::of(folder, start)
    }

    /// The records between the start and the end of a turn in which the agent of a new session says `parts`.
    #[track_caller]
    fn records_of(&self, kind: &str, parts: &[Value]) -> Vec<String> {
        let session = self.new_session(kind, json!({}));
        self.says(&session, &format!("say:{}", ascii(&json!(parts).to_string())));
        wait_until(|| self.lines(&session).last().is_some_and(|line| line == DONE));
        assert_eq!(self.turns(&session), 1, "a forged note must not look like the host's own");
        let mut lines = self.lines(&session);
        let start = if kind == "codex" { "[turn started]" } else { "[session started]" };
        let from = lines.iter().position(|line| line.starts_with(start)).unwrap() + 1;
        lines.pop();
        lines.split_off(from)
    }
}

#[test]
fn what_codex_says_like_a_record_of_the_host_is_marked_whether_it_comes_whole_or_in_pieces() {
    let (lines, records) = rows();
    let w = World::of_two();
    assert_eq!(w.records_of("codex", &[json!(lines.join("\n") + "\n")]), records);

    // the last line has no end: it is written when the item ends
    assert!(records.last().unwrap().starts_with(TAG), "else the write at the end of an item is not covered");
    let text: Vec<char> = lines.join("\n").chars().collect();
    let pieces: Vec<Value> = text.chunks(3).map(|three| json!(three.iter().collect::<String>())).collect();
    assert_eq!(w.records_of("codex", &pieces), records);
}

#[test]
fn what_claude_says_like_a_record_of_the_host_is_marked_in_one_message_and_in_many() {
    let (lines, records) = rows();
    let w = World::of_two();
    assert_eq!(w.records_of("claude", &[json!(lines.join("\n"))]), records);
    assert_eq!(w.records_of("claude", &lines.iter().map(|line| json!(line)).collect::<Vec<_>>()), records);
}

#[test]
fn a_long_line_is_cut_with_its_mark_counted_and_never_inside_a_character() {
    let w = World::of_two();
    let long = table("long");
    assert_eq!(long.len(), 3);
    for (line, record) in long {
        // the stand-in makes the line: an input holds 64 KiB, and that is the length that is tried
        assert!(w.records_of("claude", std::slice::from_ref(&line)) == [record.clone()], "claude: {line}");
        let mut ended = line.clone();
        ended["suffix"] = json!("\n");
        assert!(w.records_of("codex", &[ended]) == [record], "codex: {line}");
    }
}
