//! The small changes the measure of `solid.rs` tries in a source: swaps of a comparison, of `&&` and `||`, of `true` and `false`, of `+` and `-`, of an `if !`, of
//! `is_some`/`is_none`, `is_ok`/`is_err`, `is_empty`, of a bare `return;` and of `continue;`/`break;`, outside test code, comments and strings.

use crate::sha256;
use crate::solid_surface::{blanked, kinds, Kind};

/// A name, what is looked for, what stands there instead. A `\b` at an end of what is looked for: a word ends there.
pub const SWAPS: [(&str, &str, &str); 23] = [
    ("eq", "==", "!="), ("ne", "!=", "=="), ("le", "<=", ">"), ("ge", ">=", "<"), ("lt", " < ", " >= "), ("gt", " > ", " <= "),
    ("and", "&&", "||"), ("or", " || ", " && "), ("true", r"\btrue\b", "false"), ("false", r"\bfalse\b", "true"),
    ("plus", " + ", " - "), ("minus", " - ", " + "), ("plus_eq", " += ", " -= "), ("minus_eq", " -= ", " += "), ("not", r"\bif !", "if "),
    ("some", ".is_some()", ".is_none()"), ("none", ".is_none()", ".is_some()"), ("ok", ".is_ok()", ".is_err()"), ("err", ".is_err()", ".is_ok()"),
    ("empty", ".is_empty()", ".len() > 0"), ("return", r"\breturn;", "{}"), ("continue", r"\bcontinue;", "break;"), ("break", r"\bbreak;", "continue;"),
];
/// A line that begins so is a declaration or a check, and is not changed.
pub const NOT_CHANGED: [&str; 14] = [
    "#[", "#![", "use ", "pub use ", "pub(crate) use ", "mod ", "pub mod ", "const ", "pub const ", "pub(crate) const ", "static ", "pub static ", "debug_assert", "assert",
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Change {
    /// From 1.
    pub line: usize,
    pub kind: &'static str,
    /// In characters, from 0.
    pub column: usize,
    pub old: String,
    pub new: &'static str,
}

impl Change {
    /// The source with this change made in it.
    pub fn made_in(&self, text: &str) -> String {
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let line: Vec<char> = lines[self.line - 1].chars().collect();
        let after = self.column + self.old.chars().count();
        lines[self.line - 1] = line[..self.column].iter().copied().chain(self.new.chars()).chain(line[after..].iter().copied()).collect();
        lines.join("\n")
    }
}

fn word(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || *c == '_')
}

/// Where `pattern` stands first in the line, and what stands there.
fn found_in(line: &[char], pattern: &str) -> Option<(usize, String)> {
    let (begins, pattern) = pattern.strip_prefix(r"\b").map_or((false, pattern), |rest| (true, rest));
    let (ends, pattern) = pattern.strip_suffix(r"\b").map_or((false, pattern), |rest| (true, rest));
    let looked_for: Vec<char> = pattern.chars().collect();
    let at = (0..=line.len().checked_sub(looked_for.len())?).find(|&at| {
        let after = at + looked_for.len();
        line[at..after] == looked_for[..] && !(begins && at > 0 && word(line.get(at - 1))) && !(ends && word(line.get(after)))
    })?;
    Some((at, pattern.to_string()))
}

/// Does the line hold the word `fn` with a space after it, and end with `;`.
fn only_told(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    line.trim_end().ends_with(';') && (0..chars.len()).any(|i| chars[i..].starts_with(&['f', 'n']) && !(i > 0 && word(chars.get(i - 1))) && chars.get(i + 2).is_some_and(|c| c.is_whitespace()))
}

/// The small changes of a source, one for each kind a line of code outside the tests holds.
pub fn changes(text: &str) -> Result<Vec<Change>, String> {
    let mut found = Vec::new();
    for (no, (kind, line)) in kinds(text)?.into_iter().zip(blanked(text, false).split('\n')).enumerate() {
        if kind == Kind::Tests || NOT_CHANGED.iter().any(|begins| line.trim_start().starts_with(begins)) || only_told(line) {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        for (name, pattern, new) in SWAPS {
            if let Some((column, old)) = found_in(&chars, pattern) {
                found.push(Change { line: no + 1, kind: name, column, old, new });
            }
        }
    }
    Ok(found)
}

/// A text as JSON writes it in plain ASCII.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ' '..='\u{7f}' => out.push(c),
            _ => c.encode_utf16(&mut [0; 2]).iter().for_each(|unit| out.push_str(&format!("\\u{unit:04x}"))),
        }
    }
    out.push('"');
    out
}

/// For each change of `found` the name of its place: the hash of how many lines of the promise stand before it, of the function it stands in (its head line and its
/// whole body, to the character; outside the functions its own line), of where in that text it is and of what is swapped.
pub fn names(text: &str, found: &[Change]) -> Result<Vec<String>, String> {
    let (kind, bare, lines) = (kinds(text)?, blanked(text, true), text.split('\n').collect::<Vec<_>>());
    let (mut before, mut seen) = (Vec::new(), 0);
    for (kind, line) in kind.iter().zip(bare.split('\n')) {
        before.push(seen);
        seen += usize::from(*kind == Kind::Promise && !line.trim().is_empty());
    }
    let mut block: Vec<(usize, usize)> = (0..lines.len()).map(|i| (i, i)).collect();
    let mut i = 0;
    while i < lines.len() {
        if kind[i] != Kind::Bodies {
            i += 1;
            continue;
        }
        let first = i;
        while i < lines.len() && kind[i] == Kind::Bodies {
            i += 1;
        }
        block[first..i].fill((first.saturating_sub(1), i - 1));
    }
    let named = |change: &Change| {
        let (first, last) = block[change.line - 1];
        let held = lines[first..=last].iter().map(|line| quoted(line)).collect::<Vec<_>>().join(", ");
        let said = format!("[{}, [{held}], {}, {}, {}, {}, {}]", before[first], change.line - 1 - first, quoted(change.kind), change.column, quoted(&change.old), quoted(change.new));
        sha256::hex(said.as_bytes())[..32].to_string()
    };
    Ok(found.iter().map(named).collect())
}
