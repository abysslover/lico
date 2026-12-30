//! Fonts for the transcript. A line cost about a millisecond to shape because, with the family `monospace`, cosmic-text goes through
//! every monospace face for each word and scans all installed faces again for each word the first font lacks. The face a character
//! lands on never changes, so the first monospace face is named once and each character that it lacks is looked up once. That is only
//! sound where the shape of a character does not depend on its neighbours, so a line takes this path only if every character of it is
//! on a whitelist of such characters (default-deny); any other line is shaped whole with `monospace`, the old search. Inside such a line
//! the decision is made per word, the unit that cosmic-text shapes as one run: a word of which every character is on the first monospace face
//! needs no span, a word of one character is given its face by name, and any other word (one character off the first face among several, or one
//! that does not check out) is left to the old search for that word alone.

use std::collections::HashMap;

use cosmic_text::{fontdb, Attrs, AttrsList, Buffer, Family, FontSystem, Metrics, Shaping, Stretch, Style, Weight};

type Face = (String, Weight, Style, Stretch);

const UNKNOWN: u16 = u16::MAX;

#[derive(Default)]
pub struct Faces {
    pub plain: bool, // the old search for everything (measurement client only), so a test can compare pixels
    prepared: bool,
    primary: Option<Face>, // the first monospace face
    named_base: bool,      // lines are shaped with that face by name, which gives the same glyphs as `monospace` for printable ASCII
    named: Vec<Face>,
    by_char: HashMap<char, u16>, // 0: the first monospace face, n: named[n - 1], UNKNOWN: left to the old search
    scratch: Option<Buffer>,
    pub lines: u64,
    pub probes: u64,
    pub exact: u64, // lines given whole to the old search because a character in them is not known to be independent of its neighbours
    pub w_base: u64,   // words that are all on the first monospace face: nothing to add
    pub w_single: u64, // words of one character, named by the face that `face_of` found for it
    pub w_old: u64,    // words of several characters of which one is on another face (or has none): the old search, for this word only
}

/// The words that cosmic-text 0.19 shapes (`ShapeSpan::build`): the stretches between the UAX #14 break opportunities of the line, each with its
/// trailing white space split off as words of one character. A break between two ASCII punctuation characters is not taken here (cosmic-text
/// takes it unless the pair makes a ligature), so a unit here is never smaller than a word there. Every word is shaped as ONE run when it has
/// one set of attributes, which is what the old search does, so a decision per word keeps the unit of shaping.
fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start_word = 0;
    for (end_lb, _) in unicode_linebreak::linebreaks(text) {
        if end_lb > 0 && end_lb < text.len() {
            if let (Some(a), Some(b)) = (text[..end_lb].chars().last(), text[end_lb..].chars().next()) {
                if a.is_ascii_punctuation() && b.is_ascii_punctuation() {
                    continue;
                }
            }
        }
        let mut start_lb = end_lb;
        for (i, c) in text[start_word..end_lb].char_indices().rev() {
            if c.is_whitespace() {
                start_lb = start_word + i;
            } else {
                break;
            }
        }
        if start_word < start_lb {
            out.push((start_word, start_lb));
        }
        for (i, c) in text[start_lb..end_lb].char_indices() {
            out.push((start_lb + i, start_lb + i + c.len_utf8()));
        }
        start_word = end_lb;
    }
    out
}

/// Windows has no list of what `monospace` stands for: the font list would take Courier New. The ones people see in a terminal there go first.
#[cfg(windows)]
fn name_the_monospace(db: &mut fontdb::Database) {
    let has = |name: &str| db.faces().any(|f| f.monospaced && f.families.iter().any(|(n, _)| n == name));
    let known = ["Cascadia Mono", "Consolas", "Courier New"].into_iter().find(|n| has(n)).map(str::to_string);
    if let Some(name) = known.or_else(|| db.faces().find(|f| f.monospaced).map(|f| f.families[0].0.clone())) {
        db.set_monospace_family(name);
    }
}

fn rename_duplicate_faces(db: &mut fontdb::Database) {
    let mut seen: HashMap<(String, u16, u8, u16), u32> = HashMap::new();
    let mut renamed = Vec::new();
    for f in db.faces() {
        let n = seen.entry((f.families[0].0.clone(), f.weight.0, f.style as u8, f.stretch as u16)).or_insert(0);
        *n += 1;
        if *n > 1 {
            renamed.push((f.id, *n));
        }
    }
    for (id, n) in renamed {
        let mut info = db.face(id).expect("face").clone();
        db.remove_face(id);
        for family in info.families.iter_mut() {
            family.0 = format!("{} ~{n}", family.0);
        }
        db.push_face_info(info);
    }
}

/// The font lists the tests share: every installed face, or the ones a search by the regular look can need. One scan of the machine serves all tests.
#[cfg(test)]
#[derive(Clone, Copy)]
enum Installed {
    Every,
    /// The monospace faces, and of the others the upright regular ones. The search looks at every face when a character is in none of the first ones, and it
    /// opens every file whose weight is not the asked one to see whether the weight can be set: the other weights of the CJK families were 235 of 271 MiB.
    /// `the_faces_of_the_tests_draw_what_all_the_installed_faces_draw` compares the two.
    Regular,
}

#[cfg(test)]
fn cached_db(installed: Installed, plain: bool) -> &'static (String, fontdb::Database) {
    use std::sync::OnceLock;
    type Cached = OnceLock<(String, fontdb::Database)>;
    static EVERY: [Cached; 2] = [OnceLock::new(), OnceLock::new()];
    static REGULAR: [Cached; 2] = [OnceLock::new(), OnceLock::new()];
    let cell = match installed {
        Installed::Every => &EVERY,
        Installed::Regular => &REGULAR,
    };
    cell[usize::from(plain)].get_or_init(|| match (installed, plain) {
        (Installed::Every, true) => FontSystem::new().into_locale_and_db(),
        (Installed::Regular, true) => {
            let (locale, mut db) = cached_db(Installed::Every, true).clone();
            let normal = |f: &fontdb::FaceInfo| (f.weight, f.style, f.stretch) == (Weight::NORMAL, Style::Normal, Stretch::Normal);
            let others: Vec<fontdb::ID> = db.faces().filter(|f| !f.monospaced && !normal(f)).map(|f| f.id).collect();
            others.into_iter().for_each(|id| db.remove_face(id));
            (locale, db)
        }
        (_, false) => {
            let (locale, mut db) = cached_db(installed, true).clone();
            rename_duplicate_faces(&mut db);
            (locale, db)
        }
    })
}

#[cfg(test)]
fn system_of(installed: Installed, plain: bool) -> FontSystem {
    let (locale, db) = cached_db(installed, plain);
    FontSystem::new_with_locale_and_db(locale.clone(), db.clone())
}

/// The font list of the installed fonts, with faces that share family, weight, style and stretch given distinct family names
/// (otherwise a name does not pick one face: three "Unifont Sample" faces, one of them with the emoji).
pub fn system(plain: bool) -> FontSystem {
    #[cfg(test)]
    {
        system_of(Installed::Regular, plain)
    }
    #[cfg(not(test))]
    {
        let fs = FontSystem::new(); // scans the installed fonts
        if plain {
            return fs;
        }
        let (locale, mut db) = fs.into_locale_and_db();
        #[cfg(windows)]
        name_the_monospace(&mut db);
        rename_duplicate_faces(&mut db);
        FontSystem::new_with_locale_and_db(locale, db)
    }
}

/// Characters whose face and shape do not depend on their neighbours: Latin, Greek, Cyrillic, punctuation, symbols, kana, ideographs, Hangul syllables,
/// full-width forms, emoji. A line made only of these is split into spans by character; a line with any other character (right-to-left, joined, stacked,
/// conjoining or combining text, joiners and other zero-width or directional controls, variation selectors, flags, skin tones, tags, private use, unassigned)
/// is shaped whole with the family `monospace`, the old search, so it draws what it always drew.
const INDEPENDENT: [(u32, u32); 22] = [
    (0x20, 0x7E), (0xA0, 0xAC), (0xAE, 0x2FF), (0x370, 0x482), (0x48A, 0x52F), (0x1E00, 0x1FFF), (0x2010, 0x2027), (0x2030, 0x205E), (0x2070, 0x20CF),
    (0x2100, 0x2BFF), (0x3000, 0x3029), (0x3030, 0x3098), (0x309B, 0x33FF), (0x3400, 0x4DBF), (0x4E00, 0x9FFF), (0xAC00, 0xD7A3), (0xF900, 0xFAFF),
    (0xFF01, 0xFFEF), (0x1F000, 0x1F1E5), (0x1F200, 0x1F3FA), (0x1F400, 0x1FAFF), (0x20000, 0x2FA1F),
];

fn independent(c: char) -> bool {
    let c = c as u32;
    INDEPENDENT.iter().any(|&(low, high)| (low..=high).contains(&c))
}

impl Faces {
    pub fn new(plain: bool) -> Self {
        Faces { plain, ..Default::default() }
    }

    /// The attributes of a line: the face of the first monospace font by name, and spans for the characters that it lacks; the header of another session's text in its look.
    pub fn line(&mut self, fs: &mut FontSystem, text: &str) -> AttrsList {
        let list = self.faces_of(fs, text);
        super::panel::sendto::tint(list, text)
    }

    fn faces_of(&mut self, fs: &mut FontSystem, text: &str) -> AttrsList {
        self.lines += 1;
        if self.plain {
            return AttrsList::new(&Attrs::new().family(Family::Monospace));
        }
        self.prepare(fs);
        let base = self.base();
        let mut list = AttrsList::new(&base);
        if text.bytes().all(|b| (0x20..0x7F).contains(&b)) {
            return list;
        }
        if !text.chars().all(independent) {
            return self.whole();
        }
        // one decision per word: all on the first monospace face -> nothing; one character -> its face by name (the old search ranks the faces by
        // this one character, which is what `face_of` asked); anything else -> the old search for this word
        for (start, end) in words(text) {
            let (mut n, mut all_primary, mut last) = (0usize, true, 0u16);
            for c in text[start..end].chars() {
                let k = if c.is_ascii() { 0 } else { self.face_of(fs, c) };
                n += 1;
                last = k;
                all_primary &= k == 0;
            }
            if all_primary {
                self.w_base += 1;
            } else if n == 1 && last != UNKNOWN {
                self.w_single += 1;
                self.span(&mut list, Some((start, end, last)));
            } else {
                self.w_old += 1;
                list.add_span(start..end, &Attrs::new().family(Family::Monospace));
            }
        }
        list
    }

    /// The old search for a whole line.
    fn whole(&mut self) -> AttrsList {
        self.exact += 1;
        AttrsList::new(&Attrs::new().family(Family::Monospace))
    }

    fn base(&self) -> Attrs<'_> {
        match &self.primary {
            Some(face) if self.named_base => Attrs::new().family(Family::Name(&face.0)).weight(face.1).style(face.2).stretch(face.3),
            _ => Attrs::new().family(Family::Monospace),
        }
    }

    fn span(&self, list: &mut AttrsList, run: Option<(usize, usize, u16)>) {
        match run {
            Some((start, end, k)) if k != 0 => {
                let (name, weight, style, stretch) = &self.named[k as usize - 1];
                list.add_span(start..end, &Attrs::new().family(Family::Name(name)).weight(*weight).style(*style).stretch(*stretch));
            }
            _ => {}
        }
    }

    fn prepare(&mut self, fs: &mut FontSystem) {
        if self.prepared {
            return;
        }
        self.prepared = true;
        self.scratch = Some(Buffer::new(fs, Metrics::new(15.0, 18.0)));
        let query = fontdb::Query { families: &[fontdb::Family::Monospace], ..Default::default() };
        self.primary = fs.db().query(&query).and_then(|id| fs.db().face(id).map(|f| (f.families[0].0.clone(), f.weight, f.style, f.stretch)));
        let Some(face) = self.primary.clone() else { return };
        // the name must give what `monospace` gives for every printable ASCII character
        let ascii: String = (0x20u8..0x7F).map(char::from).collect();
        let by_family = self.glyphs(fs, &ascii, &Attrs::new().family(Family::Monospace));
        let by_name = self.glyphs(fs, &ascii, &Attrs::new().family(Family::Name(&face.0)).weight(face.1).style(face.2).stretch(face.3));
        self.named_base = by_family.len() == ascii.len() && by_family == by_name && by_family.iter().all(|g| g.1 != 0);
    }

    fn glyphs(&mut self, fs: &mut FontSystem, text: &str, attrs: &Attrs) -> Vec<(fontdb::ID, u16, u32)> {
        let scratch = self.scratch.as_mut().expect("scratch");
        scratch.set_text(text, attrs, Shaping::Advanced, None);
        scratch.shape_until_scroll(fs, true);
        scratch.layout_runs().flat_map(|r| r.glyphs.iter().map(|g| (g.font_id, g.glyph_id, g.w.to_bits())).collect::<Vec<_>>()).collect()
    }

    fn font_of(&mut self, fs: &mut FontSystem, text: &str, attrs: &Attrs) -> Option<fontdb::ID> {
        let scratch = self.scratch.as_mut().expect("scratch");
        scratch.set_text(text, attrs, Shaping::Advanced, None);
        scratch.shape_until_scroll(fs, true);
        scratch.layout_runs().next().and_then(|r| r.glyphs.first().filter(|g| g.glyph_id != 0).map(|g| g.font_id))
    }

    /// Where a character is drawn: 0 for the first monospace face, else the numbered face that the old search gives it, or UNKNOWN.
    fn face_of(&mut self, fs: &mut FontSystem, c: char) -> u16 {
        if let Some(&k) = self.by_char.get(&c) {
            return k;
        }
        self.probes += 1;
        let mut utf8 = [0u8; 4];
        let text: &str = c.encode_utf8(&mut utf8);
        let wanted = self.font_of(fs, text, &Attrs::new().family(Family::Monospace));
        let face = wanted.and_then(|id| fs.db().face(id).map(|f| (f.families[0].0.clone(), f.weight, f.style, f.stretch)));
        // the name must pick this very face: shape the character with it and compare; a character that does not check out keeps the old search
        let k = match face {
            None => UNKNOWN,
            Some(face) if Some(&face) == self.primary.as_ref() => 0,
            Some(face) => {
                let by_name = Attrs::new().family(Family::Name(&face.0)).weight(face.1).style(face.2).stretch(face.3);
                if self.font_of(fs, text, &by_name) == wanted {
                    match self.named.iter().position(|n| *n == face) {
                        Some(i) => i as u16 + 1,
                        None => {
                            self.named.push(face);
                            self.named.len() as u16
                        }
                    }
                } else {
                    UNKNOWN
                }
            }
        };
        self.by_char.insert(c, k);
        k
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/fonts_tests.rs"]
mod tests;
