//! The shape of a name or a folder path: no control character, none that draws nothing or reorders what is drawn, and not too long; and the shape of
//! the id a program gives its session.

/// The longest folder path, in characters.
pub const MAX_PATH: usize = 1024;

/// Characters that are removed from provider text: controls, and those that draw nothing or reorder what is drawn, so that a line cannot look like another
/// one (a forged lead behind a zero-width space, a tag or a bidi override). U+200C and U+200D are kept on purpose: Persian and Indic scripts need the
/// non-joiner and the joiner, and an emoji sequence (family, flag, skin tone) is joined by U+200D; they draw nothing alone but never hide a lead.
pub fn dropped(code: u32) -> bool {
    code <= 8 || code == 0x0b || code == 0x0c || (0x0e..=0x1f).contains(&code) || (0x7f..=0x9f).contains(&code)
        || code == 0x061c || code == 0x200b || code == 0x200e || code == 0x200f || code == 0x2028 || code == 0x2029
        || (0x202a..=0x202e).contains(&code) || (0x2060..=0x2064).contains(&code) || (0x2066..=0x2069).contains(&code)
        || code == 0xfeff || (0xe0000..=0xe007f).contains(&code)
}

/// A character a name or a folder path never holds: a control character, or one that draws nothing or reorders text
/// (the list `dropped` removes from provider text), so a name read from a list cannot hide behind one.
pub fn refused_char(c: char) -> bool {
    c.is_control() || dropped(c as u32)
}

pub fn valid_path_shape(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= MAX_PATH && !text.chars().any(refused_char)
}

/// The id the program gave its session: letters, digits, dash and underscore, 64 at most, no leading dash (the same rule as the host applies when it keeps it).
pub fn valid_provider_session(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && !id.starts_with('-') && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
