//! A terminal kept as bytes is the same terminal again, wherever the stream was cut, and bytes that are not one are refused or give a valid one.

mod common;
use common::*;
use lico_vt::Term;

fn stream() -> Vec<u8> {
    let mut s = String::from("\x1b]0;제목\x07\x1b[?2004h\x1b[?1002h\x1b[1;31mred \x1b[38;2;10;20;30;48;5;200mcolour\x1b[0m 한글 😀\r\n");
    for i in 0..12 {
        s += &format!("line {i} {}\r\n", "가나".repeat(i));
    }
    s += "\x1b7\x1b[2;4r\x1b(0lqk\x0e\x1b[?6h\x1b[6n\x1bH\x1b[?1049h on the other screen \x1b[4:3m\x1bPskipped\x1b\\\x07\x1b[?1049l\x1b8 the end \x1b[5";
    s.into_bytes()
}

#[test]
fn a_terminal_kept_at_any_byte_goes_on_as_if_it_was_never_kept() {
    let bytes = stream();
    for (cols, rows) in [(1, 1), (7, 4), (40, 6)] {
        let mut whole = term(cols, rows);
        bytes.iter().for_each(|b| whole.feed(&[*b]));
        for cut in 0..bytes.len() {
            let mut before = term(cols, rows);
            bytes[..cut].iter().for_each(|b| before.feed(&[*b]));
            let words = before.keep();
            let mut after = Term::kept(&words).unwrap_or_else(|| panic!("cut at {cut} of {cols}x{rows}"));
            assert!(after.keep() == words, "cut at {cut}");
            bytes[cut..].iter().for_each(|b| after.feed(&[*b]));
            assert!(after.keep() == whole.keep(), "cut at {cut} of {cols}x{rows}");
            assert_eq!((after.view(0), after.view(usize::MAX), after.title(), after.bells()), (whole.view(0), whole.view(usize::MAX), whole.title(), whole.bells()));
        }
    }
}

#[test]
fn bytes_that_are_no_terminal_are_refused_and_changed_ones_never_break_it() {
    let mut one = term(9, 3);
    one.feed(&stream());
    let words = one.keep();
    assert!(Term::kept(b"").is_none() && Term::kept(b"LVT2").is_none());
    for cut in 0..words.len() {
        assert!(Term::kept(&words[..cut]).is_none(), "a part of {cut} bytes");
    }
    assert!(Term::kept(&[words.as_slice(), b"x"].concat()).is_none(), "nothing may follow");
    for at in 0..words.len() {
        for flip in [1u8, 0x80, 0xFF] {
            let mut other = words.clone();
            other[at] ^= flip;
            if let Some(mut taken) = Term::kept(&other) {
                taken.feed(&stream());
                taken.resize(5, 2);
                taken.feed(&stream());
                assert_eq!(taken.view(3).lines.len(), 2);
            }
        }
    }
}
