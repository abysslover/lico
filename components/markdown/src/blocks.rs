//! The blocks of a text: headings, paragraphs, lists, quotes, tables, code and rules, each with the line it begins on.

use super::words::{key, words, Links, Word};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Side {
    #[default]
    Left,
    Middle,
    Right,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Kind {
    Heading(u8, Vec<Word>),
    Text(Vec<Word>),
    Code(Vec<String>),
    Rule,
    Table { sides: Vec<Side>, rows: Vec<(usize, Vec<Vec<Word>>)> },
    Quote(Vec<Block>),
    /// The mark of the item, and what stands in it.
    Item(String, Vec<Block>),
}

#[derive(Debug, PartialEq)]
pub(crate) struct Block {
    /// The line of the text, the first is 0.
    pub line: usize,
    /// Exclusive 0-based end source line (always `>= line + 1`).
    pub end_line: usize,
    pub kind: Kind,
    /// An empty line stands before it, or it is of another kind than what was before.
    pub apart: bool,
}

/// Opaque parsed Markdown document (blocks and links) that can be laid out repeatedly via `lay`.
pub struct Parsed {
    pub(crate) blocks: Vec<Block>,
    pub(crate) links: Vec<String>,
}

impl Parsed {
    /// Exclusive 0-based source line span `(start, end)` of the innermost block covering `line`.
    /// Tables return the whole table span; internal blank lines inside a quote or list item
    /// fall back to the enclosing container span; top-level blank lines and lines past EOF return `None`.
    pub fn block_span_at(&self, line: usize) -> Option<(usize, usize)> {
        span_in(&self.blocks, line)
    }
}

fn span_in(blocks: &[Block], line: usize) -> Option<(usize, usize)> {
    for block in blocks {
        if line < block.line || line >= block.end_line {
            continue;
        }
        return match &block.kind {
            Kind::Quote(inner) | Kind::Item(_, inner) => span_in(inner, line).or(Some((block.line, block.end_line))),
            _ => Some((block.line, block.end_line)),
        };
    }
    None
}

/// How deep lists and quotes stand in one another; what is deeper is text.
const DEEP: usize = 12;
const MOST_COLUMNS: usize = 64;

type Line = (usize, String);

pub(crate) fn parse(text: &str) -> Parsed {
    let mut lines: Vec<Line> = text.lines().enumerate().map(|(i, l)| (i, l.replace('\t', "    "))).collect();
    let mut links = Links::default();
    let mut blocks = Vec::new();
    // the head of a document between two lines `---`: names and values, shown as they are
    if lines.first().is_some_and(|l| l.1.trim_end() == "---") {
        if let Some(end) = lines.iter().skip(1).take(200).position(|l| matches!(l.1.trim_end(), "---" | "...")) {
            let head: Vec<String> = lines[1..=end].iter().map(|l| l.1.clone()).collect();
            if head.iter().any(|l| l.contains(':')) {
                blocks.push(Block { line: 0, end_line: end + 2, kind: Kind::Code(head), apart: false });
                lines.drain(..end + 2);
            }
        }
    }
    define(&mut lines, &mut links);
    split(&lines, &mut links, 0, &mut blocks);
    Parsed { blocks, links: links.list }
}

/// Takes `[name]: address` out of the text, which is said nowhere, and `<!-- -->`. Not in code.
fn define(lines: &mut Vec<Line>, links: &mut Links) {
    let (mut code, mut note): (Option<(char, usize)>, bool) = (None, false);
    lines.retain_mut(|(_, l)| {
        if note {
            let Some((_, rest)) = l.split_once("-->") else { return false };
            (note, *l) = (false, rest.to_string());
            return !l.trim().is_empty();
        }
        let f = fence(l);
        match (code, f) {
            (Some((c, n)), Some((d, m, info))) if c == d && m >= n && info.is_empty() => code = None,
            (None, Some((c, n, _))) => code = Some((c, n)),
            _ => {}
        }
        if code.is_some() || f.is_some() {
            return true;
        }
        if l.trim_start().starts_with("<!--") {
            let after = l.split_once("-->").map(|(_, rest)| rest.to_string());
            note = after.is_none();
            *l = after.unwrap_or_default();
            return !l.trim().is_empty();
        }
        let t = l.trim_start();
        if let Some((name, to)) = t.strip_prefix('[').filter(|_| l.len() - t.len() < 4).and_then(|t| t.split_once("]:")) {
            let to = to.trim().trim_start_matches('<').split([' ', '>']).next().unwrap_or("");
            if !to.is_empty() && !name.is_empty() && !name.starts_with('^') && !name.contains(['[', ']']) {
                links.defined.entry(key(name)).or_insert_with(|| to.to_string());
                return false;
            }
        }
        true
    });
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}

fn cut(l: &str, n: usize) -> &str {
    &l[n.min(indent(l))..]
}

/// The marks that open or close code: which, how many, and the words after them.
fn fence(l: &str) -> Option<(char, usize, &str)> {
    let t = l.trim_start();
    let c = t.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = t.chars().take_while(|x| *x == c).count();
    let info = t[n..].trim();
    (n >= 3 && !(c == '`' && info.contains('`'))).then_some((c, n, info))
}

fn heading(l: &str) -> Option<(u8, &str)> {
    let t = l.trim();
    let n = t.chars().take_while(|c| *c == '#').count();
    let rest = &t[n..];
    if !(1..=6).contains(&n) || !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    let rest = rest.trim();
    let bare = rest.trim_end_matches('#');
    Some((n as u8, if bare.is_empty() || bare.ends_with(' ') { bare.trim_end() } else { rest }))
}

fn rule(l: &str) -> bool {
    let t: Vec<char> = l.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3 && matches!(t[0], '-' | '*' | '_') && t.iter().all(|c| *c == t[0])
}

/// The mark of a list on this line: what is said in its place, and where the words begin.
fn item(l: &str) -> Option<(String, usize)> {
    let from = indent(l);
    let t = &l[from..];
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let (said, len) = if t.starts_with(['-', '*', '+']) {
        ("\u{2022}".to_string(), 1)
    } else if (1..=9).contains(&digits) && t[digits..].starts_with(['.', ')']) {
        (t[..=digits].to_string(), digits + 1)
    } else {
        return None;
    };
    let rest = &t[len..];
    if rest.is_empty() {
        return Some((said, from + len + 1));
    }
    let gap = indent(rest);
    (gap > 0).then(|| (said, from + len + if gap > 4 { 1 } else { gap }))
}

/// The cells of a line of a table; a `|` with `\` before it, or in code, is a letter.
fn row(l: &str) -> Vec<String> {
    let t = l.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let (mut out, mut now, mut chars, mut code) = (Vec::new(), String::new(), t.chars().peekable(), false);
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => now.push(chars.next().unwrap_or('|')),
            '`' => {
                code = !code;
                now.push(c);
            }
            '|' if !code => out.push(std::mem::take(&mut now)),
            _ => now.push(c),
        }
    }
    if !now.trim().is_empty() {
        out.push(now);
    }
    out.iter().map(|c| c.trim().to_string()).collect()
}

/// The line under the head of a table: where the words of each column stand.
fn sides(l: &str) -> Option<Vec<Side>> {
    if !l.contains('-') || !l.contains('|') || !l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
        return None;
    }
    let found: Vec<Side> = row(l)
        .iter()
        .map(|c| match (c.starts_with(':'), c.ends_with(':')) {
            (true, true) => Side::Middle,
            (false, true) => Side::Right,
            _ => Side::Left,
        })
        .collect();
    (!found.is_empty() && found.len() <= MOST_COLUMNS).then_some(found)
}

fn split(lines: &[Line], links: &mut Links, deep: usize, out: &mut Vec<Block>) {
    let mut i = 0;
    let mut gap = false;
    while i < lines.len() {
        let (line, l) = (lines[i].0, lines[i].1.as_str());
        if l.trim().is_empty() {
            gap = true;
            i += 1;
            continue;
        }
        let listed = |k: &Kind| matches!(k, Kind::Item(..));
        let from = i;
        let (end_line, kind) = if let Some((c, n, _)) = fence(l) {
            let left = indent(l);
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !fence(&lines[i].1).is_some_and(|(d, m, info)| d == c && m >= n && info.is_empty()) {
                code.push(cut(&lines[i].1, left).to_string());
                i += 1;
            }
            i += 1;
            let last = (i - 1).min(lines.len() - 1);
            (lines[last].0 + 1, Kind::Code(code))
        } else if indent(l) >= 4 && !out.last().is_some_and(|b| listed(&b.kind) && item(l).is_some()) {
            while i < lines.len() && (indent(&lines[i].1) >= 4 || lines[i].1.trim().is_empty()) {
                i += 1;
            }
            let mut code: Vec<String> = lines[from..i].iter().map(|l| cut(&l.1, 4).to_string()).collect();
            while code.last().is_some_and(|l| l.trim().is_empty()) {
                code.pop();
            }
            let last_idx = lines[from..i].iter().rposition(|l| !l.1.trim().is_empty()).map_or(from, |off| from + off);
            (lines[last_idx].0 + 1, Kind::Code(code))
        } else if let Some((level, said)) = heading(l) {
            i += 1;
            (line + 1, Kind::Heading(level, words(said, links)))
        } else if rule(l) {
            i += 1;
            (line + 1, Kind::Rule)
        } else if deep < DEEP && l.trim_start().starts_with('>') {
            let mut inside = Vec::new();
            while i < lines.len() {
                let t = lines[i].1.trim_start();
                match t.strip_prefix('>') {
                    Some(rest) => inside.push((lines[i].0, rest.strip_prefix(' ').unwrap_or(rest).to_string())),
                    None if t.is_empty() || begins(&lines[i].1) => break,
                    None => inside.push((lines[i].0, t.to_string())), // (a paragraph that goes on without its mark)
                }
                i += 1;
            }
            let end_line = inside.last().map_or(line + 1, |l| l.0 + 1);
            let mut blocks = Vec::new();
            split(&inside, links, deep + 1, &mut blocks);
            (end_line, Kind::Quote(blocks))
        } else if let Some((said, at)) = item(l).filter(|_| deep < DEEP) {
            let first = l.get(at..).unwrap_or("");
            let (said, first) = match first.get(..4) {
                Some("[ ] ") => ("\u{2610}".to_string(), &first[4..]),
                Some("[x] " | "[X] ") => ("\u{2611}".to_string(), &first[4..]),
                _ => (said, first),
            };
            let mut inside = vec![(line, first.to_string())];
            i += 1;
            while i < lines.len() {
                let next = lines[i].1.as_str();
                if next.trim().is_empty() {
                    let empty = lines[i..].iter().take_while(|l| l.1.trim().is_empty()).count();
                    if !lines.get(i + empty).is_some_and(|l| indent(&l.1) >= at) {
                        break;
                    }
                    inside.extend(lines[i..i + empty].iter().map(|l| (l.0, String::new())));
                    i += empty;
                    continue;
                }
                if indent(next) < at && (begins(next) || item(next).is_some() || lines[i - 1].1.trim().is_empty()) {
                    // an item one or two cells in belongs to this one when it is further in than its mark
                    if item(next).is_none() || indent(next) <= indent(l) + 1 {
                        break;
                    }
                }
                inside.push((lines[i].0, cut(next, at).to_string()));
                i += 1;
            }
            let end_line = inside.last().map_or(line + 1, |l| l.0 + 1);
            let mut blocks = Vec::new();
            split(&inside, links, deep + 1, &mut blocks);
            (end_line, Kind::Item(said, blocks))
        } else if let Some((sides, head)) = lines.get(i + 1).filter(|_| l.contains('|')).and_then(|n| sides(&n.1)).and_then(|s| {
            let head = row(l);
            (s.len() == head.len()).then_some((s, head))
        }) {
            let mut head_cells: Vec<Vec<Word>> = head.iter().take(sides.len()).map(|c| words(c, links)).collect();
            head_cells.resize_with(sides.len(), Vec::new);
            let mut rows = vec![(line, head_cells)];
            i += 2;
            while i < lines.len() && lines[i].1.contains('|') {
                let mut cells: Vec<Vec<Word>> = row(&lines[i].1).iter().take(sides.len()).map(|c| words(c, links)).collect();
                cells.resize_with(sides.len(), Vec::new);
                rows.push((lines[i].0, cells));
                i += 1;
            }
            (lines[i - 1].0 + 1, Kind::Table { sides, rows })
        } else {
            let mut said = String::new();
            let mut level = None;
            while i < lines.len() {
                let now = lines[i].1.as_str();
                if i > from {
                    let t = now.trim();
                    if t.is_empty() {
                        break;
                    }
                    if indent(now) < 4 && t.len() >= 2 && (t.chars().all(|c| c == '=') || t.chars().all(|c| c == '-')) {
                        level = Some(if t.starts_with('=') { 1 } else { 2 });
                        i += 1;
                        break;
                    }
                    if begins(now) || (deep > 0 && item(now).is_some()) || lines.get(i + 1).is_some_and(|n| now.contains('|') && sides(&n.1).is_some()) {
                        break;
                    }
                }
                let hard = now.ends_with("  ") || now.ends_with('\\');
                said.push_str(now.trim().strip_suffix('\\').unwrap_or(now.trim()));
                said.push(if hard { '\n' } else { ' ' });
                i += 1;
            }
            let said = words(said.trim(), links);
            let end_line = lines[i - 1].0 + 1;
            let kind = match level {
                Some(n) => Kind::Heading(n, said),
                None => Kind::Text(said),
            };
            (end_line, kind)
        };
        let end_line = end_line.max(line + 1);
        let apart = out.last().is_some_and(|before| if listed(&before.kind) && listed(&kind) { gap } else { !(deep > 0 && !gap && (listed(&kind) || listed(&before.kind))) });
        out.push(Block { line, end_line, kind, apart });
        gap = false;
    }
}

/// A line that ends the paragraph before it.
fn begins(l: &str) -> bool {
    indent(l) < 4 && (fence(l).is_some() || heading(l).is_some() || rule(l) || l.trim_start().starts_with('>') || item(l).is_some_and(|(said, at)| l.len() >= at && (said == "\u{2022}" || said.starts_with("1.") || said.starts_with("1)"))))
        || (indent(l) >= 4 && item(l).is_some())
}
