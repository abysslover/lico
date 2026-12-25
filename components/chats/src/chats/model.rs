//! The model a Claude Code conversation last ran on, read from the end of its record (`M31-P03`): a conversation that is taken over goes on with it, unless the
//! person chose another. Claude Code writes the model on every line of the assistant (measured with 2.1.358: `message.model`, the full name of the model; a line the
//! program made up itself names `<synthetic>`). The record is read backwards in pieces, so a long conversation costs what its last answer is long.

use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const PIECE: u64 = 256 * 1024;
const FURTHEST: u64 = 16 * 1024 * 1024; // no answer of the assistant in the last 16 MiB: none is named, and the program's own default counts

/// A name that can be given to the program as a model: it can never read as an option, and it is short (the rule of a model the person types).
fn valid(name: &str) -> bool {
    name.len() <= 60 && name.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn has(line: &[u8], word: &[u8]) -> bool {
    line.windows(word.len()).any(|part| part == word)
}

/// The model of one line of a record: of an answer of the conversation itself (not of a sub-agent kept in the same record) that names a real one.
fn of_line(line: &[u8]) -> Option<String> {
    if !has(line, b"\"assistant\"") || !has(line, b"\"model\"") {
        return None; // most lines, and the long ones (what a tool gave back), are not read as JSON at all
    }
    let said: Value = serde_json::from_slice(line).ok()?;
    if said["type"] != "assistant" || said["isSidechain"] == true {
        return None;
    }
    said["message"]["model"].as_str().filter(|name| valid(name)).map(str::to_string)
}

/// The model of the last answer in the record `file`, or none: no such line, a file that is not a plain one, a read that failed.
pub(super) fn last(file: &Path) -> Option<String> {
    let (mut record, len, _) = super::open_regular_nofollow(file)?;
    let (mut end, mut carried): (u64, Vec<u8>) = (len, Vec::new()); // `carried`: the end of a line whose beginning is further back
    while end > 0 && len - end < FURTHEST {
        let start = end.saturating_sub(PIECE);
        let mut piece = vec![0u8; (end - start) as usize];
        record.seek(SeekFrom::Start(start)).ok()?;
        record.read_exact(&mut piece).ok()?;
        piece.extend_from_slice(&carried);
        let whole_from = if start == 0 { Some(0) } else { piece.iter().position(|&b| b == b'\n').map(|at| at + 1) };
        if let Some(from) = whole_from {
            if let Some(model) = piece[from..].split(|&b| b == b'\n').rev().find_map(of_line) {
                return Some(model);
            }
            piece.truncate(from);
        }
        (end, carried) = (start, piece);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_of_a_record_is_that_of_its_last_answer_of_the_conversation_itself() {
        let dir = std::env::temp_dir().join(format!("lico_model_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let answer = |model: &str, more: &str| format!(r#"{{"type":"assistant"{more},"message":{{"role":"assistant","model":"{model}","content":[{{"type":"text","text":"ok"}}]}}}}"#);
        let asked = r#"{"type":"user","message":{"role":"user","content":"the \"assistant\" and its \"model\":\"claude-not-this\" in a text"}}"#;
        let long = format!(r#"{{"type":"user","message":{{"role":"user","content":"{}"}}}}"#, "x".repeat(3 * PIECE as usize / 2)); // longer than a piece
        let write = |name: &str, lines: &[&str]| {
            let path = dir.join(name);
            std::fs::write(&path, lines.join("\n")).unwrap();
            path
        };
        let (first, second) = (answer("claude-first-1", ""), answer("claude-second-2.5_x", ""));
        let (made_up, of_a_helper, as_an_option) = (answer("<synthetic>", ""), answer("claude-helper-3", r#","isSidechain":true"#), answer("--dangerously", ""));
        let record = write("a.jsonl", &[&first, asked, &second, &long, asked, &made_up, &of_a_helper, &as_an_option, r#"{"type":"assistant","message":{"model":"claude-cut"#]);
        assert_eq!(last(&record).as_deref(), Some("claude-second-2.5_x"), "not a made-up line, not a sub-agent, not a name that reads as an option, not a line cut short, not a text of the person");
        assert_eq!(last(&write("b.jsonl", &[&first, &long, &long])).as_deref(), Some("claude-first-1"), "an answer further back than two long lines");
        assert_eq!(last(&write("c.jsonl", &[asked, &made_up])), None, "no answer names a model");
        assert_eq!(last(&write("d.jsonl", &[])), None);
        std::os::unix::fs::symlink(&record, dir.join("link.jsonl")).unwrap();
        assert_eq!((last(&dir.join("link.jsonl")), last(&dir.join("none.jsonl")), last(&dir)), (None, None, None), "a link is not followed");
        assert!(valid("claude-fable-5-2") && !valid("") && !valid(&"m".repeat(61)) && !valid("claude fable") && !valid("m[1m]"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
