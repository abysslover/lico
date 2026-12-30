//! The language of the window's own words (`M33-P06`). The sources write them in English, and that is the key: a text is put into the person's language when it is measured or drawn, by the table of
//! the language (`lang/*.txt`), so that everything that decides by a text, and the dump of the window, stays as it is. A text the table does not have stays English.
//!
//! What a person, an agent or a disk wrote (a conversation, a name, a file) is not a word of the window: the places that draw it hold `as_is`.
//!
//! As the look (`look.rs`) it is a thread-local for one frame (`scoped`), so that the languages of two windows in one process never mix.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    English,
    Korean,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::English, Lang::Korean];

    /// The word that the host keeps.
    pub fn word(self) -> &'static str {
        match self {
            Lang::English => "en",
            Lang::Korean => "ko",
        }
    }

    pub fn of_word(word: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.word() == word)
    }

    /// Its name, in itself.
    pub fn name(self) -> &'static str {
        match self {
            Lang::English => "English",
            Lang::Korean => "\u{d55c}\u{ad6d}\u{c5b4}",
        }
    }

    /// Its name in two letters or one, where the row has no room for the whole of it.
    pub fn short(self) -> &'static str {
        match self {
            Lang::English => "EN",
            Lang::Korean => "\u{d55c}",
        }
    }

    /// What a press on the line of the menu changes to.
    pub fn next(self) -> Lang {
        let at = Lang::ALL.iter().position(|l| *l == self).unwrap_or(0);
        Lang::ALL[(at + 1) % Lang::ALL.len()]
    }

    fn table(self) -> &'static Table {
        static ENGLISH: OnceLock<Table> = OnceLock::new();
        static KOREAN: OnceLock<Table> = OnceLock::new();
        match self {
            Lang::English => ENGLISH.get_or_init(|| Table::of(include_str!("../lang/en.txt"))),
            Lang::Korean => KOREAN.get_or_init(|| Table::of(include_str!("../lang/ko.txt"))),
        }
    }

    /// Whether a text can be one that this language says otherwise: English has only the few that the sources write in Korean.
    fn may_say(self, text: &str) -> bool {
        match self {
            Lang::English => text.chars().any(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c)),
            Lang::Korean => text.bytes().any(|b| b.is_ascii_alphabetic()),
        }
    }
}

/// The texts kept with their answers; past this many all are let go (a clock in a text makes a new one every second).
const KEPT: usize = 4000;

thread_local! {
    static NOW: Cell<Option<Lang>> = const { Cell::new(None) }; // none: every text as it is written
    static SAID: RefCell<(Lang, HashMap<String, Option<String>>)> = RefCell::new((Lang::English, HashMap::new()));
}

/// Speaks `lang` for as long as it lives and goes back to the language it found when it ends.
pub struct Scope(Option<Lang>);

pub fn scoped(lang: Lang) -> Scope {
    Scope(NOW.with(|now| now.replace(Some(lang))))
}

/// While it lives every text stays as it is written: for what is not a word of the window.
pub fn as_is() -> Scope {
    Scope(NOW.with(|now| now.replace(None)))
}

impl Drop for Scope {
    fn drop(&mut self) {
        NOW.with(|now| now.set(self.0));
    }
}

/// `text` in the language of the scope; as it is outside of one.
pub fn say(text: &str) -> Cow<'_, str> {
    let Some(lang) = NOW.with(Cell::get).filter(|lang| lang.may_say(text)) else { return Cow::Borrowed(text) };
    SAID.with(|said| {
        let mut said = said.borrow_mut();
        if said.0 != lang || said.1.len() > KEPT {
            *said = (lang, HashMap::new());
        }
        let answer = said.1.entry(text.to_string()).or_insert_with(|| lang.table().say(text, 0));
        answer.clone().map_or(Cow::Borrowed(text), Cow::Owned)
    })
}

/// A text with holes: what stands between them, and the text of the language with its own holes.
struct Form {
    parts: Vec<&'static str>,
    number: Vec<bool>, // the hole takes only what begins with a digit (`{#}`)
    into: &'static str,
}

struct Table {
    whole: HashMap<&'static str, &'static str>,
    forms: Vec<Form>, // the one with the most letters of its own first
}

impl Table {
    /// One text a line, `English => the language`; `{}` is a hole, `{#}` one that is a word beginning with a digit, `{0}` the first of the English in another place. `#` begins a remark.
    fn of(file: &'static str) -> Table {
        let (mut whole, mut forms) = (HashMap::new(), Vec::new());
        for line in file.lines().filter(|l| !l.starts_with("# ")) {
            let Some((from, into)) = line.split_once(" => ") else { continue };
            if !from.contains("{}") && !from.contains("{#}") {
                whole.insert(from, into);
                continue;
            }
            let (mut parts, mut number, mut rest) = (Vec::new(), Vec::new(), from);
            while let Some(at) = rest.find("{}").into_iter().chain(rest.find("{#}")).min() {
                let digits = rest[at..].starts_with("{#}");
                parts.push(&rest[..at]);
                number.push(digits);
                rest = &rest[at + if digits { 3 } else { 2 }..];
            }
            parts.push(rest);
            forms.push(Form { parts, number, into });
        }
        forms.sort_by_key(|f| std::cmp::Reverse(f.parts.iter().map(|p| p.len()).sum::<usize>()));
        Table { whole, forms }
    }

    /// The text in the language, or none when no part of it is known.
    fn say(&self, text: &str, depth: u8) -> Option<String> {
        let core = text.trim();
        if depth > 4 || core.is_empty() {
            return None;
        }
        let known = self.whole.get(core).map(|s| s.to_string()).or_else(|| self.forms.iter().find_map(|f| self.fill(f, core, depth)));
        let known = known.or_else(|| self.columns(core, depth)).or_else(|| self.pieces(core, " | ", depth)).or_else(|| self.pieces(core, " / ", depth)).or_else(|| self.pieces(core, ", ", depth));
        let known = known.or_else(|| self.sentences(core, depth)).or_else(|| self.pieces(core, ": ", depth)).or_else(|| self.marked(core, depth)).or_else(|| self.barred(core, depth))?;
        let lead = &text[..text.len() - text.trim_start().len()];
        Some(format!("{lead}{known}{}", &text[text.trim_end().len()..]))
    }

    fn fill(&self, form: &Form, text: &str, depth: u8) -> Option<String> {
        let (first, last) = (form.parts[0], form.parts[form.parts.len() - 1]);
        let mut rest = text.strip_prefix(first)?.strip_suffix(last)?;
        let mut held: Vec<&str> = Vec::new();
        for part in &form.parts[1..form.parts.len() - 1] {
            let at = if part.is_empty() { rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len()) } else { rest.find(part)? }; // two holes that touch: the first takes a word or a number
            held.push(&rest[..at]);
            rest = &rest[at + part.len()..];
        }
        held.push(rest);
        if held.iter().zip(&form.number).any(|(h, digits)| *digits && (h.contains(' ') || !h.starts_with(|c: char| c.is_ascii_digit()))) {
            return None;
        }
        let (mut out, mut left, mut next) = (String::new(), form.into, 0);
        while let Some(at) = left.find('{') {
            let end = at + left[at..].find('}')?;
            out.push_str(&left[..at]);
            let which = left[at + 1..end].parse().unwrap_or(next);
            next += 1;
            let hole = held.get(which)?;
            let quoted = out.ends_with(['\'', '"']); // a name in quotation marks is somebody's
            out.push_str(&(!quoted).then(|| self.say(hole, depth + 1)).flatten().unwrap_or_else(|| hole.to_string()));
            left = &left[end + 1..];
        }
        out.push_str(left);
        Some(out)
    }

    /// A line of columns or of hints, two spaces or more between them: each for itself, and a column that is shorter now is filled so that the next one stands where it stood.
    fn columns(&self, text: &str, depth: u8) -> Option<String> {
        let (mut out, mut rest, mut known) = (String::new(), text, false);
        while let Some(at) = rest.find("  ") {
            let gap = rest[at..].len() - rest[at..].trim_start_matches(' ').len();
            let said = self.say(&rest[..at], depth + 1);
            known |= said.is_some();
            let said = said.unwrap_or_else(|| rest[..at].to_string());
            let (before, now) = (columns_of(&rest[..at]) + gap, columns_of(&said));
            out.push_str(&said);
            out.push_str(&" ".repeat(if gap > 3 { before.saturating_sub(now).max(2) } else { gap }));
            rest = &rest[at + gap..];
        }
        if out.is_empty() {
            return None;
        }
        let said = self.say(rest, depth + 1);
        known |= said.is_some();
        out.push_str(said.as_deref().unwrap_or(rest));
        known.then_some(out)
    }

    fn pieces(&self, text: &str, mark: &str, depth: u8) -> Option<String> {
        if !text.contains(mark) {
            return None;
        }
        let titled = mark == " / "; // the line of a conversation begins with its title, which is somebody's
        let said: Vec<Option<String>> = text.split(mark).enumerate().map(|(i, piece)| if titled && i == 0 { None } else { self.say(piece, depth + 1) }).collect();
        let whole = titled || mark == " | " || said.iter().all(Option::is_some); // a half of a sentence is not said in another language than its other half
        (whole && said.iter().any(Option::is_some)).then(|| said.into_iter().zip(text.split(mark)).map(|(s, was)| s.unwrap_or_else(|| was.to_string())).collect::<Vec<_>>().join(mark))
    }

    /// A known text behind the mark of a line (an open or closed group, a tick box) or in the brackets of a button.
    fn marked(&self, text: &str, depth: u8) -> Option<String> {
        if let Some(word) = text.strip_prefix("[ ").and_then(|t| t.strip_suffix(" ]")) {
            return Some(format!("[ {} ]", self.say(word, depth + 1)?));
        }
        let mark = ["v ", "> ", "( ) ", "(o) ", "[ ] ", "[x] "].into_iter().find(|mark| text.starts_with(mark))?;
        Some(format!("{mark}{}", self.say(&text[mark.len()..], depth + 1)?))
    }

    /// A piece that was cut out of a line of pieces with the bar beside it.
    fn barred(&self, text: &str, depth: u8) -> Option<String> {
        let core = text.trim_matches([' ', '|']);
        if core.len() == text.len() {
            return None;
        }
        let at = text.find(core)?;
        Some(format!("{}{}{}", &text[..at], self.say(core, depth + 1)?, &text[at + core.len()..]))
    }

    /// Several sentences, each known (two may stand in the table as one): one that is not leaves all as they are.
    fn sentences(&self, text: &str, depth: u8) -> Option<String> {
        text.rmatch_indices(". ").find_map(|(at, _)| Some(format!("{} {}", self.whole.get(&text[..=at])?, self.say(&text[at + 2..], depth + 1)?))).or_else(|| {
            let at = text.find(". ")? + 1;
            Some(format!("{} {}", self.say(&text[..at], depth + 1)?, self.say(&text[at + 1..], depth)?))
        })
    }
}

fn columns_of(text: &str) -> usize {
    text.chars().map(|c| 1 + usize::from(crate::wide(c))).sum()
}

#[cfg(test)]
#[path = "../../../tests/components/gui-primitives/unit/lang_tests.rs"]
mod tests;
