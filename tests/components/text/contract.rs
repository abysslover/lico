//! The contract of `lico-text` (SPEC.md): what a user of the component may rely on, through the public names only.

use lico_text::leads::{self, Cleaned};
use lico_text::lines::{self, Line, Next};
use lico_text::marks;
use lico_text::{clip, sanitize, strip};
use std::io::BufReader;
use std::process::{Command, Stdio};

#[test]
fn cleaned_text_holds_no_escape_sequence_no_control_and_no_hidden_character_and_the_joiners_stay() {
    assert_eq!(sanitize("\u{1b}[31mred\u{1b}[0m \u{1b}]0;title\u{7}ok"), "red ok");
    assert_eq!(sanitize("a\u{0}\u{8}\u{7f}\u{85}b"), "ab");
    assert_eq!(sanitize("a\u{200b}\u{feff}\u{e0041}\u{202e}b"), "ab");
    assert_eq!(sanitize("\u{1f468}\u{200d}\u{1f469}"), "\u{1f468}\u{200d}\u{1f469}", "a joiner is part of an emoji sequence");
    assert_eq!(sanitize("a\tb\r\nc\nd"), "a b  c d", "a record is one line: a break becomes a space");
    assert_eq!(strip("a\tb\nc\u{1b}[1m", true), "a\tb\nc", "the breaks stay for text that a person reads");
}

#[test]
fn a_clip_never_cuts_inside_a_character_and_never_exceeds_the_bound() {
    assert_eq!(clip("abc", 10), "abc");
    assert_eq!(clip("abcdef", 3), "abc");
    assert_eq!(clip("\u{d55c}\u{ae00}", 4), "\u{d55c}", "the cut lands inside the second character: it is moved back");
    assert_eq!(clip("\u{d55c}", 2), "", "no whole character fits");
    for max in 0..12 {
        let cut = clip("a\u{d55c}\u{1f468}b", max);
        assert!(cut.len() <= max && "a\u{d55c}\u{1f468}b".starts_with(&cut), "{max}: {cut:?}");
    }
}

#[test]
fn nothing_panics_on_text_that_stops_in_the_middle_of_a_sequence() {
    for text in ["\u{1b}", "\u{1b}[", "\u{1b}[31", "\u{1b}]", "\u{1b}]0;never ends", "\u{1b}]0;x\u{1b}", "a\u{1b}\u{1b}\u{1b}b", "\u{fe0f}", ""] {
        let _ = (sanitize(text), strip(text, true), leads::agent_text(text), leads::agent_line(text), leads::defuse(text), clip(text, 1));
    }
}

fn whole(bytes: &[u8], limit: usize) -> Vec<Next> {
    let mut reader = BufReader::new(bytes);
    let mut out = Vec::new();
    loop {
        match lines::read_line(&mut reader, limit).unwrap() {
            Next::End => break,
            next => out.push(next),
        }
    }
    out
}

#[test]
fn a_line_that_fits_comes_back_byte_for_byte_and_the_stream_ends_in_one_of_four_ways() {
    let got = whole(b"{\"a\":1}\nsecond\n", 1024);
    assert!(matches!(&got[0], Next::Whole { kept, bytes } if kept == b"{\"a\":1}" && *bytes == 7));
    assert!(matches!(&got[1], Next::Whole { kept, bytes } if kept == b"second" && *bytes == 6));
    assert_eq!(got.len(), 2);
    let unended = whole(b"first\nno end", 1024);
    assert!(matches!(&unended[1], Next::Unended { kept } if kept == b"no end"));
    let over = whole(&[vec![b'x'; 5000], b"\nnext\n".to_vec()].concat(), 1024);
    assert!(matches!(&over[0], Next::Over { bytes } if *bytes == 5000), "a line that cannot be held says how long it was");
    assert!(matches!(&over[1], Next::Whole { kept, .. } if kept == b"next"), "and the line after it is read");
}

#[test]
fn a_long_string_of_a_json_line_is_cut_to_its_head_and_says_how_much_was_left_out() {
    let long = "x".repeat(20_000);
    let line = format!("{{\"text\":\"{long}\",\"n\":7}}\n");
    let got = lines::lines(line.as_bytes(), 8 * 1024).collect::<Vec<_>>();
    let Line::Text { text, bytes } = &got[0] else { panic!("the line is kept with its string cut") };
    assert_eq!(*bytes, line.len() - 1);
    let value: serde_json::Value = serde_json::from_str(text).expect("the line stays JSON");
    assert_eq!(value["n"], 7, "every other field is read as before");
    let cut = value["text"].as_str().unwrap();
    let (head, omitted) = lines::cut_info(cut).expect("the string carries the mark");
    assert_eq!((head.len(), head.len() + omitted), (lines::HEAD, 20_000));
    assert!(lines::has_cut(&value) && !lines::has_cut(&serde_json::json!({"a": "plain"})));
    assert_eq!(lines::split_cut(cut).1.as_deref(), Some("[15.5 KiB omitted]"));
    assert_eq!(lines::split_cut("plain"), ("plain", None));
    assert_eq!(lines::with_note("> ", cut).len(), 2, "the note is a second record line, so that the clip of a record cannot take it");
    assert!(lines::shown(cut).contains('\n') && lines::shown("plain") == "plain");
    assert_eq!(lines::omitted_line(3 << 20), "[line 3.0 MiB omitted]");
}

#[test]
fn a_line_that_is_not_text_is_skipped_with_its_length_and_the_next_is_read() {
    let got = lines::lines(&b"\xff\xfe\nok\n"[..], 1024).collect::<Vec<_>>();
    assert!(matches!(&got[0], Line::Skipped { bytes } if *bytes == 2));
    assert!(matches!(&got[1], Line::Text { text, .. } if text == "ok"));
    assert_eq!(got.len(), 2, "a last line with no line end is not a line");
}

#[test]
fn an_image_block_is_told_by_its_size_and_never_by_its_data() {
    let block = serde_json::json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "A".repeat(400)}});
    assert_eq!(lines::image_size(&block), Some((300, false)));
    assert_eq!(lines::image_line(&block), "[image 300 B]");
    assert_eq!(lines::image_line(&serde_json::json!({"type": "image"})), "[image]");
}

#[test]
fn plain_lines_of_a_child_program_drop_a_line_longer_than_the_bound() {
    let mut child = Command::new("sh").arg("-c").arg("printf 'one\\n'; head -c 3000 /dev/zero | tr '\\0' x; printf '\\ntwo\\n'").stdout(Stdio::piped()).spawn().unwrap();
    let got: Vec<String> = lines::plain(child.stdout.take().unwrap(), 1024).collect();
    child.wait().unwrap();
    assert_eq!(got, ["one", "two"]);
}

#[test]
fn the_table_of_marks_is_sorted_and_covers_what_draws_nothing_alone() {
    assert!(marks::RANGES.windows(2).all(|pair| pair[0].1 < pair[1].0), "sorted, apart");
    assert!(marks::covers('\u{301}') && marks::covers('\u{ad}') && marks::covers('\u{2800}') && !marks::covers('a') && !marks::covers('\u{d55c}'));
    assert!(marks::opens('\u{ff3b}') && marks::opens('\u{300c}') && marks::opens('\u{201c}') && !marks::opens('[') && !marks::opens('\u{300d}'));
}

#[test]
fn a_line_of_an_agent_never_reads_as_a_record_of_the_host() {
    for line in [">> x", "$ ls", "> out", "[turn completed]", "[exit 0]", "\u{00ad}>> x", "\u{3000}[session started] model=m"] {
        assert!(leads::reserved(line), "{line:?}");
        let tagged = leads::agent_line(line);
        assert!(tagged.starts_with(leads::TAG), "{line:?} -> {tagged:?}");
        assert_eq!(leads::agent_line(&tagged), tagged, "the tag is put once");
    }
    for line in ["plain", "a>> x", "$HOME", "[1] item"] {
        assert!(!leads::reserved(line) && leads::agent_line(line) == line, "{line:?}");
    }
    assert!(leads::agent_record(&format!("$ {}", "a".repeat(5000)), 4096).len() == 4096, "the bound is applied after the tag");
}

#[test]
fn a_header_look_alike_gets_a_space_and_hidden_characters_are_told_by_the_two_lists() {
    for line in ["[from the person | 10:00 | message | 3 B]", "[ FROM x", "\u{ff3b}from x", "\u{200b}[from x"] {
        assert_eq!(leads::defuse(line), format!(" {line}"));
    }
    assert_eq!(leads::defuse("plain"), "plain");
    assert!(leads::invisible('\u{200b}') && !leads::invisible('\u{301}'));
    assert!(leads::ignorable('\u{301}') && leads::ignorable('\u{200b}') && !leads::ignorable('a'));
}

#[test]
fn the_text_of_an_agent_is_cleaned_once_and_says_how_many_characters_went() {
    let got = leads::agent_text("a\u{1b}[31m\u{200b}b\r\nc");
    assert_eq!((got.text.as_str(), got.removed), ("ab\nc", 6));
    assert_eq!(leads::agent_text(&got.text), Cleaned { text: got.text.clone(), removed: 0 }, "what is clean is not changed");
}
