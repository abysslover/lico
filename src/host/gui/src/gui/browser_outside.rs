//! The page of the browser tab in the person's own browser (`M33-P16`): a button at the right end of the bar, and one sentence when a site refuses to sign a person in here.
//!
//! Google signs nobody in from a browser that is not one of the known ones, to protect the account. Lico does not pretend to be another browser: it says so and offers the page in the browser of
//! the person, where they are signed in already. What is opened there is the page that asked for the sign-in, not the page of the refusal, which belongs to this tab alone.

use super::super::controls::{self, Rect};
use super::super::App;

const SAID: &str = "Open in your own browser";
const INK: cosmic_text::Color = cosmic_text::Color(0xFFD8_DEE8);
const PLAIN: u32 = 0xFF23_2E3E;
const ASKED: u32 = 0xFF2A_5FB8;

/// The host and the path of an address.
fn parts(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    Some((host, path.split(['?', '#']).next().unwrap_or("")))
}

/// Whether this is the page with which Google refuses to sign a person in here.
pub(super) fn sign_in_refused(url: &str) -> bool {
    parts(url).is_some_and(|(host, path)| host == "accounts.google.com" && path.contains("/signin/") && path.ends_with("/rejected"))
}

/// What the person's own browser is given for a tab that stands at `now` and was at `site` before it was asked to sign in.
fn wanted<'a>(now: &'a str, site: Option<&'a str>) -> Option<&'a str> {
    let one = if parts(now).is_some_and(|(host, _)| host == "accounts.google.com") { site.unwrap_or("https://accounts.google.com/") } else { now };
    (one.starts_with("https://") || one.starts_with("http://")).then_some(one)
}

impl App {
    fn page_now(&self) -> Option<(&str, &str)> {
        let id = self.ui.browser.active.as_deref()?;
        Some((id, self.ui.browser.tabs.iter().find(|t| t.id == id)?.row["url"].as_str()?))
    }

    /// Keeps the last page of the tab in front that was no page of the sign-in.
    fn note_site(&mut self) {
        let Some((id, url)) = self.page_now().filter(|(_, url)| parts(url).is_none_or(|(host, _)| host != "accounts.google.com")) else { return };
        if self.ui.browser.sites.get(id).is_none_or(|kept| kept != url) {
            let (id, url) = (id.to_string(), url.to_string());
            self.ui.browser.sites.retain(|tab, _| self.ui.browser.tabs.iter().any(|t| &t.id == tab));
            self.ui.browser.sites.insert(id, url);
        }
    }

    /// What the header says of a refused sign-in.
    pub(in super::super) fn sign_in_note(&self) -> Option<&'static str> {
        self.page_now().is_some_and(|(_, url)| sign_in_refused(url)).then_some("Google lets nobody sign in here: press \"Open in your own browser\"")
    }

    /// Takes the place of the button from the right end of the bar (nothing while no page is open or when the address would be left with too little) and paints it.
    pub(super) fn paint_outside(&mut self, buf: &mut [u32], width: usize, height: usize, bar: &mut Rect) {
        self.note_site();
        self.ui.browser.outside = None;
        let refused = self.sign_in_note().is_some();
        if self.page_now().is_none_or(|(_, url)| wanted(url, None).is_none()) {
            return;
        }
        let s = self.ui.scale.max(1.0);
        let Some(fs) = self.font_system.as_mut() else { return };
        let w = (self.ui.controls.width(fs, SAID) + 12.0 * s).ceil();
        if bar[2] - bar[0] < w * 2.5 {
            return;
        }
        let place = [bar[2] - w, bar[1], bar[2], bar[3]];
        bar[2] = place[0] - (2.0 * s).round();
        controls::fill(buf, width, height, place, if refused { ASKED } else { PLAIN });
        let swash = self.ui.list_swash.get_or_insert_with(cosmic_text::SwashCache::new);
        self.ui.controls.text(fs, swash, buf, width, height, place[0] + 6.0 * s, place[1], place[2] as i32, SAID, INK);
        self.ui.browser.outside = Some(place);
    }

    /// A press on the button; true when the point is on it.
    pub(super) fn outside_button(&mut self, pressed: bool) -> bool {
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        if !self.ui.browser.outside.is_some_and(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]) {
            return false;
        }
        if pressed {
            let url = self.page_now().and_then(|(id, now)| wanted(now, self.ui.browser.sites.get(id).map(String::as_str))).map(str::to_string);
            if let Some(url) = url {
                self.sidebar_open_external(&url, &url);
                self.dirty = true;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{sign_in_refused, wanted};

    #[test]
    fn the_refusal_of_google_is_known_and_no_other_page_is_taken_for_it() {
        for url in ["https://accounts.google.com/v3/signin/rejected?continue=https%3A%2F%2Fx.com&rrk=46", "https://accounts.google.com/signin/rejected"] {
            assert!(sign_in_refused(url), "{url}");
        }
        for url in ["https://accounts.google.com/v3/signin/identifier", "https://example.com/signin/rejected", "http://accounts.google.com/signin/rejected", "https://accounts.google.com.example.com/signin/rejected", ""] {
            assert!(!sign_in_refused(url), "{url}");
        }
    }

    #[test]
    fn the_page_that_asked_for_the_sign_in_is_opened_and_never_the_refusal() {
        let refusal = "https://accounts.google.com/v3/signin/rejected?x=1";
        assert_eq!(wanted(refusal, Some("https://x.com/login")), Some("https://x.com/login"));
        assert_eq!(wanted(refusal, None), Some("https://accounts.google.com/"));
        assert_eq!(wanted("https://example.com/a", Some("https://x.com/")), Some("https://example.com/a"), "any other page is opened as it stands");
        assert_eq!(wanted("about:blank", None), None);
    }
}
