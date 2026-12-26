//! Public contract of `lico-markdown`: what a window may ask of a Markdown text.

use lico_markdown::{page, Ground, Ink, Page};

fn one(_: char) -> usize {
    1
}

#[test]
fn a_text_becomes_rows_with_words_that_have_a_style() {
    let p = page("# Plan\n\nRead **this** [first](a.md#top).\n\n- one\n\n> said\n\n```\ncode\n```\n", 60, one);
    let head = &p.rows[0];
    assert_eq!((head.text(one).as_str(), head.large, head.under, head.pieces[0].style.ink), ("Plan", 130, true, Ink::Head(1)));
    assert!(p.rows.iter().flat_map(|r| &r.pieces).any(|x| x.text == "this" && x.style.bold));
    let link = p.rows.iter().flat_map(|r| &r.pieces).find_map(|x| x.style.link).expect("a link");
    assert_eq!(p.links[link], "a.md#top");
    assert!(p.rows.iter().any(|r| r.bars == [0]) && p.rows.iter().any(|r| r.ground == Ground::Code));
}

#[test]
fn a_place_in_the_text_is_found_after_another_layout() {
    let text = "one two three four five six seven\n\nlast";
    let (wide, narrow) = (page(text, 80, one), page(text, 16, one));
    assert!(narrow.rows.len() > wide.rows.len());
    for p in [&wide, &narrow] {
        assert_eq!(p.rows[p.row_of(2)].text(one), "last");
        assert!(p.rows.windows(2).all(|r| r[0].line <= r[1].line));
    }
    assert_eq!(Page::default().row_of(3), 0);
}
