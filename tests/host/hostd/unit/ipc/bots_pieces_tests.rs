//! Tests of the long records read in pieces as the host uses them (`bots_pieces.rs`): what a piece costs against the budget of a call, how the pieces a search reads are put together, and what the build keeps
//! of each piece, on real records written in small pieces (the size of a piece is an argument of the reader, so that a few kilobytes are a long record).

use serde_json::json;

use super::*;
use crate::handoff::Scratch;

const ID: &str = "0f3a9c52-1111-4222-8333-444455556666";

fn claude_line(n: usize, text: &str) -> String {
    let kind = if n % 2 == 0 { "user" } else { "assistant" };
    format!("{}\n", json!({"type": kind, "version": "2.1.332", "timestamp": "2026-11-01T10:00:00Z", "message": {"role": kind, "content": text}}))
}

fn codex_line(n: usize, text: &str) -> String {
    let (role, kind) = if n % 2 == 0 { ("user", "input_text") } else { ("assistant", "output_text") };
    format!("{}\n", json!({"timestamp": "2026-11-01T10:00:01Z", "type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}}))
}

/// A record of `count` sayings, the text of each made by `say`, written as the program writes it (a Codex rollout begins with its session line), in a home of its own.
fn written(program: &str, packed: bool, count: usize, say: impl Fn(usize) -> String) -> Scratch {
    let home = Scratch::new("bots-pieces");
    let (mut body, path) = if program == "claude" {
        (String::new(), format!("projects/-work-proj/{ID}.jsonl"))
    } else {
        let meta = json!({"timestamp": "2026-11-01T10:00:00Z", "type": "session_meta", "payload": {"cli_version": "0.167.0", "cwd": "/work/proj"}});
        (format!("{meta}\n"), format!("sessions/2026/11/01/rollout-2026-11-01T10-00-00-{ID}.jsonl{}", if packed { ".zst" } else { "" }))
    };
    for n in 0..count {
        body.push_str(&if program == "claude" { claude_line(n, &say(n)) } else { codex_line(n, &say(n)) });
    }
    let file = home.0.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, if packed { lico_zstd::testing::raw_frame(body.as_bytes()) } else { body.into_bytes() }).unwrap();
    home
}

fn said(found: &Found) -> Vec<String> {
    found.said.iter().map(|s| s.text.clone()).collect()
}

const FORMS: [(&str, bool); 3] = [("claude", false), ("codex", false), ("codex", true)];

#[test]
fn a_deeper_piece_of_a_codex_rollout_costs_more_and_one_of_a_claude_record_costs_the_same_wherever_it_is() {
    assert_eq!(piece_cost("claude:a", 0), PIECE_BYTES);
    assert_eq!(piece_cost("claude:a", 63), PIECE_BYTES, "a Claude record is sought to: the piece is the bytes it is");
    assert_eq!(piece_cost("codex:a", 0), CODEX_WEIGHT * PIECE_BYTES, "a Codex rollout is stored compressed and read decoded");
    assert!(piece_cost("codex:a", 8) > piece_cost("codex:a", 0) && piece_cost("codex:a", 63) > piece_cost("codex:a", 8), "the farther in, the more bytes are decoded to get to it");
    assert_eq!(piece_cost("agy:a", 5), PIECE_BYTES, "a program that is not Codex is counted as Claude is");
}

#[test]
fn the_budget_pays_for_the_newest_pieces_first_and_the_ones_it_cannot_pay_for_are_counted() {
    let mut budget = 2 * PIECE_BYTES + 1;
    assert_eq!(afford("claude:a", 0b10101, &mut budget), (0b10100, 1), "the pieces 4 and 2 are paid for, piece 0 is left");
    assert_eq!(budget, 1);
    let mut exact = 2 * PIECE_BYTES;
    assert_eq!(afford("claude:a", 0b11, &mut exact), (0b11, 0), "a budget that is exactly what the pieces cost pays for all of them");
    assert_eq!(exact, 0, "and is spent");
    let mut none = PIECE_BYTES - 1;
    assert_eq!(afford("claude:a", 0b11, &mut none), (0, 2), "a budget that does not pay for one piece pays for none");
    assert_eq!(none, PIECE_BYTES - 1, "and loses nothing");
    let mut dear = 2 * PIECE_BYTES + PIECE_BYTES / 4 * 20 - 1;
    let (paid, left) = afford("codex:a", 1 << 20 | 1, &mut dear);
    assert_eq!((paid, left), (1, 1), "piece 20 of a rollout costs the more for its depth; the budget does not reach it, and it goes on to the piece that costs less");
    let mut nothing = 0;
    assert_eq!(afford("claude:a", 0, &mut nothing), (0, 0));
}

#[test]
fn the_pieces_a_search_reads_are_put_together_oldest_first_and_a_piece_that_said_nothing_is_passed_over() {
    let made = |k: u64| Found { program: "claude", id: "x".into(), versions: Vec::new(), folder: None, title: None, said: vec![lico_records::Said { user: true, text: format!("piece {k}"), at: None }], left_out: k as usize, skipped: 1 };
    let held = merged(|k| if k == 3 { Err(Refusal::Empty) } else { Ok(made(k)) }, 0b101010).unwrap();
    assert_eq!(said(&held), ["piece 1", "piece 5"], "the pieces 1 and 5, in the order they were said (piece 3 held nothing)");
    assert_eq!((held.left_out, held.skipped), (6, 2), "what each left out and skipped is added");
    let seen = std::cell::RefCell::new(Vec::new());
    let _ = merged(|k| { seen.borrow_mut().push(k); Err(Refusal::Empty) }, 0b1101);
    assert_eq!(*seen.borrow(), [3, 2, 0], "they are read newest first, so that a call that is cut keeps the newest");
    assert_eq!(merged(|_| Err(Refusal::Empty), 0b11).unwrap_err(), Refusal::Empty, "no piece held anything said");
    assert_eq!(merged(|_| Ok(made(0)), 0).unwrap_err(), Refusal::Empty, "no piece asked for");
    let refused = merged(|k| if k == 2 { Err(Refusal::Busy) } else { Ok(made(k)) }, 0b111).unwrap_err();
    assert_eq!(refused, Refusal::Busy, "a piece that cannot be read ends the read with its refusal");
}

#[test]
fn the_pieces_of_a_record_read_together_say_what_a_read_of_the_whole_record_says() {
    for (program, packed) in FORMS {
        let home = written(program, packed, 40, |n| format!("saying {n} {}", "w".repeat(n * 13 % 70)));
        let whole = lico_records::read(program, &home.0, ID, 1 << 20).unwrap();
        for size in [300, 1000, 1 << 20] {
            let count = texts_in(program, &home.0, ID, size).unwrap().len();
            assert!((1..64).contains(&count), "{program} packed {packed} at {size}: {count} pieces");
            let mask = (1u64 << count) - 1;
            let all = read_in(program, &home.0, ID, mask, size).unwrap();
            assert_eq!(said(&all), said(&whole), "{program} packed {packed} at {size}: every saying once, in order");
        }
    }
}

#[test]
fn a_saying_older_than_the_newest_bytes_a_read_keeps_is_in_the_text_of_its_piece_and_a_piece_that_says_too_much_has_none() {
    let home = written("claude", false, 4200, |n| if n == 0 { "the needle that was said first".into() } else { format!("{n} {}", "z".repeat(2000)) });
    let whole = lico_records::read("claude", &home.0, ID, READ_BYTES).unwrap();
    assert!(whole.left_out > 0 && !said(&whole).iter().any(|s| s.contains("needle")), "the read of the record as a whole keeps the newest {READ_BYTES} bytes and has lost the needle");
    let texts = texts_in("claude", &home.0, ID, 1 << 20).unwrap();
    assert!(texts.len() >= 8 && texts.iter().all(Option::is_some), "{} pieces, each with its text", texts.len());
    assert!(String::from_utf8_lossy(texts[0].as_ref().unwrap()).contains("the needle that was said first"), "the first piece holds the saying that the whole read lost");
    assert!(!texts[1..].iter().any(|t| String::from_utf8_lossy(t.as_ref().unwrap()).contains("needle")), "and no other piece holds it");
    let one = texts_in("claude", &home.0, ID, 1 << 30).unwrap();
    assert_eq!(one, vec![None], "a piece that said more than a search reads of it has no text: it is never ruled out");
}

#[test]
fn a_piece_with_nothing_said_has_an_empty_text_and_a_record_that_cannot_be_read_gives_its_refusal() {
    let home = written("claude", false, 3, |n| format!("saying {n}"));
    let mut body = std::fs::read_to_string(home.0.join(format!("projects/-work-proj/{ID}.jsonl"))).unwrap();
    for n in 0..3 {
        body.push_str(&format!("{}\n", json!({"type": "attachment", "attachment": {"type": format!("{n}{}", "f".repeat(300))}})));
    }
    std::fs::write(home.0.join(format!("projects/-work-proj/{ID}.jsonl")), body).unwrap();
    let texts = texts_in("claude", &home.0, ID, 100).unwrap();
    assert!(texts.len() >= 5 && texts[0].is_some(), "{} pieces", texts.len());
    assert_eq!(texts.last().unwrap().as_deref(), Some(b"".as_slice()), "the last piece holds only a line that says nothing: an empty text, which can be ruled out");
    assert_eq!(texts_in("claude", &home.0, "no-such-conversation", 120).unwrap_err(), Refusal::NotFound);
    assert_eq!(texts_in("agy", &home.0, ID, 120).unwrap_err(), Refusal::NotFound, "a conversation of agy is kept in a store and is not cut");
}
