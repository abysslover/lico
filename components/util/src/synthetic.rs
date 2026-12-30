//! Deterministic synthetic record payloads and text lines: pure functions of the sequence number. Test and measurement makers: production code does not import this module.

pub fn payload(seq: i64, size: usize) -> Vec<u8> {
    let mut state = (seq as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(0xD1B5_4A32_D192_ED03);
    let mut out = Vec::with_capacity(size + 8);
    while out.len() < size {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        out.extend_from_slice(&(z ^ (z >> 31)).to_le_bytes());
    }
    out.truncate(size);
    out
}

/// The words of the text workload. The standard one is mixed-script on purpose (a right-to-left word and a combining accent among them); the realistic one is
/// the same generator with those two words replaced by ordinary ones (an arrow and a check mark), so every line has the same shape and length.
const WORDS: [&str; 16] = [
    "the", "session", "reads", "파일을", "읽습니다", "안녕하세요", "漢字", "日本語", "שלום", "🙂", "e\u{301}", "fn main() {}", "let x = 42;", "--flag=value", "src/lib.rs:12", "완료",
];
const REALISTIC_WORDS: [&str; 16] = [
    "the", "session", "reads", "파일을", "읽습니다", "안녕하세요", "漢字", "日本語", "→", "🙂", "✓", "fn main() {}", "let x = 42;", "--flag=value", "src/lib.rs:12", "완료",
];

/// A line of text shaped like agent output: English, Korean, ideographs, Hebrew, an emoji, a
/// combining accent and some code, deterministic in the sequence number and about `size` bytes.
pub fn text_line(seq: i64, size: usize) -> String {
    line_of(&WORDS, seq, size)
}

/// The same lines with ordinary words where the standard ones have a right-to-left word and a combining accent: English, Korean, ideographs, symbols, emoji, code.
pub fn realistic_line(seq: i64, size: usize) -> String {
    line_of(&REALISTIC_WORDS, seq, size)
}

fn line_of(words: &[&str; 16], seq: i64, size: usize) -> String {
    let mut state = (seq as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(0xD1B5_4A32_D192_ED03);
    let mut out = format!("{seq:06} ");
    while out.len() < size {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        out.push_str(words[(state >> 60) as usize]);
        out.push(' ');
    }
    let mut end = out.len().min(size);
    while !out.is_char_boundary(end) {
        end -= 1;
    }
    out.truncate(end);
    out
}

#[cfg(test)]
#[path = "../../../tests/components/util/unit/synthetic__tests.rs"]
mod tests;
