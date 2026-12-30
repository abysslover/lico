use super::sanitize;

#[test]
fn invisible_and_reordering_characters_are_removed_but_the_joiners_stay() {
    // zero-width space, word joiner and the invisible operators, the byte order mark, tag characters, and the bidi controls
    let hidden = "\u{200b}\u{2060}\u{2061}\u{2062}\u{2063}\u{2064}\u{feff}\u{e0000}\u{e0041}\u{e007f}\u{061c}\u{200e}\u{200f}\u{202a}\u{202e}\u{2066}\u{2069}\u{2028}\u{2029}";
    assert_eq!(sanitize(&format!("a{hidden}b")), "ab");
    // a lead made visible only by what was removed from before it is a lead once cleaned
    assert_eq!(sanitize("\u{200b}\u{e0041}>> x"), ">> x");
    // U+200C and U+200D are kept: Persian and Indic scripts need the non-joiner and the joiner, and an emoji sequence (family, flag, skin tone) is joined by U+200D
    assert_eq!(sanitize("می\u{200c}خواهم 👨\u{200d}👩\u{200d}👧"), "می\u{200c}خواهم 👨\u{200d}👩\u{200d}👧");
}
