//! Query terms, character folding, snippet extraction, and secret redaction for conversation word search.
//!
//! A query is one to eight words. A saying or title is a hit only when it holds ALL the words, so that a longer query narrows.
//! Letters are compared by `fold` (each character to its lower case, one for one: Hangul and digits stay as they are), so a text
//! and a query are folded the same way and the place of a hit in the folded text is the place in the real one.

use std::borrow::Cow;

pub const MAX_QUERY: usize = 200;
pub const MAX_TERMS: usize = 8;
pub const MAX_TERM: usize = 64;
pub const DEFAULT_LIMIT: usize = 10;
pub const MAX_LIMIT: usize = 30;

// `open` flag of Linux (O_NOFOLLOW differs between x86_64 and aarch64), used by `hist_corpus`.
#[cfg(target_arch = "x86_64")]
pub(crate) const O_NOFOLLOW: i32 = 0o400000;
#[cfg(target_arch = "aarch64")]
pub(crate) const O_NOFOLLOW: i32 = 0o100000;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
compile_error!("the value of O_NOFOLLOW is not known for this architecture");

/// The words of a query: lower case, distinct, one to `MAX_TERMS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terms {
    words: Vec<String>,
}

/// A character in lower case, one for one (a character whose lower case is longer keeps its first character),
/// so that the place of a word in a folded text is the place in the real one.
fn fold_char(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The text with each character folded; ASCII text takes the quick way.
pub fn fold(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        if text.bytes().any(|b| b.is_ascii_uppercase()) { Cow::Owned(text.to_ascii_lowercase()) } else { Cow::Borrowed(text) }
    } else {
        Cow::Owned(text.chars().map(fold_char).collect())
    }
}

impl Terms {
    /// The words of `query`; `bad_request` for none, for more than `MAX_TERMS`, for a word over `MAX_TERM` characters,
    /// for a query over `MAX_QUERY` or one with a control character other than white space.
    pub fn parse(query: &str) -> Result<Terms, &'static str> {
        if query.chars().count() > MAX_QUERY || query.chars().any(|c| c.is_control() && !c.is_whitespace()) {
            return Err("bad_request");
        }
        let mut words: Vec<String> = Vec::new();
        for word in query.split_whitespace() {
            if word.chars().count() > MAX_TERM {
                return Err("bad_request");
            }
            let folded = fold(word).into_owned();
            if !words.contains(&folded) {
                words.push(folded);
            }
        }
        if words.is_empty() || words.len() > MAX_TERMS {
            return Err("bad_request");
        }
        Ok(Terms { words })
    }

    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// The mask of the words that `folded` (a text already folded) holds: bit `n` is word `n`.
    pub fn mask(&self, folded: &str) -> u8 {
        self.words.iter().enumerate().fold(0u8, |m, (n, w)| if folded.contains(w.as_str()) { m | (1 << n) } else { m })
    }

    /// The mask with every word in it.
    pub fn all(&self) -> u8 {
        if self.words.len() >= 8 { u8::MAX } else { (1u8 << self.words.len()) - 1 }
    }

    /// Whether `text` holds every word.
    pub fn in_all(&self, text: &str) -> bool {
        self.mask(&fold(text)) == self.all()
    }
}

/// A line as it is shown: on one line, no control character, at most `chars` characters (the cut is marked).
pub fn clean(text: &str, chars: usize) -> String {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).collect();
    match one.char_indices().nth(chars) {
        Some((end, _)) => format!("{}...", &one[..end]),
        None => one,
    }
}

/// The part of `text` around the first word of the query that is in it (about a third before, the rest after),
/// on one line, at most `chars` characters.
pub fn snippet(text: &str, terms: &Terms, chars: usize) -> String {
    let text = redact(text);
    let text = text.as_ref();
    let folded = fold(text);
    let at = terms.words.iter().filter_map(|w| folded.find(w.as_str())).min().unwrap_or(0);
    let first = folded[..at].chars().count(); // folded and real text have the same characters one for one
    let begin = first.saturating_sub(chars / 3);
    let part: String = text.chars().skip(begin).take(chars.saturating_mul(2)).collect();
    let line = clean(&part, chars);
    format!("{}{line}", if begin > 0 { "..." } else { "" })
}

/// The most lines of a private key block that `redact` hides when the line that ends it is not there.
const KEY_LINES: usize = 200;

/// The words that name a secret. A value that follows one of them is not shown and is not searched (see `redact`).
const SECRET_WORDS: [&str; 11] = ["secret", "token", "password", "passwd", "passphrase", "apikey", "api_key", "api-key", "credential", "private_key", "access_key"];

/// The text with the value of a secret taken out: where a word that names a secret is followed (after the rest of the name, quotes and blanks)
/// by `=` or `:`, the rest of that line is shown as `<hidden>`. A private key block is replaced with `<private key hidden>`.
pub fn redact(text: &str) -> Cow<'_, str> {
    let folded = fold(text);
    if SECRET_WORDS.iter().all(|w| !folded.contains(w)) && !text.contains("PRIVATE KEY") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut in_key = 0usize; // lines of a private key block seen so far (0: not inside one)
    for line in text.split_inclusive('\n') {
        let (body, end) = match line.strip_suffix('\n') {
            Some(body) => (body, "\n"),
            None => (line, ""),
        };
        if in_key > 0 {
            changed = true;
            in_key = if body.contains("-----END") || in_key >= KEY_LINES { 0 } else { in_key + 1 };
            continue;
        }
        if key_line(body) {
            (changed, in_key) = (true, 1);
            out.push_str("<private key hidden>");
            out.push_str(end);
            continue;
        }
        match hide_value(body) {
            Some(shown) => {
                changed = true;
                out.push_str(&shown);
            }
            None => out.push_str(body),
        }
        out.push_str(end);
    }
    if changed { Cow::Owned(out) } else { Cow::Borrowed(text) }
}

/// One line with its secret value taken out, or none when it has no such place.
fn hide_value(line: &str) -> Option<String> {
    let real: Vec<char> = line.chars().collect();
    let low: Vec<char> = fold(line).chars().collect(); // one character for one: the same places as in `real`
    for at in 0..low.len() {
        let Some(word) = SECRET_WORDS.iter().find(|w| w.chars().enumerate().all(|(k, c)| low.get(at + k) == Some(&c))) else { continue };
        let mut next = at + word.chars().count();
        while next < low.len() && (low[next].is_alphanumeric() || matches!(low[next], '_' | '-' | '.' | '\'' | '"' | '`') || low[next].is_whitespace()) {
            next += 1;
        }
        if matches!(low.get(next), Some('=' | ':')) {
            let kept: String = real[..=next].iter().collect();
            return Some(format!("{kept} <hidden>"));
        }
    }
    None
}

/// Whether a line is the first line of a private key block: five dashes and `BEGIN` with `PRIVATE KEY`.
pub fn key_line(line: &str) -> bool {
    line.contains("-----BEGIN") && line.contains("PRIVATE KEY")
}

/// The nanoseconds since the epoch at which a file changed.
pub fn changed_at(meta: &std::fs::Metadata) -> i64 {
    use lico_os::unix::fs::MetadataExt;
    meta.mtime().saturating_mul(1_000_000_000).saturating_add(meta.mtime_nsec())
}

#[cfg(test)]
#[path = "../../../tests/components/search/unit/bot_find_tests.rs"]
mod tests;
