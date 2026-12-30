//! The language of the window (`M33-P06`): the line of the menu that goes round the languages, what a choice asks of the host (there and in the box of `lang_box.rs`), and which lines of a panel are somebody's own words, which no language touches.
//! The words themselves are `lico_gui_primitives::lang`.

use lico_gui_primitives::lang::{self, Lang};
use serde_json::{json, Value};

use super::dashboard_ui::Row;
use super::panel::{Panel, Step};
use super::App;

/// The line of the menu: the word in both languages, so that whoever cannot read the one finds it by the other.
pub(crate) fn label(lang: Lang) -> String {
    match lang {
        Lang::English => format!("Language (\u{c5b8}\u{c5b4}): {}", lang.name()),
        Lang::Korean => format!("\u{c5b8}\u{c5b4} (Language): {}", lang.name()),
    }
}

/// The lines of a panel's body that are not the window's words: the text of a request, of a file, or of a card, which are shown as they came.
fn own_lines(p: &Panel, lines: usize) -> std::ops::Range<usize> {
    match p.step {
        Step::Card => 3..lines.saturating_sub(2), // (what is asked, the bytes and a blank line stand before it; a blank line and the keys after it)
        Step::Files if p.files.as_ref().is_some_and(|f| f.preview.is_some()) => 2..lines.saturating_sub(2),
        _ => 0..0,
    }
}

impl App {
    /// A press on the line of the menu: the next language.
    pub(crate) fn cycle_language(&mut self) {
        self.choose_language(self.ui.language.next());
    }

    /// The words of the window are `lang` at once, kept by the host. When the host does not answer the window still changes, and says that it was not kept.
    pub(crate) fn choose_language(&mut self, lang: Lang) {
        let reply = self.host_call(json!({"op": "settings.set", "language": lang.word()}));
        if reply["ok"] == json!(1) {
            self.sync_settings(&reply["settings"]);
            self.ui.flash = Some(format!("{}.", label(self.ui.language)));
        } else {
            self.set_language(lang);
            self.ui.flash = Some(format!("{} (not kept: the host did not answer).", label(self.ui.language)));
        }
        self.dirty = true;
    }

    /// The language the host keeps, from the settings it reports (no `language` is English).
    pub(crate) fn sync_language(&mut self, settings: &Value) {
        self.set_language(settings["language"].as_str().and_then(Lang::of_word).unwrap_or_default());
    }

    fn set_language(&mut self, lang: Lang) {
        if lang != self.ui.language {
            self.ui.language = lang;
            self.ui.composed = None;
            self.dirty = true;
        }
    }

    /// The body of the open panel in the person's language.
    pub(crate) fn panel_said(&self, body: &[String]) -> Vec<String> {
        let Some(p) = self.ui.panel.as_ref() else { return body.iter().map(|l| lang::say(l).into_owned()).collect() };
        let own = own_lines(p, body.len());
        let card = p.dashboard.as_ref().filter(|d| d.expanded.is_some()).map(|_| self.dashboard_rows());
        let of_card = |i: usize| card.as_ref().is_some_and(|rows| rows.get(i).is_some_and(|(text, row)| *row == Row::Nothing && !self.card_says(text)));
        body.iter().enumerate().map(|(i, l)| if own.contains(&i) || (p.step == Step::Card && i == 0) || of_card(i) || self.provider_install_verbatim_line(i) { l.clone() } else { lang::say(l).into_owned() }).collect()
    }

    /// Whether a line of an open card that nobody can press is the window's and not the asker's: what the last action did, and that the card is gone.
    pub(crate) fn card_says(&self, text: &str) -> bool {
        let said = text.trim();
        said == "This question is gone." || self.dashboard_ref().is_some_and(|d| !d.line.is_empty() && d.line == said)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/lang_host_tests.rs"]
mod tests;
