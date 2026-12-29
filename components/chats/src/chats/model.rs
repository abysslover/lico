//! The model a Claude Code conversation last ran on, read from the end of its record (`M31-P03`): a conversation that is taken over goes on with it, unless the
//! person chose another. Claude Code writes the model on every line of the assistant (measured with 2.1.358: `message.model`, the full name of the model; a line the
//! program made up itself names `<synthetic>`), and with it the tokens the request carried (`message.usage`), which is how full the conversation was (`M31-P07f`). The record is read backwards in pieces, so a long conversation costs what its last answer is long.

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

/// What the end of a record says: the model of the last answer, and the tokens the conversation held at it (0: not known), or after it was made shorter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Last {
    pub model: Option<String>,
    pub used: u64,
}

/// What one line of a record says: an answer of the conversation itself (not of a sub-agent kept in the same record) that names a real model, or the mark of a compaction.
fn of_line(line: &[u8]) -> Option<Last> {
    if has(line, b"\"compact_boundary\"") {
        let said: Value = serde_json::from_slice(line).ok()?;
        let used = said.pointer("/compactMetadata/postTokens").and_then(Value::as_u64)?;
        return (said["type"] == "system").then_some(Last { model: None, used });
    }
    if !has(line, b"\"assistant\"") || !has(line, b"\"model\"") {
        return None; // most lines, and the long ones (what a tool gave back), are not read as JSON at all
    }
    let said: Value = serde_json::from_slice(line).ok()?;
    if said["type"] != "assistant" || said["isSidechain"] == true {
        return None;
    }
    let model = said["message"]["model"].as_str().filter(|name| valid(name))?.to_string();
    let count = |key: &str| said["message"]["usage"][key].as_u64().unwrap_or(0);
    Some(Last { model: Some(model), used: count("input_tokens") + count("cache_creation_input_tokens") + count("cache_read_input_tokens") })
}

/// The lines of the record `file`, the last first, each given to `take` until it says that it has enough; `None` for a file that is not a plain one and for a read that failed.
pub(super) fn backwards(file: &Path, take: &mut dyn FnMut(&[u8]) -> bool) -> Option<()> {
    let (mut record, len, _) = super::open_regular_nofollow(file)?;
    lines_back(&mut record, len, (PIECE, FURTHEST), take)
}

fn last_newline(bytes: &[u8]) -> Option<usize> {
    let at = bytes.iter().rposition(|&b| b == b'\n');
    #[cfg(test)]
    tests::LOOKED_AT.with(|sum| sum.set(sum.get() + bytes.len() - at.unwrap_or(0)));
    at
}

/// Each byte is searched for a newline once, however long its line is.
fn lines_back(record: &mut (impl Read + Seek), len: u64, (size, furthest): (u64, u64), take: &mut dyn FnMut(&[u8]) -> bool) -> Option<()> {
    let mut end = len;
    let mut carried: Vec<Vec<u8>> = Vec::new(); // the parts of a line whose beginning is further back, the last first; no newline is in them
    while end > 0 && len - end < furthest {
        let start = end.saturating_sub(size);
        let mut piece = vec![0u8; (end - start) as usize];
        record.seek(SeekFrom::Start(start)).ok()?;
        record.read_exact(&mut piece).ok()?;
        while let Some(at) = last_newline(&piece) {
            if take(&whole(piece[at + 1..].to_vec(), &mut carried)) {
                return Some(());
            }
            piece.truncate(at);
        }
        carried.push(piece);
        end = start;
    }
    if end == 0 && len > 0 {
        take(&whole(Vec::new(), &mut carried));
    }
    Some(())
}

/// A line from its beginning and the parts after it, of which none is left.
fn whole(mut line: Vec<u8>, carried: &mut Vec<Vec<u8>>) -> Vec<u8> {
    carried.drain(..).rev().for_each(|part| line.extend(part));
    line
}

/// What the end of the record `file` says, or none: no answer that names a model, a file that is not a plain one, a read that failed.
pub(super) fn last(file: &Path) -> Option<Last> {
    let mut shorter = None; // the conversation was made shorter after its last answer: it holds what the mark says
    let mut found = None;
    backwards(file, &mut |line| {
        match of_line(line) {
            Some(said) if said.model.is_some() => found = Some(Last { used: shorter.unwrap_or(said.used), ..said }),
            Some(said) => shorter = shorter.or(Some(said.used)),
            None => {}
        }
        found.is_some()
    })?;
    found
}

/// When the conversation in an already-opened record was last spoken in, by the person or the agent: the time of the last non-meta, non-sidechain message line.
/// What a program writes for itself when it starts or ends (its costs, its settings, sidechain/meta records) is skipped, even when it changes the file's mtime.
pub(super) fn spoken_in_file(record: &mut std::fs::File, len: u64) -> Option<u64> {
    let mut found = None;
    lines_back(record, len, (PIECE, FURTHEST), &mut |line| {
        if !has(line, b"\"timestamp\"") || !(has(line, b"\"user\"") || has(line, b"\"assistant\"")) {
            return false;
        }
        let said: Value = serde_json::from_slice(line).unwrap_or_default();
        let claude_msg = matches!(said["type"].as_str(), Some("user" | "assistant"))
            && said["isMeta"] != true
            && said["isSidechain"] != true;
        let codex_msg = said["type"] == "response_item" && said["payload"]["type"] == "message";
        found = said["timestamp"].as_str().filter(|_| claude_msg || codex_msg).and_then(lico_util::time::parse_iso8601_ts);
        found.is_some()
    })?;
    found
}

/// When the conversation of the record `file` was last spoken in, by the person or the agent.
pub(super) fn spoken(file: &Path) -> Option<u64> {
    let (mut record, len, _) = super::open_regular_nofollow(file)?;
    spoken_in_file(&mut record, len)
}

/// How much of the beginning of a line is looked at for the name of a model: the programs write it before what was said.
const NEAR: usize = 4096;

/// The model that `line` of a record says answered, when it is none of `known` (M33-P59): for Claude Code an answer of the conversation itself, for Codex the settings of a turn.
pub(super) fn answered(provider: &str, line: &[u8], known: &[String]) -> Option<String> {
    let near = String::from_utf8_lossy(&line[..line.len().min(NEAR)]);
    if provider == "claude" {
        let (_, rest) = near.split_once("\"model\":")?;
        let named = rest.trim_start().strip_prefix('"')?.split('"').next()?;
        if known.iter().any(|one| one == named) { return None; } // (nearly every line: it is not read as JSON)
        return of_line(line)?.model.filter(|model| !known.contains(model));
    }
    if !near.contains("turn_context") { return None; }
    let said: Value = serde_json::from_slice(line).ok()?;
    let model = said["payload"]["model"].as_str().filter(|name| said["type"] == "turn_context" && valid(name))?;
    (!known.iter().any(|one| one == model)).then(|| model.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// How many bytes were searched for a newline.
        pub(super) static LOOKED_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// The lines of `text` read back in pieces of `size`, and how many bytes were looked at for them.
    fn back(text: &[u8], size: u64, furthest: u64, most: usize) -> (Vec<Vec<u8>>, usize) {
        LOOKED_AT.with(|sum| sum.set(0));
        let mut lines = Vec::new();
        lines_back(&mut std::io::Cursor::new(text), text.len() as u64, (size, furthest), &mut |line| {
            lines.push(line.to_vec());
            lines.len() == most
        })
        .unwrap();
        (lines, LOOKED_AT.with(|sum| sum.get()))
    }

    #[test]
    fn a_line_that_crosses_pieces_is_given_whole_and_once() {
        let texts = [
            "a", "\n", "\n\n", "one", "one\n", "\none", "one\ntwo", "one\n\ntwo\n", "a line much longer than a piece\nb\n", "b\na line much longer than a piece",
            "ab\na line much longer than a piece\ncd\n\n",
        ];
        for text in texts {
            let expected: Vec<Vec<u8>> = text.as_bytes().split(|&b| b == b'\n').rev().map(<[u8]>::to_vec).collect();
            for size in 1..=text.len() as u64 + 1 {
                assert_eq!(back(text.as_bytes(), size, u64::MAX, usize::MAX), (expected.clone(), text.len()), "{text:?} in pieces of {size}");
                for most in 1..=expected.len() {
                    assert_eq!(back(text.as_bytes(), size, u64::MAX, most).0, expected[..most], "{text:?} in pieces of {size}, enough after {most}");
                }
            }
        }
        assert_eq!(back(b"", 4, u64::MAX, usize::MAX), (vec![], 0));
        assert_eq!(back(b"far\nxxxxxxx\nold\nnew", 4, 8, usize::MAX).0, [b"new".to_vec(), b"old".to_vec()], "a line that begins further back than the furthest is not given");
    }

    #[test]
    fn each_byte_of_a_line_longer_than_a_piece_is_looked_at_once() {
        let long = vec![b'x'; 64 * 1024];
        let read = |text: &[u8], furthest: u64| {
            let (lines, looked_at) = back(text, 1024, furthest, usize::MAX);
            (lines.iter().map(Vec::len).collect::<Vec<_>>(), looked_at)
        };
        assert_eq!(read(&long, u64::MAX), (vec![long.len()], long.len()));
        assert_eq!(read(&long, 16 * 1024), (vec![], 16 * 1024), "no line in reach");
        let ended = [&long[..], b"\n"].concat();
        assert_eq!(read(&ended, u64::MAX), (vec![0, long.len()], ended.len()), "nor when a newline is behind it");
    }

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
        let model = |file: &Path| last(file).and_then(|l| l.model);
        assert_eq!(model(&record).as_deref(), Some("claude-second-2.5_x"), "not a made-up line, not a sub-agent, not a name that reads as an option, not a line cut short, not a text of the person");
        assert_eq!(model(&write("b.jsonl", &[&first, &long, &long])).as_deref(), Some("claude-first-1"), "an answer further back than two long lines");
        assert_eq!(last(&write("c.jsonl", &[asked, &made_up])), None, "no answer names a model");
        assert_eq!(last(&write("d.jsonl", &[])), None);
        let full = first.replace(r#""role":"assistant","#, r#""role":"assistant","usage":{"input_tokens":2,"cache_creation_input_tokens":1000,"cache_read_input_tokens":90000,"output_tokens":7},"#);
        let mark = r#"{"type":"system","subtype":"compact_boundary","compactMetadata":{"preTokens":91002,"postTokens":7000}}"#;
        assert_eq!(last(&write("e.jsonl", &[&full, asked, &long])).unwrap().used, 91_002, "what the last request carried");
        assert_eq!(last(&write("f.jsonl", &[&full, mark, &long])), Some(Last { model: Some("claude-first-1".into()), used: 7_000 }), "made shorter after its last answer");
        assert_eq!(last(&write("g.jsonl", &[mark, &full])).unwrap().used, 91_002, "an answer after it says it again");
        let spoken_in = |lines: &[&str]| spoken(&write("t.jsonl", lines));
        let at = |text: &str| lico_util::time::parse_iso8601_ts(text);
        let (words, cost) = (r#"{"type":"assistant","timestamp":"2026-12-26T01:02:03.004Z","message":{"role":"assistant"}}"#, r#"{"type":"cost-state","timestamp":"2026-12-26T09:00:00Z","of":"assistant"}"#);
        let meta = r#"{"type":"user","isMeta":true,"timestamp":"2026-12-26T10:00:00Z","message":{"role":"user","content":"caveat"}}"#;
        let side = r#"{"type":"assistant","isSidechain":true,"timestamp":"2026-12-26T11:00:00Z","message":{"role":"assistant"}}"#;
        assert_eq!(spoken_in(&[words, cost, meta, side, r#"{"type":"tools-used","tools":["Bash"]}"#]), at("2026-12-26T01:02:03Z"), "metadata, meta-caveats, and sidechain records do not count as spoken");
        assert_eq!(spoken_in(&[words, r#"{"timestamp":"2026-12-26T02:00:00Z","type":"response_item","payload":{"type":"message","role":"user"}}"#]), at("2026-12-26T02:00:00Z"), "Codex");
        assert_eq!((spoken_in(&[cost]), spoken(&dir.join("none.jsonl"))), (None, None));
        lico_os::unix::fs::symlink(&record, dir.join("link.jsonl")).unwrap();
        assert_eq!((last(&dir.join("link.jsonl")), last(&dir.join("none.jsonl")), last(&dir)), (None, None, None), "a link is not followed");
        assert!(valid("claude-fable-5-2") && !valid("") && !valid(&"m".repeat(61)) && !valid("claude fable") && !valid("m[1m]"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fast_tail_spoken_handles_multi_mb_synthetic_jsonl_accurately_and_quickly() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("lico_model_big_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("large.jsonl");
        {
            let mut f = std::fs::File::create(&big).unwrap();
            // 18 MiB of old records (> FURTHEST = 16 MiB) so only the tail is scanned.
            let pad = format!("{{\"type\":\"progress\",\"payload\":\"{}\"}}\n", "p".repeat(1024));
            for _ in 0..18_000 {
                f.write_all(pad.as_bytes()).unwrap();
            }
            // Real spoken message followed by a >PIECE (300 KiB) metadata record and cost-state.
            writeln!(f, r#"{{"type":"assistant","timestamp":"2026-11-15T08:30:00Z","message":{{"role":"assistant","content":[{{"type":"text","text":"final answer"}}]}}}}"#).unwrap();
            writeln!(f, r#"{{"type":"progress","timestamp":"2026-12-28T05:00:00Z","blob":"{}"}}"#, "z".repeat(300 * 1024)).unwrap();
            writeln!(f, r#"{{"type":"cost-state","timestamp":"2026-12-28T05:01:00Z","totalCostUSD":1.23}}"#).unwrap();
        }
        let started = std::time::Instant::now();
        let got = spoken(&big);
        let elapsed = started.elapsed();
        assert_eq!(got, lico_util::time::parse_iso8601_ts("2026-11-15T08:30:00Z"));
        assert!(elapsed < std::time::Duration::from_secs(2), "tail scan of 18 MiB record must be fast, took {elapsed:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
