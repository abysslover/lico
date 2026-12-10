//! The address of a tab: how it is shown, the text that comes from outside, how a typed address is read and the field the person types it in (SPEC.md, the address part).

use super::*;

/// The address as the bar shows it while the bar does not have the keys (0.8.0): `https://` dropped (a person knows it; `http://` stays, it says something), and an address longer
/// than `max_chars` characters cut in the MIDDLE so that the host name (with its slash) and the end stay: `www.example.com/\u{2026}th/page.html`. The result is never longer than
/// `max_chars` characters; a width of 0 shows nothing and a width too small for more than a mark shows the start and the mark. Counted in characters, never cut inside one.
pub fn display_address(address: &str, max_chars: usize) -> String {
    let text = address.strip_prefix("https://").unwrap_or(address);
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let keep = max_chars - 1; // the mark takes one
    if keep < 4 {
        return chars[..keep].iter().collect::<String>() + "\u{2026}";
    }
    let host_end = chars.iter().position(|c| matches!(c, '/' | '?' | '#')).unwrap_or(chars.len());
    let head = (host_end + 1).min(keep - keep / 3);
    let tail = keep - head;
    chars[..head].iter().collect::<String>() + "\u{2026}" + &chars[chars.len() - tail..].iter().collect::<String>()
}

// ---- text from outside -----------------------------------------------------------------------------------------------------------------------------

pub(crate) fn hidden_format_char(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2028}' | '\u{2029}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{061C}' | '\u{FEFF}')
}

/// Text that a page or an engine gave, made safe to show: control, bidirectional-override and zero-width characters removed, cut at `max_chars` (the last of them `…`).
pub fn clean(text: &str, max_chars: usize) -> String {
    let kept: Vec<char> = text.chars().filter(|c| !c.is_control() && !hidden_format_char(*c)).collect();
    if kept.len() <= max_chars {
        kept.into_iter().collect()
    } else {
        kept[..max_chars.saturating_sub(1)].iter().collect::<String>() + "…"
    }
}

// ---- the address ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlError {
    Empty,
    TooLong,
    /// Not `http` or `https`.
    Scheme,
    /// A user name or password in the address.
    Credentials,
    Invalid,
}

fn scheme_like(text: &str) -> Option<&str> {
    let end = text.find(':')?;
    let head = &text[..end];
    let mut chars = head.chars();
    let first = chars.next()?;
    (first.is_ascii_alphabetic() && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))).then_some(head)
}

/// What a person typed as an `http` or `https` address, or why not. Without a scheme the text is taken as `https://` plus the text (`host:port` is not a scheme).
pub fn parse_address(typed: &str) -> Result<String, UrlError> {
    let text = typed.trim();
    if text.is_empty() {
        return Err(UrlError::Empty);
    }
    if text.chars().count() > MAX_URL {
        return Err(UrlError::TooLong);
    }
    if text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(UrlError::Invalid);
    }
    let (scheme, rest): (String, &str) = match scheme_like(text) {
        Some(head) => {
            let after = &text[head.len() + 1..];
            if let Some(rest) = after.strip_prefix("//") {
                (head.to_ascii_lowercase(), rest)
            } else {
                let port_part: &str = after.split(['/', '?', '#']).next().unwrap_or("");
                if !port_part.is_empty() && port_part.bytes().all(|b| b.is_ascii_digit()) {
                    ("https".to_string(), text) // host:port, not a scheme
                } else {
                    return Err(UrlError::Scheme);
                }
            }
        }
        None => ("https".to_string(), text),
    };
    if scheme != "http" && scheme != "https" {
        return Err(UrlError::Scheme);
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.contains('@') {
        return Err(UrlError::Credentials);
    }
    let (host, port): (&str, Option<&str>) = if let Some(inner) = authority.strip_prefix('[') {
        let close = inner.find(']').ok_or(UrlError::Invalid)?;
        let after = &inner[close + 1..];
        match after {
            "" => (&inner[..close], None),
            a if a.starts_with(':') => (&inner[..close], Some(&a[1..])),
            _ => return Err(UrlError::Invalid),
        }
    } else {
        match authority.rfind(':') {
            Some(i) => (&authority[..i], Some(&authority[i + 1..])),
            None => (authority, None),
        }
    };
    if host.is_empty() || host.chars().any(|c| matches!(c, '\\' | '<' | '>' | '"' | '{' | '}' | '|' | '^' | '`')) {
        return Err(UrlError::Invalid);
    }
    if let Some(p) = port {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u32>().map_or(true, |n| n > 65535) {
            return Err(UrlError::Invalid);
        }
    }
    Ok(format!("{scheme}://{rest}"))
}

/// The text field of the address row: characters, a cursor, and the pre-edit of an input method (shown at the cursor, not yet part of the text).
#[derive(Clone, Debug, Default)]
pub struct AddressField {
    text: String,
    cursor: usize,
    preedit: String,
}

pub(crate) fn no_control(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

impl AddressField {
    pub fn new() -> AddressField {
        AddressField::default()
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    /// The cursor, in characters.
    pub fn cursor(&self) -> usize {
        self.cursor
    }
    pub fn preedit(&self) -> &str {
        &self.preedit
    }
    fn byte_at(&self, chars: usize) -> usize {
        self.text.char_indices().nth(chars).map_or(self.text.len(), |(i, _)| i)
    }
    fn len(&self) -> usize {
        self.text.chars().count()
    }
    pub fn set_text(&mut self, text: &str) {
        self.text = no_control(text).chars().take(MAX_URL).collect();
        self.cursor = self.len();
        self.preedit.clear();
    }
    pub fn insert(&mut self, s: &str) {
        let room = MAX_URL.saturating_sub(self.len());
        let add: String = no_control(s).chars().take(room).collect();
        let at = self.byte_at(self.cursor);
        self.text.insert_str(at, &add);
        self.cursor += add.chars().count();
    }
    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            let (from, to) = (self.byte_at(self.cursor - 1), self.byte_at(self.cursor));
            self.text.replace_range(from..to, "");
            self.cursor -= 1;
        }
    }
    pub fn delete(&mut self) {
        if self.cursor < self.len() {
            let (from, to) = (self.byte_at(self.cursor), self.byte_at(self.cursor + 1));
            self.text.replace_range(from..to, "");
        }
    }
    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }
    pub fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.len());
    }
    pub fn home(&mut self) {
        self.cursor = 0;
    }
    pub fn end(&mut self) {
        self.cursor = self.len();
    }
    pub fn set_preedit(&mut self, s: &str) {
        self.preedit = no_control(s);
    }
    pub fn clear_preedit(&mut self) {
        self.preedit.clear();
    }
    /// An input method committed `s`: the pre-edit goes and `s` is inserted.
    pub fn commit(&mut self, s: &str) {
        self.preedit.clear();
        self.insert(s);
    }
    /// The text with the pre-edit at the cursor, as it is drawn.
    pub fn display(&self) -> String {
        let at = self.byte_at(self.cursor);
        format!("{}{}{}", &self.text[..at], self.preedit, &self.text[at..])
    }
}
