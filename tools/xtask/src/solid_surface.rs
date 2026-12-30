//! What the measure of solid files (`solid.rs`) reads of a Rust source: what it promises, its bodies and its tests, and the records of `tests/solid.toml`.
//!
//! A held change inside a solid source file (where `tests/solid.toml` matches the current file and component test code,
//! `changes > 0`, promise lines outside function bodies are unchanged, and literal values inside function bodies are unchanged)
//! preserves the file's `surface_digest`, so dependent components' receipts remain valid.

use crate::{sha256, toml};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Promise,
    Bodies,
    Tests,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    pub promise: Vec<String>,
    pub bodies: Vec<String>,
    pub tests: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolidRecord {
    pub file: String,
    pub source: String,
    pub tests: String,
    pub changes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SolidIndex {
    pub records: BTreeMap<String, SolidRecord>,
}

impl SolidIndex {
    pub fn load(root: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(root.join("tests").join("solid.toml")) else {
            return Self::default();
        };
        Self::parse(&text)
    }

    /// The records in a text of `tests/solid.toml`; none when it cannot be read.
    pub fn parse(text: &str) -> Self {
        let Ok(v) = toml::parse(text) else {
            return Self::default();
        };
        let mut records = BTreeMap::new();
        for item in v["solid"].as_array().into_iter().flatten() {
            let (Some(file), Some(source), Some(tests), Some(changes)) = (item["file"].as_str(), item["source"].as_str(), item["tests"].as_str(), item["changes"].as_u64()) else {
                continue;
            };
            records.insert(file.to_string(), SolidRecord { file: file.to_string(), source: source.to_string(), tests: tests.to_string(), changes });
        }
        Self { records }
    }

    pub fn get(&self, repo_rel: &str) -> Option<&SolidRecord> {
        self.records.get(repo_rel)
    }

    pub fn has_component(&self, comp_dir_name: &str) -> bool {
        let prefix = format!("components/{comp_dir_name}/");
        self.records.keys().any(|k| k.starts_with(&prefix))
    }
}

/// CRLF and CR become LF.
pub fn normalize_newlines(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

/// Decode raw bytes with UTF-8 replacement and universal newline normalization.
pub fn decode_text_lossy(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(s) if !s.contains('\r') => std::borrow::Cow::Borrowed(s),
        Ok(s) => std::borrow::Cow::Owned(normalize_newlines(s)),
        Err(_) => std::borrow::Cow::Owned(normalize_newlines(&String::from_utf8_lossy(bytes))),
    }
}

/// Read a file with UTF-8 replacement and universal newline normalization.
pub fn read_text_lossy(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(decode_text_lossy(&bytes).into_owned())
}

fn is_py_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_plain_char(c: char) -> bool {
    !matches!(c, '/' | '"' | '\'' | 'b' | 'r' | '#')
}

fn match_text_begins(chars: &[char], i: usize) -> Option<(usize, usize, bool)> {
    let end = chars.len().min(i + 40);
    let (mut p, has_r) = if i + 1 < end && chars[i] == 'b' && chars[i + 1] == 'r' {
        (i + 2, true)
    } else if i < end && chars[i] == 'r' {
        (i + 1, true)
    } else if i < end && chars[i] == 'b' {
        (i + 1, false)
    } else {
        (i, false)
    };
    let hash_start = p;
    while p < end && chars[p] == '#' {
        p += 1;
    }
    (p < end && chars[p] == '"').then_some((p + 1, p - hash_start, has_r))
}

fn match_character(chars: &[char], i: usize) -> Option<usize> {
    let end = chars.len().min(i + 14);
    if i + 1 >= end || chars[i] != '\'' {
        return None;
    }
    let mut p = i + 1;
    if chars[p] == '\\' {
        p += 1;
        if p >= end {
            return None;
        }
        if chars[p] == 'x' && p + 2 < end && chars[p + 1].is_ascii_hexdigit() && chars[p + 2].is_ascii_hexdigit() {
            p += 3;
        } else if chars[p] == 'u' && p + 2 < end && chars[p + 1] == '{' {
            let mut q = p + 2;
            let start_q = q;
            while q < end && (chars[q].is_ascii_hexdigit() || chars[q] == '_') {
                q += 1;
            }
            p = if q > start_q && q < end && chars[q] == '}' { q + 1 } else { p + 1 };
        } else if chars[p] != '\n' {
            p += 1;
        } else {
            return None;
        }
    } else if chars[p] != '\'' && chars[p] != '\n' {
        p += 1;
    } else {
        return None;
    }
    (p < end && chars[p] == '\'').then_some(p + 1)
}

fn push_kept(out: &mut Vec<char>, slice: &[char]) {
    out.extend(slice.iter().map(|&c| if c == '\n' { '\n' } else { ' ' }));
}

fn find_raw_end(chars: &[char], start: usize, hash_count: usize) -> usize {
    let n = chars.len();
    let mut k = start;
    while k + hash_count < n {
        if chars[k] == '"' && (0..hash_count).all(|h| chars[k + 1 + h] == '#') {
            return k + 1 + hash_count;
        }
        k += 1;
    }
    n
}

fn blanked_chars(chars: &[char], strings: bool) -> Vec<char> {
    let n = chars.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        if is_plain_char(chars[i]) {
            let start = i;
            i += 1;
            while i < n && is_plain_char(chars[i]) {
                i += 1;
            }
            out.extend_from_slice(&chars[start..i]);
            continue;
        }
        let c = chars[i];
        if c == '/' && i + 1 < n && chars[i + 1] == '/' {
            let mut j = i + 2;
            while j < n && chars[j] != '\n' {
                j += 1;
            }
            push_kept(&mut out, &chars[i..j]);
            i = j;
        } else if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            let (mut depth, mut j) = (1i32, i + 2);
            while j < n && depth > 0 {
                if j + 1 < n && chars[j] == '/' && chars[j + 1] == '*' {
                    depth += 1;
                    j += 2;
                } else if j + 1 < n && chars[j] == '*' && chars[j + 1] == '/' {
                    depth -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            push_kept(&mut out, &chars[i..j]);
            i = j;
        } else if let Some((after_open, hash_count, has_r)) = match_text_begins(chars, i) {
            if c == '"' || i == 0 || !is_py_word(chars[i - 1]) {
                let j = if has_r {
                    find_raw_end(chars, after_open, hash_count)
                } else {
                    let mut p = after_open;
                    while p < n && chars[p] != '"' {
                        p += if chars[p] == '\\' { 2 } else { 1 };
                    }
                    (p + 1).min(n)
                };
                if strings {
                    out.extend_from_slice(&chars[i..j]);
                } else if j - i >= 2 {
                    out.push('"');
                    push_kept(&mut out, &chars[i + 1..j - 1]);
                    out.push('"');
                } else {
                    push_kept(&mut out, &chars[i..j]);
                }
                i = j;
            } else {
                out.push(c);
                i += 1;
            }
        } else if c == '\'' {
            if let Some(j) = match_character(chars, i) {
                if strings {
                    out.extend_from_slice(&chars[i..j]);
                } else {
                    out.resize(out.len() + (j - i), ' ');
                }
                i = j;
            } else {
                out.push(c);
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Blank comments, and strings/character literals unless `strings` is true. Keeps char length and line endings.
pub fn blanked(text: &str, strings: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    blanked_chars(&chars, strings).into_iter().collect()
}

fn match_literal(chars: &[char], mut p: usize, word: &str) -> Option<usize> {
    for wc in word.chars() {
        if p >= chars.len() || chars[p] != wc {
            return None;
        }
        p += 1;
    }
    Some(p)
}

fn skip_ws(chars: &[char], mut p: usize) -> usize {
    while p < chars.len() && chars[p].is_whitespace() {
        p += 1;
    }
    p
}

fn has_inner_cfg_test(chars: &[char]) -> bool {
    for i in 0..chars.len() {
        if chars[i] != '#' || chars.get(i + 1) != Some(&'!') {
            continue;
        }
        let p = skip_ws(chars, i + 2);
        if chars.get(p) != Some(&'[') { continue; }
        let Some(p) = match_literal(chars, skip_ws(chars, p + 1), "cfg") else { continue };
        let p = skip_ws(chars, p);
        if chars.get(p) != Some(&'(') { continue; }
        let Some(p) = match_literal(chars, skip_ws(chars, p + 1), "test") else { continue };
        if chars.get(skip_ws(chars, p)) == Some(&')') {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy)]
enum Tok {
    TestAttr,
    Fn,
    Open,
    Close,
    Semi,
}

fn match_test_attr(chars: &[char], i: usize) -> Option<usize> {
    if chars[i] != '#' { return None; }
    let p = skip_ws(chars, i + 1);
    if chars.get(p) != Some(&'[') { return None; }
    let p = skip_ws(chars, p + 1);
    if let Some(p) = match_literal(chars, p, "cfg") {
        let p = skip_ws(chars, p);
        if chars.get(p) != Some(&'(') { return None; }
        let mut p = skip_ws(chars, p + 1);
        if let Some(q) = match_literal(chars, p, "all") {
            let q = skip_ws(chars, q);
            if chars.get(q) == Some(&'(') {
                p = skip_ws(chars, q + 1);
            }
        }
        let p = match_literal(chars, p, "test")?;
        return (p >= chars.len() || !is_py_word(chars[p])).then_some(p);
    }
    let p = match_literal(chars, p, "test")?;
    let p = skip_ws(chars, p);
    (chars.get(p) == Some(&']')).then_some(p + 1)
}

fn match_fn_decl(chars: &[char], i: usize) -> Option<usize> {
    if i > 0 && is_py_word(chars[i - 1]) { return None; }
    let p = match_literal(chars, i, "fn")?;
    if !chars.get(p).is_some_and(|c| c.is_whitespace()) { return None; }
    let p = skip_ws(chars, p);
    chars.get(p).is_some_and(|c| c.is_ascii_alphabetic() || *c == '_').then_some(p + 1)
}

fn line_tokens(line: &[char]) -> Vec<Tok> {
    let (mut toks, mut i) = (Vec::new(), 0);
    while i < line.len() {
        match line[i] {
            '#' => if let Some(end) = match_test_attr(line, i) { toks.push(Tok::TestAttr); i = end; continue; },
            'f' => if let Some(end) = match_fn_decl(line, i) { toks.push(Tok::Fn); i = end; continue; },
            '{' => toks.push(Tok::Open),
            '}' => toks.push(Tok::Close),
            ';' => toks.push(Tok::Semi),
            _ => {}
        }
        i += 1;
    }
    toks
}

fn kinds_from_bare(bare: &[char]) -> Result<Vec<Kind>, String> {
    if has_inner_cfg_test(bare) {
        return Ok(vec![Kind::Tests; bare.split(|&c| c == '\n').count()]);
    }
    let (mut out, mut depth, mut stack, mut pending_test, mut pending_fn) = (Vec::new(), 0i32, Vec::<(Kind, i32)>::new(), false, false);
    for line_chars in bare.split(|&c| c == '\n') {
        out.push(stack.last().map(|&(k, _)| k).unwrap_or(Kind::Promise));
        for tok in line_tokens(line_chars) {
            match tok {
                Tok::TestAttr => pending_test = true,
                Tok::Fn => pending_fn = true,
                Tok::Open => {
                    if pending_test && !matches!(stack.last(), Some((Kind::Tests, _))) {
                        stack.push((Kind::Tests, depth));
                    } else if pending_fn && stack.is_empty() {
                        stack.push((Kind::Bodies, depth));
                    }
                    pending_test = false;
                    pending_fn = false;
                    depth += 1;
                }
                Tok::Close => {
                    depth -= 1;
                    if stack.last().is_some_and(|&(_, d)| d == depth) {
                        stack.pop();
                    }
                }
                Tok::Semi => {
                    if stack.is_empty() || stack.last().is_some_and(|&(_, d)| d == depth) {
                        if pending_test && stack.is_empty() {
                            if let Some(last) = out.last_mut() { *last = Kind::Tests; }
                        }
                        pending_test = false;
                        pending_fn = false;
                    }
                }
            }
        }
        if (pending_test || matches!(stack.last(), Some((Kind::Tests, _)))) && out.last().copied() == Some(Kind::Promise) {
            if let Some(last) = out.last_mut() { *last = Kind::Tests; }
        }
    }
    if depth != 0 || !stack.is_empty() {
        return Err("the braces of the source do not balance".to_string());
    }
    Ok(out)
}

/// Line classification.
pub fn kinds(text: &str) -> Result<Vec<Kind>, String> {
    let chars: Vec<char> = text.chars().collect();
    let bare = blanked_chars(&chars, false);
    kinds_from_bare(&bare)
}

fn collapse_ws_chars(chars: &[char]) -> String {
    let mut out = String::new();
    let mut in_ws = true;
    for &c in chars {
        if c.is_whitespace() {
            in_ws = true;
        } else {
            if in_ws && !out.is_empty() {
                out.push(' ');
            }
            out.push(c);
            in_ws = false;
        }
    }
    out
}

fn parts_from_chars(ks: &[Kind], full: &[char]) -> Parts {
    let mut out = Parts { promise: Vec::new(), bodies: Vec::new(), tests: Vec::new() };
    for (&k, line) in ks.iter().zip(full.split(|&c| c == '\n')) {
        let collapsed = collapse_ws_chars(line);
        if collapsed.is_empty() { continue; }
        match k {
            Kind::Promise => out.promise.push(collapsed),
            Kind::Bodies => out.bodies.push(collapsed),
            Kind::Tests => out.tests.push(collapsed),
        }
    }
    out
}

/// Partition non-empty comment-free lines into `promise`, `bodies`, and `tests`.
pub fn parts(text: &str) -> Result<Parts, String> {
    let orig: Vec<char> = text.chars().collect();
    let bare = blanked_chars(&orig, false);
    let full = blanked_chars(&orig, true);
    let ks = kinds_from_bare(&bare)?;
    Ok(parts_from_chars(&ks, &full))
}

const NUM_SUFFIXES: &[&str] = &["i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32", "f64"];

fn ends_at_word_boundary(chars: &[char], end: usize) -> bool {
    end >= chars.len() || !is_py_word(chars[end])
}

fn finish_number(chars: &[char], core_end: usize) -> Option<usize> {
    for suf in NUM_SUFFIXES {
        if let Some(end) = match_literal(chars, core_end, suf) {
            if ends_at_word_boundary(chars, end) {
                return Some(end);
            }
        }
    }
    ends_at_word_boundary(chars, core_end).then_some(core_end)
}

fn match_number(chars: &[char], i: usize) -> Option<usize> {
    if i > 0 && (chars[i - 1].is_ascii_alphabetic() || chars[i - 1] == '_' || chars[i - 1].is_numeric()) {
        return None;
    }
    if i >= 2 && chars[i - 1] == '.' && is_py_word(chars[i - 2]) {
        return None;
    }
    let n = chars.len();
    if i + 2 < n && chars[i] == '0' && matches!(chars[i + 1], 'x' | 'o' | 'b') {
        let mut p = i + 2;
        while p < n && (chars[p].is_ascii_hexdigit() || chars[p] == '_') { p += 1; }
        if p > i + 2 {
            if let Some(end) = finish_number(chars, p) { return Some(end); }
        }
    }
    if i >= n || !chars[i].is_ascii_digit() { return None; }
    let mut p = i + 1;
    while p < n && (chars[p].is_ascii_digit() || chars[p] == '_') { p += 1; }
    let after_int = p;
    let mut after_frac = after_int;
    if p + 1 < n && chars[p] == '.' && chars[p + 1].is_ascii_digit() {
        p += 2;
        while p < n && (chars[p].is_ascii_digit() || chars[p] == '_') { p += 1; }
        after_frac = p;
    }
    let bases = if after_frac != after_int { vec![after_frac, after_int] } else { vec![after_int] };
    for base in bases {
        if base < n && matches!(chars[base], 'e' | 'E') {
            let mut e = base + 1 + usize::from(base + 1 < n && matches!(chars[base + 1], '+' | '-'));
            let dstart = e;
            while e < n && chars[e].is_ascii_digit() { e += 1; }
            if e > dstart {
                if let Some(end) = finish_number(chars, e) { return Some(end); }
            }
        }
        if let Some(end) = finish_number(chars, base) { return Some(end); }
    }
    None
}

fn values_from_chars(bare: &[char], full: &[char], ks: &[Kind]) -> BTreeMap<String, u64> {
    let (mut line_starts, mut lines, mut start) = (Vec::new(), Vec::new(), 0);
    for (idx, &c) in bare.iter().enumerate() {
        if c == '\n' {
            line_starts.push(start);
            lines.push(&bare[start..idx]);
            start = idx + 1;
        }
    }
    line_starts.push(start);
    lines.push(&bare[start..]);

    let (mut out, mut inside, mut i, mut newline_count) = (BTreeMap::<String, u64>::new(), vec![false; bare.len()], 0usize, 0usize);
    while i < bare.len() {
        if bare[i] == '"' {
            let mut j = i + 1;
            while j < bare.len() && matches!(bare[j], ' ' | '\n') { j += 1; }
            if j < bare.len() && bare[j] == '"' {
                let end = j + 1;
                inside[i..end].fill(true);
                if ks.get(newline_count) == Some(&Kind::Bodies) {
                    *out.entry(full[i..end].iter().collect()).or_default() += 1;
                }
                newline_count += bare[i..end].iter().filter(|&&c| c == '\n').count();
                i = end;
                continue;
            }
        }
        if bare[i] == '\n' { newline_count += 1; }
        i += 1;
    }

    for (no, line) in lines.iter().enumerate() {
        if ks.get(no) != Some(&Kind::Bodies) { continue; }
        let mut p = 0;
        while p < line.len() {
            if let Some(end) = match_number(line, p) {
                *out.entry(line[p..end].iter().collect()).or_default() += 1;
                p = end;
            } else {
                p += 1;
            }
        }
        let (base, mut cur) = (line_starts[no], String::new());
        for (offset, &bare_ch) in line.iter().enumerate() {
            let full_ch = full[base + offset];
            if full_ch != bare_ch && !inside[base + offset] {
                cur.push(full_ch);
            } else if !cur.is_empty() {
                *out.entry(std::mem::take(&mut cur)).or_default() += 1;
            }
        }
        if !cur.is_empty() { *out.entry(cur).or_default() += 1; }
    }
    out
}

/// Texts, characters, and numbers inside function bodies, with occurrence counts.
pub fn values(text: &str) -> Result<BTreeMap<String, u64>, String> {
    let orig_chars: Vec<char> = text.chars().collect();
    let (bare, full) = (blanked_chars(&orig_chars, false), blanked_chars(&orig_chars, true));
    let ks = kinds_from_bare(&bare)?;
    Ok(values_from_chars(&bare, &full, &ks))
}

/// Pre-parsed source buffers so test-line extraction and `surface_digest` share a single blank/kind pass.
pub struct AnalyzedSource {
    bare: Vec<char>,
    full: Vec<char>,
    ks: Vec<Kind>,
    pub parts: Parts,
}

impl AnalyzedSource {
    pub fn parse(text: &str) -> Result<Self, String> {
        let orig: Vec<char> = text.chars().collect();
        let bare = blanked_chars(&orig, false);
        let full = blanked_chars(&orig, true);
        let ks = kinds_from_bare(&bare)?;
        let parts = parts_from_chars(&ks, &full);
        Ok(Self { bare, full, ks, parts })
    }

    pub fn surface_digest(&self) -> String {
        let vals = values_from_chars(&self.bare, &self.full, &self.ks);
        surface_digest_from(&self.parts, &vals)
    }
}

/// Append test code lines extracted from one already-read `.rs` file into `lines`.
/// Returns `Some(Ok(analyzed))` when `keep_surface` is true and the file parses cleanly.
pub fn push_test_lines(path: &str, text: &str, keep_surface: bool, lines: &mut Vec<String>) -> Option<AnalyzedSource> {
    if is_test_file(path) || path.split('/').nth(2) == Some("tests") {
        let orig: Vec<char> = text.chars().collect();
        let full = blanked_chars(&orig, true);
        for line in full.split(|&c| c == '\n') {
            let collapsed = collapse_ws_chars(line);
            if !collapsed.is_empty() { lines.push(format!("{path}: {collapsed}")); }
        }
        if keep_surface {
            let bare = blanked_chars(&orig, false);
            let ks = kinds_from_bare(&bare).ok()?;
            let parts = parts_from_chars(&ks, &full);
            return Some(AnalyzedSource { bare, full, ks, parts });
        }
        None
    } else {
        match AnalyzedSource::parse(text) {
            Ok(analyzed) => {
                lines.extend(analyzed.parts.tests.iter().map(|l| format!("{path}: {l}")));
                keep_surface.then_some(analyzed)
            }
            Err(_) => {
                if text.contains("test") {
                    lines.push(format!("{path}: {}", sha256::hex(text.as_bytes())));
                }
                None
            }
        }
    }
}

/// Is it a file of tests: `(?:_tests\.rs|/tests\.rs|/test_support\.rs)$|/tests/|^tests/(?:components|host|tools)/`.
pub fn is_test_file(repo_rel: &str) -> bool {
    repo_rel.ends_with("_tests.rs")
        || repo_rel.ends_with("/tests.rs")
        || repo_rel.ends_with("/test_support.rs")
        || repo_rel.contains("/tests/")
        || repo_rel.starts_with("tests/components/")
        || repo_rel.starts_with("tests/host/")
        || repo_rel.starts_with("tests/tools/")
}

/// Test code lines of a component from repo-relative `.rs` paths.
pub fn test_lines_from_paths(root: &Path, paths: &[String]) -> Vec<String> {
    let mut rs_paths: Vec<&String> = paths.iter().filter(|p| p.ends_with(".rs")).collect();
    rs_paths.sort();
    let mut lines = Vec::new();
    for path in rs_paths {
        let Ok(text) = read_text_lossy(&root.join(path)) else { continue };
        let _ = push_test_lines(path, &text, false, &mut lines);
    }
    lines
}

pub fn digest_lines(lines: &[String]) -> String {
    sha256::hex(lines.join("\n").as_bytes())
}

fn surface_digest_from(p: &Parts, vals: &BTreeMap<String, u64>) -> String {
    let mut buf = String::from("solid-surface\npromise\n");
    for line in &p.promise {
        buf.push_str(line);
        buf.push('\n');
    }
    buf.push_str("values\n");
    for (k, count) in vals {
        buf.push_str(&format!("{}:{k}:{count}\n", k.len()));
    }
    sha256::hex(buf.as_bytes())
}

/// Deterministic digest over a solid file's promise lines and counted body literal values.
pub fn surface_digest(text: &str) -> Result<String, String> {
    Ok(AnalyzedSource::parse(text)?.surface_digest())
}

fn collect_rs_paths(dir: &Path, root: &Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if name != "target" && !name.starts_with('.') { collect_rs_paths(&p, root, out); }
        } else if name.ends_with(".rs") {
            if let Ok(rel) = p.strip_prefix(root) { out.push(rel.to_string_lossy().replace('\\', "/")); }
        }
    }
}

/// Verify every `[[solid]]` record in `tests/solid.toml` and return it as deterministic JSON.
pub fn surface_check(root: &Path) -> Result<(serde_json::Value, usize), String> {
    let index = SolidIndex::load(root);
    let (mut tests_cache, mut items, mut mismatches) = (BTreeMap::<String, String>::new(), Vec::new(), 0usize);
    for rec in index.records.values() {
        let mut path_parts = rec.file.split('/');
        let comp_dir = match (path_parts.next(), path_parts.next(), path_parts.next()) {
            (Some("components"), Some(dir), Some(_)) => dir.to_string(),
            _ => {
                mismatches += 1;
                items.push(serde_json::json!({"file": rec.file, "ok": false, "error": "not a component source path"}));
                continue;
            }
        };
        let text = match read_text_lossy(&root.join(&rec.file)) {
            Ok(t) => t,
            Err(e) => {
                mismatches += 1;
                items.push(serde_json::json!({"file": rec.file, "comp_dir": comp_dir, "ok": false, "error": e}));
                continue;
            }
        };
        let source_now = sha256::hex(text.as_bytes());
        let tests_now = tests_cache.entry(comp_dir.clone()).or_insert_with(|| {
            let mut rs_paths = Vec::new();
            collect_rs_paths(&root.join("components").join(&comp_dir), root, &mut rs_paths);
            collect_rs_paths(&root.join("tests/components").join(&comp_dir), root, &mut rs_paths);
            digest_lines(&test_lines_from_paths(root, &rs_paths))
        }).clone();
        let (source_match, tests_match) = (source_now == rec.source, tests_now == rec.tests);
        let (p, vals, digest, err) = match AnalyzedSource::parse(&text) {
            Ok(a) => {
                let vals = values_from_chars(&a.bare, &a.full, &a.ks);
                let digest = surface_digest_from(&a.parts, &vals);
                (Some(a.parts), Some(vals), Some(digest), None)
            }
            Err(e) => (None, None, None, Some(e)),
        };
        let ok = source_match && tests_match && rec.changes > 0 && err.is_none();
        if !ok { mismatches += 1; }
        items.push(serde_json::json!({
            "file": rec.file, "comp_dir": comp_dir, "source": source_now, "record_source": rec.source, "source_match": source_match,
            "tests": tests_now, "record_tests": rec.tests, "tests_match": tests_match, "changes": rec.changes,
            "promise": p.map(|x| x.promise).unwrap_or_default(), "values": vals.unwrap_or_default(),
            "surface_digest": digest.unwrap_or_default(), "error": err, "ok": ok,
        }));
    }
    let total = items.len();
    Ok((serde_json::json!({"records": items, "total": total, "mismatches": mismatches}), mismatches))
}
