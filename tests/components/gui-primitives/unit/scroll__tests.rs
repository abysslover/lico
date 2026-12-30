use super::*;

const LH: f32 = 20.0;

fn rec(key: Key, text: &str, row: usize, rows: usize, ext: Option<(i32, i32)>) -> LineRec {
    let top = row as f32 * LH;
    LineRec { key, role: 0, text: text.into(), top, bottom: top + rows as f32 * LH, rows, ext: ext.map_or(Extent::EMPTY, |(a, b)| Extent { top: a, bottom: b, left: 100 }) }
}

/// A header, lines `first..first+n` of one row each and a prompt, glyphs reaching 2 rows beyond their box at most.
fn frame(first: i64, n: usize) -> Composed {
    let mut lines = vec![rec(Key::Header, "head", 0, 1, Some((2, 18)))];
    for i in 0..n {
        let row = 1 + i;
        lines.push(rec(Key::Transcript(first + i as i64), &format!("line {}", first + i as i64), row, 1, Some((row as i32 * 20 + 2, row as i32 * 20 + 18))));
    }
    lines.push(rec(Key::Prompt, "> ", 1 + n, 1, Some(((1 + n) as i32 * 20 + 2, (1 + n) as i32 * 20 + 18))));
    Composed { width: 800, height: 600, scale: 1.0, fonts: 1, list_w: 90, top: 0, hint_y: 580, corner: 0, overlay: Overlay::default(), lines }
}

fn now(c: &Composed) -> Now<'_> {
    Now { allowed: true, age: 1, row_height: LH, composed: c }
}

#[test]
fn a_frame_whose_lines_moved_up_by_two_rows_keeps_the_rows_between_the_header_and_the_prompt() {
    let (old, new) = (frame(10, 20), frame(12, 20));
    let shift = decide(Some(&old), &now(&new)).expect("a shift");
    assert_eq!(shift.dy, -40);
    assert_eq!(shift.kept, 1..19, "the new lines 12..29 are the old lines 12..29");
    // the dropped lines reach row 58 and the new header reaches row 18 (58 in old rows), so the kept rows start at the box of line 12 (60);
    // the old prompt starts at row 422 but the last kept line's box ends at 420
    assert_eq!(shift.lo, 60);
    assert_eq!(shift.hi, 420);
    assert_eq!(shift.cleared(600), vec![(0, 20), (380, 600)]);
}

#[test]
fn a_frame_with_new_lines_only_at_the_bottom_moves_nothing() {
    let (old, new) = (frame(10, 10), frame(10, 12));
    let shift = decide(Some(&old), &now(&new)).expect("a shift");
    assert_eq!(shift.dy, 0);
    assert_eq!(shift.kept, 1..11);
}

#[test]
fn every_frame_that_is_not_a_shift_names_why() {
    let old = frame(10, 20);
    let expect = |new: &Composed, age: u8, allowed: bool, cause: Cause| {
        let result = decide(Some(&old), &Now { allowed, age, row_height: LH, composed: new });
        assert_eq!(result.err(), Some(cause));
    };
    let base = frame(12, 20);
    assert_eq!(decide(None, &now(&base)).err(), Some(Cause::First));
    expect(&base, 1, false, Cause::Disabled);
    expect(&base, 0, true, Cause::BufferAge);
    expect(&base, 2, true, Cause::BufferAge);
    let mut c = base.clone();
    c.width = 801;
    expect(&c, 1, true, Cause::Size);
    let mut c = base.clone();
    c.scale = 2.0;
    expect(&c, 1, true, Cause::Scale);
    let mut c = base.clone();
    c.fonts = 2;
    expect(&c, 1, true, Cause::Fonts);
    for (set, cause) in [
        (Overlay { menu: true, ..Default::default() }, Cause::Menu),
        (Overlay { selection: true, ..Default::default() }, Cause::Selection),
        (Overlay { search: true, ..Default::default() }, Cause::Search),
        (Overlay { panel: true, ..Default::default() }, Cause::Panel),
        (Overlay { approval: true, ..Default::default() }, Cause::Approval),
        (Overlay { preedit: true, ..Default::default() }, Cause::Preedit),
        (Overlay { scrollback: true, ..Default::default() }, Cause::Scrollback),
    ] {
        let mut c = base.clone();
        c.overlay = set;
        expect(&c, 1, true, cause); // opening
        let mut o = old.clone();
        o.overlay = set;
        assert_eq!(decide(Some(&o), &now(&base)).err(), Some(cause), "closing"); // closing
    }
    let mut c = base.clone();
    c.lines[3].text = "line 14, changed".into();
    expect(&c, 1, true, Cause::LineChanged);
    expect(&frame(40, 20), 1, true, Cause::NothingInCommon);
    let mut c = base.clone();
    c.lines[2].rows = 2;
    expect(&c, 1, true, Cause::LineChanged);
    assert_eq!(decide(Some(&old), &Now { allowed: true, age: 1, row_height: 21.3, composed: &base }).err(), Some(Cause::RowHeight));
    let mut o = old.clone();
    o.lines[4].ext.left = 50; // a glyph in the list column
    assert_eq!(decide(Some(&o), &now(&base)).err(), Some(Cause::Overhang));
}

#[test]
fn a_dropped_line_that_reaches_into_a_kept_row_makes_that_row_be_drawn_again() {
    let mut old = frame(10, 20);
    old.lines[2].ext = Extent { top: 40, bottom: 75, left: 100 }; // line 11 (dropped) reaches 15 rows into line 13's box... (box 60..80)
    let new = frame(12, 20);
    let shift = decide(Some(&old), &now(&new)).expect("a shift");
    assert_eq!(shift.lo, 75, "the row 75 is the first that no dropped line touched");
}

#[test]
fn the_old_prompt_and_the_new_header_both_limit_the_kept_rows() {
    let mut old = frame(10, 20);
    let last = old.lines.len() - 1;
    old.lines[last].ext.top = 395; // the prompt's tall glyph reaches up into the last line
    let mut new = frame(12, 20);
    new.lines[0].ext.bottom = 30; // a new header with a descender: 30 + 40 in old rows
    let shift = decide(Some(&old), &now(&new)).expect("a shift");
    assert_eq!(shift.hi, 395);
    assert_eq!(shift.lo, 70);
}
