//! The tests of a record cut into pieces (`M25-P28e`, `window.rs`): small invented records cut into small pieces, so that every way a line can fall on the edge of a piece is tried; the pieces a pass gives
//! are checked against an oracle that is not the reader (the offsets of the lines, counted here), and a piece read alone against the same piece of the pass, for the three forms a record takes.

use serde_json::json;

use super::window::{beyond, piece, pieces};
use super::*;
use crate::testing::{message, put, Scratch, ID};

const LIMIT: u64 = 1 << 30;
const CAP: usize = 1 << 20;

/// One line of the record and what it says (none for a line that holds no saying).
struct Line {
    json: String,
    said: Option<String>,
}

fn claude(n: usize, text: &str) -> Line {
    let kind = if n % 2 == 0 { "user" } else { "assistant" };
    Line { json: json!({"type": kind, "version": "2.1.332", "timestamp": "2026-11-01T10:00:00Z", "message": {"role": kind, "content": text}}).to_string(), said: Some(text.into()) }
}

fn filler(text: &str) -> Line {
    Line { json: json!({"type": "attachment", "attachment": {"type": text}}).to_string(), said: None }
}

fn meta(version: &str) -> Line {
    Line { json: json!({"timestamp": "2026-11-01T10:00:00Z", "type": "session_meta", "payload": {"cli_version": version, "cwd": "/work/proj"}}).to_string(), said: None }
}

fn codex(n: usize, text: &str) -> Line {
    let (role, kind) = if n % 2 == 0 { ("user", "input_text") } else { ("assistant", "output_text") };
    Line { json: message(role, kind, text, "2026-11-01T10:00:01Z"), said: Some(text.into()) }
}

#[derive(Clone, Copy, Debug)]
enum Form {
    Claude,
    CodexPlain,
    CodexPacked,
}

impl Form {
    fn program(self) -> &'static str {
        if matches!(self, Form::Claude) { "claude" } else { "codex" }
    }
}

/// The record written in the form, under a home of its own.
fn written(form: Form, lines: &[Line]) -> Scratch {
    let home = Scratch::new("records-window");
    let body: String = lines.iter().map(|l| format!("{}\n", l.json)).collect();
    match form {
        Form::Claude => put(&home.0, &format!("projects/-work-proj/{ID}.jsonl"), body.as_bytes()),
        Form::CodexPlain => put(&home.0, &format!("sessions/2026/11/01/rollout-2026-11-01T10-00-00-{ID}.jsonl"), body.as_bytes()),
        Form::CodexPacked => put(&home.0, &format!("sessions/2026/11/01/rollout-2026-11-01T10-00-00-{ID}.jsonl.zst"), &lico_zstd::testing::raw_frame(body.as_bytes())),
    };
    home
}

/// A record of a program as a list of lines: the lines said and some that say nothing, of lengths that differ, so that the edges of the pieces fall in many places.
fn record(form: Form) -> Vec<Line> {
    let mut lines: Vec<Line> = if matches!(form, Form::Claude) { Vec::new() } else { vec![meta("0.167.0")] };
    for n in 0..14 {
        let text = format!("saying number {n} {}", "x".repeat(n * 7 % 31));
        lines.push(if matches!(form, Form::Claude) { claude(n, &text) } else { codex(n, &text) });
        if n % 3 == 0 {
            lines.push(filler(&"f".repeat(n * 11 % 40)));
        }
    }
    lines
}

/// What each piece of size `size` holds by the rule of the offsets, counted from the lines and not from the reader: a line is in the piece its first byte falls in.
fn oracle(lines: &[Line], size: u64) -> Vec<Vec<String>> {
    let (mut at, mut out): (u64, Vec<Vec<String>>) = (0, Vec::new());
    for line in lines {
        let k = (at / size) as usize;
        if out.len() <= k {
            out.resize(k + 1, Vec::new());
        }
        out[k].extend(line.said.clone());
        at += line.json.len() as u64 + 1;
    }
    out
}

fn texts(found: Result<Found, Refusal>) -> Vec<String> {
    match found {
        Ok(found) => found.said.into_iter().map(|s| s.text).collect(),
        Err(Refusal::Empty) => Vec::new(),
        Err(other) => panic!("a piece was refused: {other:?}"),
    }
}

/// The sizes of pieces tried: one byte (every line is alone and most pieces are empty), a few that cut lines in different places, and one that holds the record whole.
const SIZES: [u64; 6] = [1, 53, 97, 130, 211, 1 << 20];
const FORMS: [Form; 3] = [Form::Claude, Form::CodexPlain, Form::CodexPacked];

#[test]
fn a_record_cut_in_pieces_gives_every_saying_once_in_order_and_each_line_in_the_piece_its_first_byte_falls_in() {
    for form in FORMS {
        let lines = record(form);
        let home = written(form, &lines);
        for size in SIZES {
            let want = oracle(&lines, size);
            let mut got: Vec<(u64, Vec<String>)> = Vec::new();
            let count = pieces(form.program(), &home.0, ID, CAP, LIMIT, size, &mut |k, found| got.push((k, texts(found)))).unwrap();
            assert_eq!(count as usize, want.len(), "{form:?} at {size}: the number of pieces is the record's length over the size, rounded up");
            let numbers: Vec<u64> = got.iter().map(|(k, _)| *k).collect();
            assert_eq!(numbers, (0..count).collect::<Vec<_>>(), "{form:?} at {size}: the pieces come in order, none left out");
            assert_eq!(got.into_iter().map(|(_, t)| t).collect::<Vec<_>>(), want, "{form:?} at {size}");
        }
    }
}

#[test]
fn a_piece_read_alone_is_the_piece_of_the_pass_for_a_claude_record_a_plain_rollout_and_a_compressed_one() {
    for form in FORMS {
        let lines = record(form);
        let home = written(form, &lines);
        for size in SIZES {
            let want = oracle(&lines, size);
            for (k, held) in want.iter().enumerate() {
                let alone = texts(piece(form.program(), &home.0, ID, k as u64, CAP, LIMIT, size));
                assert_eq!(&alone, held, "{form:?} at {size}, piece {k}: the seek (or the decode up to it) lands on the first line that starts in the piece");
            }
            assert_eq!(piece(form.program(), &home.0, ID, want.len() as u64, CAP, LIMIT, size).unwrap_err(), Refusal::Empty, "{form:?} at {size}: a piece past the end is empty");
        }
    }
}

#[test]
fn a_piece_that_holds_nothing_said_is_empty_and_the_pass_goes_on_past_it() {
    let mut lines = vec![claude(0, "said at the start")];
    lines.extend((0..6).map(|n| filler(&format!("{n}{}", "q".repeat(60)))));
    lines.push(claude(1, "said at the end"));
    let home = written(Form::Claude, &lines);
    let mut got: Vec<(u64, Vec<String>)> = Vec::new();
    pieces("claude", &home.0, ID, CAP, LIMIT, 100, &mut |k, found| got.push((k, texts(found)))).unwrap();
    let middle = &got[1..got.len() - 1];
    assert!(!middle.is_empty() && middle.iter().all(|(_, t)| t.is_empty()), "the pieces that hold only lines that say nothing are given as empty: {got:?}");
    assert_eq!((got[0].1.as_slice(), got[got.len() - 1].1.as_slice()), (["said at the start".to_string()].as_slice(), ["said at the end".to_string()].as_slice()));
    assert_eq!(piece("claude", &home.0, ID, 1, CAP, LIMIT, 100).unwrap_err(), Refusal::Empty);
}

#[test]
fn the_version_of_a_codex_record_is_asked_of_its_first_piece_and_that_of_a_claude_message_of_the_piece_it_is_in() {
    let mut lines = record(Form::CodexPlain);
    let home = written(Form::CodexPlain, &lines);
    assert!(piece("codex", &home.0, ID, 2, CAP, LIMIT, 130).is_ok(), "a later piece holds no session line and needs none");
    lines[0] = meta("0.180.0");
    let home = written(Form::CodexPlain, &lines);
    assert!(piece("codex", &home.0, ID, 0, CAP, LIMIT, 130).is_ok(), "a newer compatible codex version is accepted");
    lines[0] = meta("0.150.0");
    let home = written(Form::CodexPlain, &lines);
    assert_eq!(piece("codex", &home.0, ID, 0, CAP, LIMIT, 130).unwrap_err(), Refusal::UnknownVersion { program: "Codex", version: "0.150.0".into() });
    assert!(piece("codex", &home.0, ID, 2, CAP, LIMIT, 130).is_ok(), "the first piece is the one that is refused");
    let mut lines = record(Form::Claude);
    let last = lines.len() - 1;
    lines[last].json = lines[last].json.replace("2.1.332", "3.0.0");
    let home = written(Form::Claude, &lines);
    let refused = pieces("claude", &home.0, ID, CAP, LIMIT, 130, &mut |_, _| {}).unwrap_err();
    assert_eq!(refused, Refusal::UnknownVersion { program: "Claude", version: "3.0.0".into() }, "a record that names an incompatible version is refused whole by the pass");
    assert!(piece("claude", &home.0, ID, 0, CAP, LIMIT, 130).is_ok(), "and a piece that does not hold that line is still read alone");
}

#[test]
fn a_record_has_as_many_pieces_as_the_longest_record_holds_and_the_one_after_the_last_is_not_found() {
    assert!(!beyond(63, PIECE_BYTES) && beyond(64, PIECE_BYTES), "the longest record is 64 pieces of 32 MiB: number 63 is the last");
    assert!(!beyond(0, MAX_RECORD) && beyond(1, MAX_RECORD), "a piece as long as the longest record is the only one");
    assert!(!beyond(2, 1 << 20) && beyond(1 << 11, 1 << 20));
    let home = written(Form::Claude, &record(Form::Claude));
    assert_eq!(piece("claude", &home.0, ID, 63, CAP, LIMIT, PIECE_BYTES).unwrap_err(), Refusal::Empty, "the last piece a record may have is empty when the record is shorter");
    assert_eq!(piece("claude", &home.0, ID, 64, CAP, LIMIT, PIECE_BYTES).unwrap_err(), Refusal::NotFound, "and the one after it is not a piece at all");
}

#[test]
fn only_the_newest_part_of_a_piece_within_the_bound_is_kept_and_the_older_is_counted() {
    let lines: Vec<Line> = (0..6).map(|n| claude(n, &format!("saying {n} {}", "y".repeat(50)))).collect();
    let home = written(Form::Claude, &lines);
    let found = piece("claude", &home.0, ID, 0, 130, LIMIT, 1 << 20).unwrap();
    assert!(found.left_out > 0 && found.said.len() < 6, "a bound that cannot hold the piece drops its oldest sayings: {} kept, {} left out", found.said.len(), found.left_out);
    assert_eq!(found.said.last().unwrap().text, lines[5].said.clone().unwrap(), "the newest is the one kept");
}
