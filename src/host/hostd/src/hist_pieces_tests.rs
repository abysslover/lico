//! Tests of the pieces of a long record in the index (`hist_pieces.rs`): the word the manifest has for a piece, what a run of pieces must be, which pieces keep their text and which are named.

use super::*;
use crate::hist_corpus::Stamp;

fn stamp(handle: &str) -> Stamp {
    Stamp { handle: handle.to_string(), size: 7, mtime_ns: 9 }
}

fn piece(handle: &str, k: u8, of: u8) -> Doc {
    Doc { stamp: stamp(handle), kind: Kind::Piece { k, of, text: true } }
}

fn plain(handle: &str, kind: Kind) -> Doc {
    Doc { stamp: stamp(handle), kind }
}

#[test]
fn a_piece_has_the_word_the_manifest_writes_for_it_and_no_other_word_is_a_piece() {
    assert_eq!(token(0, 2, true), "p0/2");
    assert_eq!(token(63, 64, false), "P63/64");
    assert_eq!(parse_token("p0/2"), Some(Kind::Piece { k: 0, of: 2, text: true }));
    assert_eq!(parse_token("P63/64"), Some(Kind::Piece { k: 63, of: 64, text: false }));
    assert_eq!(parse_token("p0/1"), Some(Kind::Piece { k: 0, of: 1, text: true }), "a record of one piece is the least there is");
    for word in ["", "p", "p/2", "p0/", "p0", "q0/2", "t", "p2/2", "p0/0", "p0/65", "p0/256", "p+0/2", "p00/2", "p0/02", "p-1/2", "P 0/2", "p0/2 ", "p0/2/3"] {
        assert_eq!(parse_token(word), None, "{word:?}");
    }
}

#[test]
fn the_pieces_of_a_unit_are_whole_runs_that_begin_at_the_first_piece_and_end_at_the_last() {
    let run = |handle: &str, of: u8| (0..of).map(|k| piece(handle, k, of)).collect::<Vec<_>>();
    let join = |parts: Vec<Vec<Doc>>| parts.into_iter().flatten().collect::<Vec<_>>();
    assert!(runs_whole(&[]) && runs_whole(&[plain("a", Kind::Text), plain("b", Kind::Long)]), "a unit with no pieces has no run to be cut");
    assert!(runs_whole(&run("a", 3)));
    assert!(runs_whole(&join(vec![vec![plain("x", Kind::Text)], run("a", 2), vec![plain("y", Kind::Big)], run("b", 1), run("c", 4)])), "runs, one after the other, with other documents between them");
    let mut cut = run("a", 3);
    cut.pop();
    assert!(!runs_whole(&cut), "the last piece is not there");
    assert!(!runs_whole(&run("a", 3)[1..]), "a run that does not begin at the first piece");
    let mut swapped = run("a", 3);
    swapped.swap(1, 2);
    assert!(!runs_whole(&swapped), "the pieces are not in their order");
    let mut mixed = run("a", 3);
    mixed[1] = piece("b", 1, 3);
    assert!(!runs_whole(&mixed), "a piece of another conversation inside the run");
    let mut other_size = run("a", 3);
    other_size[2].stamp.size += 1;
    assert!(!runs_whole(&other_size), "a piece of the same handle whose record is not the one of the others");
    let mut said = run("a", 3);
    said[2] = piece("a", 2, 4);
    assert!(!runs_whole(&said), "a piece that says another number of pieces");
    let mut broken = run("a", 3);
    broken.insert(1, plain("a", Kind::Text));
    assert!(!runs_whole(&broken), "another kind of document inside the run");
    assert!(!runs_whole(&join(vec![run("a", 2), run("a", 3)[2..].to_vec()])), "the first piece of a run missing after a whole one");
}

#[test]
fn the_conversation_is_covered_at_its_first_piece_which_knows_how_many_documents_it_has() {
    assert_eq!((group_len(&piece("a", 0, 5)), group_len(&piece("a", 1, 5)), group_len(&plain("a", Kind::Text))), (5, 1, 1));
    assert_eq!((is_later(&piece("a", 0, 5)), is_later(&piece("a", 4, 5)), is_later(&plain("a", Kind::Big))), (false, true, false));
}

#[test]
fn the_newest_pieces_have_their_text_first_and_a_piece_that_says_too_much_has_none() {
    let some = |n: usize| Some(vec![b'x'; n]);
    let lens = |texts: &[Option<Vec<u8>>]| texts.iter().map(|t| t.as_ref().map(Vec::len)).collect::<Vec<_>>();
    assert_eq!(lens(&bound(vec![some(5), None, some(0), some(7)])), [Some(5), None, Some(0), Some(7)], "what fits is kept as it is, and a piece with no text stays so");
    let half = PIECES_TEXT / 2;
    assert_eq!(lens(&bound(vec![some(half), some(half), some(half)])), [None, Some(half), Some(half)], "the oldest piece gives its text up when the text of the conversation is over the bound");
    assert_eq!(lens(&bound(vec![some(DOC_BYTES), some(DOC_BYTES - 3), some(7)])), [None, Some(DOC_BYTES - 3), Some(7)], "a piece that would take the text past the bound has none, however little it passes it by");
    assert_eq!(lens(&bound(vec![some(DOC_BYTES + 1), some(3)])), [None, Some(3)], "a text longer than a document is no text");
    assert_eq!(bound(Vec::new()), Vec::<Option<Vec<u8>>>::new());
}

#[test]
fn the_pieces_a_search_is_named_are_the_ones_whose_documents_the_words_name() {
    let wanted: HashSet<usize> = [3, 5, 6, 9].into_iter().collect();
    assert_eq!(named(3, 4, &wanted), 0b1101, "pieces 0, 2 and 3 of the four documents from 3 (3, 5 and 6 are named; 4 is not; 9 is another conversation's)");
    assert_eq!(named(7, 2, &wanted), 0, "none of its documents is named");
    assert_eq!(named(0, 64, &(0..64).collect()), u64::MAX, "all sixty-four");
}
