//! The words of a paragraph: bold, italic, struck, code and links.

use std::collections::HashMap;

/// What the letters stand for; the caller gives each its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Plain,
    /// A heading of this level, 1 to 6.
    Head(u8),
    Code,
    Link,
    /// Words of a quote.
    Quote,
    /// The mark of a list, and what is said beside the text.
    Mark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub ink: Ink,
    pub bold: bool,
    pub italic: bool,
    pub struck: bool,
    /// The number of the link in `Page::links`.
    pub link: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Word {
    Text(String, Style),
    /// A new line that the writer asked for.
    Break,
}

/// Links are named by a number; those that are defined elsewhere in the text (`[name]: address`) are looked up by their name.
#[derive(Default)]
pub(crate) struct Links {
    pub list: Vec<String>,
    index: HashMap<String, usize>,
    pub defined: HashMap<String, String>,
}

impl Links {
    fn number(&mut self, to: &str) -> usize {
        if let Some(&at) = self.index.get(to) {
            return at;
        }
        let at = self.list.len();
        self.list.push(to.to_string());
        self.index.insert(to.to_string(), at);
        at
    }
}

/// How deep words are looked for inside the words of a link.
const DEEP: usize = 4;
/// How many opened marks wait for the one that closes them; the oldest is a letter when there are more.
const BACK: usize = 32;

struct Sign {
    at: usize,
    what: char,
    count: usize,
}

pub(crate) fn words(text: &str, links: &mut Links) -> Vec<Word> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    run(&chars, Style::default(), links, 0, &mut out);
    out.retain(|w| !empty(w)); // (only here: `Sign::at` counts them)
    out
}

fn empty(word: &Word) -> bool {
    matches!(word, Word::Text(t, _) if t.is_empty())
}

fn is_mark(c: char) -> bool {
    c.is_ascii_punctuation()
}

/// For each `[` the place of its `]`, code left out. One walk, so that a text of open brackets costs no more than another.
fn brackets(chars: &[char]) -> HashMap<usize, usize> {
    let (mut open, mut pairs, mut i) = (Vec::new(), HashMap::new(), 0);
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 1,
            '[' => open.push(i),
            ']' => {
                if let Some(from) = open.pop() {
                    pairs.insert(from, i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    pairs
}

/// The runs of backticks by their length, for the end of a piece of code.
fn tick_runs(chars: &[char]) -> HashMap<usize, Vec<usize>> {
    let (mut found, mut i): (HashMap<usize, Vec<usize>>, usize) = (HashMap::new(), 0);
    while i < chars.len() {
        let n = chars[i..].iter().take_while(|c| **c == '`').count();
        if n > 0 {
            found.entry(n).or_default().push(i);
        }
        i += n.max(1);
    }
    found
}

fn run(chars: &[char], style: Style, links: &mut Links, deep: usize, out: &mut Vec<Word>) {
    let mut pairs: Option<HashMap<usize, usize>> = None;
    let mut ticks: Option<HashMap<usize, Vec<usize>>> = None;
    let mut signs: Vec<Sign> = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    macro_rules! flush {
        () => {
            if !text.is_empty() {
                out.push(Word::Text(std::mem::take(&mut text), style));
            }
        };
    }
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\n' => {
                flush!();
                out.push(Word::Break);
                i += 1;
            }
            '\\' if chars.get(i + 1).is_some_and(|n| is_mark(*n)) => {
                text.push(chars[i + 1]);
                i += 2;
            }
            '`' => {
                let n = chars[i..].iter().take_while(|c| **c == '`').count();
                let map = ticks.get_or_insert_with(|| tick_runs(chars));
                let end = map.get(&n).and_then(|at| at.get(at.partition_point(|p| *p <= i)));
                if let Some(end) = end {
                    flush!();
                    let inside: String = chars[i + n..*end].iter().map(|c| if *c == '\n' { ' ' } else { *c }).collect();
                    let trimmed = inside.strip_prefix(' ').and_then(|t| t.strip_suffix(' ')).filter(|t| !t.trim().is_empty()).unwrap_or(&inside);
                    out.push(Word::Text(trimmed.to_string(), Style { ink: Ink::Code, ..style }));
                    i = end + n;
                } else {
                    text.extend(std::iter::repeat_n('`', n));
                    i += n;
                }
            }
            '*' | '_' | '~' => {
                let n = chars[i..].iter().take_while(|x| **x == c).count();
                let (before, after) = (i.checked_sub(1).map_or(' ', |p| chars[p]), chars.get(i + n).copied().unwrap_or(' '));
                let mut opens = !after.is_whitespace() && (!is_mark(after) || before.is_whitespace() || is_mark(before) || !after.is_ascii());
                let mut closes = !before.is_whitespace();
                if c == '_' {
                    opens &= !before.is_alphanumeric();
                    closes &= !after.is_alphanumeric();
                }
                if c == '~' && n != 2 {
                    (opens, closes) = (false, false);
                }
                flush!();
                let left = if closes { close(&mut signs, out, c, n) } else { n };
                if left > 0 {
                    if opens {
                        if signs.len() == BACK {
                            signs.remove(0);
                        }
                        signs.push(Sign { at: out.len(), what: c, count: left });
                    }
                    out.push(Word::Text(std::iter::repeat_n(c, left).collect(), style));
                }
                i += n;
            }
            '!' | '[' if deep < DEEP && (c == '[' || chars.get(i + 1) == Some(&'[')) => {
                let from = i + usize::from(c == '!');
                let map = pairs.get_or_insert_with(|| brackets(chars));
                match map.get(&from).and_then(|to| target(chars, from, *to, links).map(|(url, end)| (*to, url, end))) {
                    Some((to, url, end)) => {
                        flush!();
                        let link = links.number(&url);
                        let inner = Style { ink: Ink::Link, link: Some(link), ..style };
                        let start = out.len();
                        if c == '!' {
                            let said: String = chars[from + 1..to].iter().collect();
                            let name = if said.trim().is_empty() { url.rsplit('/').next().unwrap_or(&url).to_string() } else { said };
                            out.push(Word::Text(format!("[{name}]"), inner));
                        } else {
                            run(&chars[from + 1..to], inner, links, deep + 1, out);
                        }
                        if out[start..].iter().all(empty) {
                            out.push(Word::Text(url, inner));
                        }
                        i = end;
                    }
                    None => {
                        text.push(c);
                        i += 1;
                    }
                }
            }
            '<' => {
                let end = chars[i..].iter().take(2000).position(|c| *c == '>').map(|n| i + n);
                let inside: String = end.map(|e| chars[i + 1..e].iter().collect()).unwrap_or_default();
                let tag = inside.trim_end_matches('/').trim().to_ascii_lowercase();
                if style.link.is_none() && !inside.contains(char::is_whitespace) && (address(&inside) || (inside.contains('@') && !inside.contains('/'))) {
                    flush!();
                    let link = links.number(&if address(&inside) { inside.clone() } else { format!("mailto:{inside}") });
                    out.push(Word::Text(inside, Style { ink: Ink::Link, link: Some(link), ..style }));
                    i = end.unwrap_or(i) + 1;
                } else if tag == "br" {
                    flush!();
                    out.push(Word::Break);
                    i = end.unwrap_or(i) + 1;
                } else {
                    text.push(c);
                    i += 1;
                }
            }
            '&' => {
                let (said, n) = entity(&chars[i..]);
                text.push(said);
                i += n;
            }
            'h' if style.link.is_none() && (i == 0 || !chars[i - 1].is_alphanumeric()) && starts(&chars[i..], &["https://", "http://"]) => {
                let mut end = i + chars[i..].iter().take_while(|c| !c.is_whitespace() && !"<>\"`|".contains(**c) && c.is_ascii()).count();
                while end > i && (".,;:!?'*_~]".contains(chars[end - 1]) || (chars[end - 1] == ')' && chars[i..end].iter().filter(|c| **c == ')').count() > chars[i..end].iter().filter(|c| **c == '(').count())) {
                    end -= 1;
                }
                flush!();
                let url: String = chars[i..end].iter().collect();
                let link = links.number(&url);
                out.push(Word::Text(url, Style { ink: Ink::Link, link: Some(link), ..style }));
                i = end;
            }
            _ => {
                text.push(c);
                i += 1;
            }
        }
    }
    flush!();
}

fn starts(chars: &[char], any: &[&str]) -> bool {
    any.iter().any(|s| s.chars().enumerate().all(|(i, c)| chars.get(i) == Some(&c)))
}

fn address(text: &str) -> bool {
    ["http://", "https://", "mailto:", "file://"].iter().any(|s| text.starts_with(s) && text.len() > s.len())
}

/// The mark `n` times `what` ends what was opened with it: the words between get the style. What is left of the marks is said.
fn close(signs: &mut Vec<Sign>, out: &mut [Word], what: char, mut n: usize) -> usize {
    while n > 0 {
        let Some(k) = signs.iter().rposition(|s| s.what == what) else { break };
        let used = if n >= 2 && signs[k].count >= 2 { 2 } else { 1 };
        for word in &mut out[signs[k].at + 1..] {
            if let Word::Text(_, style) = word {
                match (what, used) {
                    ('~', _) => style.struck = true,
                    (_, 2) => style.bold = true,
                    _ => style.italic = true,
                }
            }
        }
        signs[k].count -= used;
        n -= used;
        if let Some(Word::Text(mark, _)) = out.get_mut(signs[k].at) {
            *mark = std::iter::repeat_n(what, signs[k].count).collect();
        }
        signs.truncate(k + usize::from(signs[k].count > 0));
    }
    n
}

/// Where the link goes whose words stand between `from` and `to`, and the first character after it.
fn target(chars: &[char], from: usize, to: usize, links: &Links) -> Option<(String, usize)> {
    let named = |name: &str| links.defined.get(&key(name)).cloned();
    match chars.get(to + 1) {
        Some('(') => {
            let (mut depth, mut end) = (0usize, None);
            for (n, c) in chars[to + 1..].iter().take(4000).enumerate() {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    end = Some(to + 1 + n);
                    break;
                }
            }
            let end = end?;
            let inside: String = chars[to + 2..end].iter().collect();
            let inside = inside.trim();
            let url = match inside.strip_prefix('<').and_then(|t| t.split_once('>')) {
                Some((url, _)) => url,
                None => inside.split_once([' ', '\n']).filter(|(_, rest)| rest.trim_start().starts_with(['"', '\'', '('])).map_or(inside, |(url, _)| url),
            };
            Some((url.to_string(), end + 1))
        }
        Some('[') => {
            let end = to + 2 + chars[to + 2..].iter().take(1000).position(|c| *c == ']')?;
            let name: String = chars[to + 2..end].iter().collect();
            let name = if name.trim().is_empty() { chars[from + 1..to].iter().collect() } else { name };
            Some((named(&name)?, end + 1))
        }
        _ if to - from < 1000 => Some((named(&chars[from + 1..to].iter().collect::<String>())?, to + 1)),
        _ => None,
    }
}

pub(crate) fn key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn entity(chars: &[char]) -> (char, usize) {
    let Some(n) = chars.iter().take(12).position(|c| *c == ';') else { return ('&', 1) };
    let name: String = chars[1..n].iter().collect();
    let number = name.strip_prefix('#').and_then(|d| d.strip_prefix(['x', 'X']).map_or_else(|| d.parse().ok(), |h| u32::from_str_radix(h, 16).ok()));
    let said = match name.as_str() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        "copy" => Some('\u{a9}'),
        "hellip" => Some('\u{2026}'),
        "ndash" => Some('\u{2013}'),
        "mdash" => Some('\u{2014}'),
        "rarr" => Some('\u{2192}'),
        _ => number.and_then(char::from_u32).filter(|c| !c.is_control()),
    };
    said.map_or(('&', 1), |c| (c, n + 1))
}
