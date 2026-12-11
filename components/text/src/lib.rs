//! The text of what the programs say, before it is shown or kept (`lico-text`, SPEC.md): clean untrusted text of escape sequences and control characters (`sanitize`, `strip`), cut it at a byte bound on
//! a character boundary (`clip`), read a program's output line by line with a bound (`lines`), tell a line of an agent from the host's own (`leads`, `marks`).

pub mod leads;
pub mod lines;
pub mod marks;

use lico_util::shape::dropped;

/// Remove terminal escape sequences and control characters from untrusted provider text; a tab or a line break becomes a space (a record is one line).
pub fn sanitize(text: &str) -> String {
    strip(text, false)
}

/// The same, but a tab and a line feed stay: the text of an agent that a person reads and a session receives (`leads::agent_text`).
pub fn strip(text: &str, keep_breaks: bool) -> String {
    // 1. OSC sequences: ESC ] ... (BEL | ESC \)
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\u{1b}' && chars.get(i + 1) == Some(&']') {
            let mut j = i + 2;
            let mut end = None;
            while j < chars.len() {
                if chars[j] == '\u{7}' {
                    end = Some(j + 1);
                    break;
                }
                if chars[j] == '\u{1b}' {
                    if chars.get(j + 1) == Some(&'\\') {
                        end = Some(j + 2);
                    }
                    break;
                }
                j += 1;
            }
            if let Some(e) = end {
                i = e;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    // 2. CSI sequences: ESC [ params intermediates final
    let chars = out;
    let mut out: Vec<char> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\u{1b}' && chars.get(i + 1) == Some(&'[') {
            let mut j = i + 2;
            while j < chars.len() && "0123456789;?".contains(chars[j]) {
                j += 1;
            }
            while j < chars.len() && (' '..='/').contains(&chars[j]) {
                j += 1;
            }
            if j < chars.len() && ('@'..='~').contains(&chars[j]) {
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    // 3. other two-character escapes, 4. control characters
    let chars = out;
    let mut result = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\u{1b}' && chars.get(i + 1).map_or(false, |n| ('@'..='_').contains(n)) {
            i += 2;
            continue;
        }
        let code = c as u32;
        if keep_breaks && (c == '\t' || c == '\n') {
            result.push(c);
        } else if c == '\t' || c == '\n' || c == '\r' {
            result.push(' '); // a record is one line: a line break inside it would forge a second record
        } else if !dropped(code) {
            result.push(c);
        }
        i += 1;
    }
    result
}

pub fn clip(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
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
}
