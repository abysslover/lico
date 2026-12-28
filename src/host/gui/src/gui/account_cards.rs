//! The account screen as pictures (`M24-P03`). The list of accounts is a card for each account (the provider's picture, its label, a star on the default one, a disc for what is left of its
//! quota) and a card with a plus for a new one; the page of one account is five pictures (a key to sign in, a pencil to rename, a star to make it the default, a bin to remove it and a bin
//! with a cross to remove it and end its sessions), each a target of its own. The text lines stay the model (the keys `1`..`9`, `A`, `S`, `R`, `F`, `D` and `E`, the dump and the notices read
//! them): a veil of the window's own ground covers them and the pictures are painted over it, as the wizard's boxes are (`wizard_cards.rs`). The first screen of a new account is three pictures
//! too, the provider (Claude, agy, Codex; `M25-P11`), over blank lines that the text keeps for them; the line of the provider under them stays the model that the dump and Tab read. Nothing
//! here reads the host.

use cosmic_text::{Color, SwashCache};

use super::super::super::controls::{self, Action};
use super::super::super::panel::{Step, PROVIDER_LINES};
use super::super::super::signin_ui::Mark;
use super::super::super::{App, BACKGROUND};
use super::icons::{self, Icon};
use super::picker::{draw_tiles, tile_rects, Look, FILL, GREY_INK, INK};

const DIM: u32 = 0xFF8A_94A0;
const OK: u32 = 0xFF68_E0A8;
const LOW: u32 = 0xFFE0_A040;
const CRITICAL: u32 = 0xFFE0_5A5A;
/// How many accounts the list shows as cards: the digit keys name them (`1`..`9`).
pub(crate) const MAX_CARDS: usize = 9;
/// The providers a new account may be of, in the owner's order, each with its picture and its word: sign-in is the program's own OAuth for each of them, and no other way.
pub(crate) const PROVIDERS: [(&str, Icon, &str); 3] = [("claude", Icon::Claude, "Claude"), ("agy", Icon::Agy, "agy"), ("codex", Icon::Codex, "Codex")];

/// What is left of an account's quota, as a colour: none when the host does not say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    None,
    Ok,
    Low,
    Critical,
}

/// One card of the list: the line of the text it covers, the picture, what it says, and whether it is the default and how much is left.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AcctCard {
    pub(crate) line: usize,
    pub(crate) icon: Icon,
    pub(crate) text: String,
    pub(crate) default: bool,
    pub(crate) tone: Tone,
    /// The card with the plus: a new account.
    pub(crate) plus: bool,
    /// The account this card is (empty for the plus) and whether its login is lost: a key is drawn on the card and a click on it opens the sign-in (`M25-P23b`).
    pub(crate) account: String,
    pub(crate) lost: bool,
    /// The host says the account is signed in: the green key, a picture only (`M25-P25`).
    pub(crate) signed_in: bool,
}

/// One of the five pictures of an account's page: the key that does the same, its word, and whether a second click is wanted (a removal that was asked for once).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AcctButton {
    pub(crate) icon: Icon,
    pub(crate) key: char,
    pub(crate) word: &'static str,
    pub(crate) pending: bool,
}

/// One of the three pictures of the providers on the screen of a new account: which provider it chooses, whether it is the one chosen now, and whether it can be chosen (the picture of a
/// program that is not on this machine is grey).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProviderButton {
    pub(crate) provider: &'static str,
    pub(crate) icon: Icon,
    pub(crate) word: &'static str,
    pub(crate) chosen: bool,
    pub(crate) enabled: bool,
}

/// The tone of what is left: the host's own words for it are `CRITICAL` under 5 percent and `LOW` under 20 (`format_quota_detail`), of the weekly figure and the five-hour one.
pub(crate) fn tone_of(weekly: Option<u8>, short: Option<u8>) -> Tone {
    match [weekly, short].into_iter().flatten().min() {
        None => Tone::None,
        Some(left) if left < 5 => Tone::Critical,
        Some(left) if left < 20 => Tone::Low,
        Some(_) => Tone::Ok,
    }
}

/// Where the key of a lost login is on the card `r` of an account at scale `s`: at the right end, left of the disc of the quota when there is one.
pub(crate) fn key_rect(r: [f32; 4], s: f32, with_disc: bool) -> [f32; 4] {
    let h = r[3] - r[1];
    let right = r[2] - (8.0 * s).round() - if with_disc { h } else { 0.0 };
    [right - h, r[1], right, r[3]]
}

/// Where the key is drawn inside the target `key`: the picture is a wide shape that fills little of its square, so it is drawn in a square half as big again, about the same centre (it stays inside the height of the
/// card: the ring is a bit more than half of the square's side).
pub(crate) fn key_ink(key: [f32; 4]) -> [f32; 4] {
    let (cx, cy, half) = ((key[0] + key[2]) * 0.5, (key[1] + key[3]) * 0.5, (key[2] - key[0]) * 0.75);
    [cx - half, cy - half, cx + half, cy + half]
}

fn icon_of(provider: &str) -> Icon {
    match provider {
        "claude" => Icon::Claude,
        "codex" => Icon::Codex,
        "agy" => Icon::Agy,
        "local" => Icon::Local,
        _ => Icon::Account,
    }
}

impl App {
    /// The cards of the list (`Step::Accounts`), in the order of the lines they cover: an account is the line of its number, and the card of a new account is the line of the key `A` (two lines
    /// under the last account, or under the sentence that says there is none). Empty on any other screen.
    pub(crate) fn account_cards(&self) -> Vec<AcctCard> {
        let Some(p) = self.ui.panel.as_ref().filter(|p| p.step == Step::Accounts) else { return Vec::new() };
        let mut cards: Vec<AcctCard> = p
            .accounts
            .iter()
            .take(MAX_CARDS)
            .enumerate()
            .map(|(line, a)| {
                let (weekly, short) = self.ui.quotas.get(&a.0).copied().unwrap_or((None, None));
                AcctCard { line, icon: icon_of(&a.1), text: self.acct_display(a), default: a.3, tone: tone_of(weekly, short), plus: false, account: a.0.clone(), lost: self.signin_mark(&a.0) == Mark::Lost, signed_in: self.signin_mark(&a.0) == Mark::In }
            })
            .collect();
        cards.push(AcctCard { line: p.accounts.len().clamp(1, MAX_CARDS) + 1, icon: Icon::Plus, text: "New account".into(), default: false, tone: Tone::None, plus: true, account: String::new(), lost: false, signed_in: false });
        cards
    }

    /// The six pictures of an account's page (`Step::Actions`): the same six things as the keys `S`, `R`, `F`, `K`, `D` and `E`. Empty on any other screen.
    pub(crate) fn account_buttons(&self) -> Vec<AcctButton> {
        let Some(p) = self.ui.panel.as_ref().filter(|p| p.step == Step::Actions) else { return Vec::new() };
        [(Icon::Key, 's', "Sign in"), (Icon::Pencil, 'r', "Rename"), (Icon::Star, 'f', "Default"), (Icon::Box, 'k', "Keyring"), (Icon::Trash, 'd', "Remove"), (Icon::TrashX, 'e', "Wipe")]
            .into_iter()
            .map(|(icon, key, word)| AcctButton { icon, key, word, pending: p.confirm == Some(key) })
            .collect()
    }

    /// The three pictures of the providers on the screen of a new account that the Accounts list opened (`Step::Label` with no form: a new account that the form asks for is of the provider the
    /// form is on). Empty on any other screen.
    pub(crate) fn provider_buttons(&self) -> Vec<ProviderButton> {
        let Some(p) = self.ui.panel.as_ref().filter(|p| p.step == Step::Label && p.form.is_none()) else { return Vec::new() };
        PROVIDERS.iter().map(|&(provider, icon, word)| ProviderButton { provider, icon, word, chosen: p.provider == provider, enabled: self.provider_enabled_for_account(p, provider) }).collect()
    }

    /// Chooses the provider of picture `i`: a grey one is not taken and says why (offering on-demand install). The program of agy runs on this machine only, so the host chosen for another provider is dropped with it.
    pub(crate) fn provider_pick(&mut self, i: usize) {
        let Some(b) = self.provider_buttons().into_iter().nth(i) else { return };
        if !b.enabled {
            let already_offered = self.ui.panel.as_ref().and_then(|p| self.offered_install_for_panel(p)) == Some(b.provider);
            if already_offered {
                let label = self.ed.text().trim().to_string();
                self.open_provider_install(b.provider, super::super::super::provider_install_ui::ReturnTo::AddAccount { from_form: false, label });
                return;
            }
            if let Some(p) = self.ui.panel.as_mut() {
                p.notice = format!("{} is not installed on this machine.", b.word);
            }
            self.offer_provider_install(b.provider);
            return;
        }
        self.clear_provider_install_offer();
        let Some(p) = self.ui.panel.as_mut() else { return };
        p.provider = b.provider.into();
        if b.provider == "agy" {
            p.new_ssh_host = None;
        }
        p.notice.clear();
    }

    /// Tab (`by` 1) and Shift+Tab (`by` -1) on the screen of a new account: the next picture that can be chosen, round the three.
    pub(crate) fn cycle_label_provider(&mut self, by: isize) {
        let buttons = self.provider_buttons();
        let (n, now) = (buttons.len() as isize, buttons.iter().position(|b| b.chosen).unwrap_or(0) as isize);
        if let Some(next) = (1..n).map(|k| (now + k * by).rem_euclid(n) as usize).find(|&i| buttons[i].enabled) {
            self.provider_pick(next);
            self.dirty = true;
        }
    }

    /// A click on one of the six pictures of an account's page (the same as the key that does it) or on one of the three of the providers: true when the action was one of these. (A click on
    /// a card of the list needs no target of its own: a card covers the line of its text, and the click on that line already opens the account or adds one, `accounts_or_label_click`.)
    pub(crate) fn account_click(&mut self, action: &Action) -> bool {
        match action {
            Action::AccountAct(key) => self.panel_choice(Step::Actions, *key),
            Action::ProviderPick(i) => self.provider_pick(*i),
            Action::LoginAct(key) => self.login_act(*key),
            _ => return false,
        }
        self.dirty = true;
        true
    }

    /// The cards of the list, or the pictures of an account's page, over the lines of the text they stand for.
    pub(super) fn account_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        self.ui.toolbar_geom.acct.clear();
        let step = self.ui.panel.as_ref().map(|p| p.step);
        if step != Some(Step::Login) {
            self.ui.toolbar_geom.login.clear();
        }
        match step {
            Some(Step::Accounts) => self.account_list_paint(buf, width, height, list_w, s),
            Some(Step::Actions) => self.account_page_paint(buf, width, height, list_w, s),
            Some(Step::Label) => self.provider_paint(buf, width, height, list_w, s),
            Some(Step::Login) => self.login_paint(buf, width, height, list_w, s),
            _ => {}
        }
    }

    pub(crate) fn line_range(&self, line: usize) -> Option<(f32, f32)> {
        self.ui.hit_lines.iter().find(|l| l.2 == line).map(|l| (l.0, l.1))
    }

    fn account_list_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        let cards = self.account_cards();
        let none_yet = self.ui.panel.as_ref().is_some_and(|p| p.accounts.is_empty());
        let (x_text, char_w) = (list_w as f32 + 4.0 * s, self.char_w() * s);
        let sentence = if none_yet { self.line_range(0) } else { None };
        let lines: Vec<Option<(f32, f32)>> = cards.iter().map(|c| self.line_range(c.line)).collect();
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        if let Some((y0, y1)) = sentence {
            controls::fill(buf, width, height, [list_w as f32 + 1.0, y0, width as f32, y1], BACKGROUND); // "No account yet: ..." is said by the empty list and the plus
        }
        let mut rects = Vec::new();
        for (card, range) in cards.iter().zip(&lines) {
            let Some(&(y0, y1)) = range.as_ref() else { continue };
            controls::fill(buf, width, height, [list_w as f32 + 1.0, y0, width as f32, y1], BACKGROUND); // the veil over the text of the line
            let air = s.round().max(1.0);
            let h = (y1 - y0) - 2.0 * air;
            let label_h = (controls.font_px + 4.0) * controls.scale;
            let pad = (8.0 * s).round();
            let text_w = controls.width(fs, &card.text);
            let want = pad * 3.0 + h + text_w + if card.default { h } else { 0.0 } + if card.tone != Tone::None { h } else { 0.0 } + if card.lost || card.signed_in { h + pad } else { 0.0 };
            let right = (x_text + want.max(18.0 * char_w)).min(width as f32 - 4.0 * s);
            let r = [x_text, y0 + air, right, y1 - air];
            controls::fill(buf, width, height, r, FILL);
            let x = r[0] + pad;
            icons::draw(buf, width, height, card.icon, [x, r[1], x + h, r[3]], INK, FILL);
            let x = x + h + pad;
            let x = x + controls.text(fs, swash, buf, width, height, x, r[1] + (h - label_h) * 0.5, (r[2] - 2.0 * pad) as i32, &card.text, Color(INK));
            if card.default {
                let star = [x + pad * 0.5, r[1], x + pad * 0.5 + h, r[3]];
                icons::draw(buf, width, height, Icon::Star, star, LOW, FILL);
                controls.note(star, "The account new sessions run on");
            }
            if card.tone != Tone::None {
                let (colour, says) = match card.tone {
                    Tone::Critical => (CRITICAL, "Less than 5% of the quota is left"),
                    Tone::Low => (LOW, "Less than 20% of the quota is left"),
                    _ => (OK, "20% of the quota or more is left"),
                };
                let (cx, cy, radius) = (r[2] - pad - h * 0.25, (r[1] + r[3]) * 0.5, h * 0.2);
                let rows = (2.0 * radius).ceil() as i32;
                for k in 0..rows {
                    let dy = k as f32 + 0.5 - radius;
                    let half = (radius * radius - dy * dy).max(0.0).sqrt();
                    controls::fill(buf, width, height, [cx - half, cy - radius + k as f32, cx + half, cy - radius + k as f32 + 1.0], colour);
                }
                controls.note([r[2] - pad - h * 0.5, r[1], r[2] - pad, r[3]], says);
            }
            if card.lost || card.signed_in {
                let key = key_rect(r, s, card.tone != Tone::None);
                icons::draw(buf, width, height, Icon::Key, key_ink(key), if card.lost { CRITICAL } else { OK }, FILL);
                if card.lost {
                    controls.target(key, Action::SignIn(card.account.clone())); // on top of the card's line: the red key opens the sign-in of this account; the green one is only a picture
                } else {
                    controls.note(key, "The account is signed in");
                }
            }
            rects.push(r);
        }
        self.ui.toolbar_geom.acct = rects;
    }

    fn account_page_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        let buttons = self.account_buttons();
        let band = [self.line_range(0), self.line_range(buttons.len().saturating_sub(1))];
        let (Some(first), Some(last)) = (band[0], band[1]) else { return };
        controls::fill(buf, width, height, [list_w as f32 + 1.0, first.0, width as f32, last.1], BACKGROUND); // the veil over the lines of keys
        let rects = tile_rects([list_w as f32 + 4.0 * s, first.0, width as f32 - 4.0 * s, last.1], s, buttons.len());
        let (mouse, char_w) = ((self.ui.mouse.0 as f32, self.ui.mouse.1 as f32), self.char_w() * s);
        let hover = rects.iter().position(|r| mouse.0 >= r[0] && mouse.0 < r[2] && mouse.1 >= r[1] && mouse.1 < r[3]);
        let looks: Vec<Look> = buttons.iter().enumerate().map(|(i, b)| Look { icon: b.icon, enabled: true, focused: b.pending, hovered: hover == Some(i) }).collect();
        draw_tiles(buf, width, height, s, &rects, &looks);
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let label_h = (controls.font_px + 4.0) * controls.scale;
        for (b, r) in buttons.iter().zip(&rects) {
            let word = if b.pending { "Sure?" } else { b.word };
            let w = controls.width(fs, word);
            let x = (r[0] + (r[2] - r[0] - w) * 0.5).max(r[0] + char_w * 0.25);
            controls.text(fs, swash, buf, width, height, x, r[3] - label_h - 2.0 * s, r[2] as i32, word, Color(if b.pending { INK } else { DIM }));
            controls.target(*r, Action::AccountAct(b.key));
        }
        self.ui.toolbar_geom.tiles = rects;
        self.ui.toolbar_geom.tile_hover = hover;
    }

    /// The three pictures of the providers over the blank lines the text keeps for them, each with its word under it and a target of its own; the one chosen has the ring.
    fn provider_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        let buttons = self.provider_buttons();
        if buttons.is_empty() {
            return;
        }
        let band = [self.line_range(0), self.line_range(PROVIDER_LINES - 1)];
        let (Some(first), Some(last)) = (band[0], band[1]) else { return };
        controls::fill(buf, width, height, [list_w as f32 + 1.0, first.0, width as f32, last.1], BACKGROUND); // the veil over the blank lines
        let rects = tile_rects([list_w as f32 + 4.0 * s, first.0, width as f32 - 4.0 * s, last.1], s, buttons.len());
        let (mouse, char_w) = ((self.ui.mouse.0 as f32, self.ui.mouse.1 as f32), self.char_w() * s);
        let hover = rects.iter().position(|r| mouse.0 >= r[0] && mouse.0 < r[2] && mouse.1 >= r[1] && mouse.1 < r[3]);
        let looks: Vec<Look> = buttons.iter().enumerate().map(|(i, b)| Look { icon: b.icon, enabled: b.enabled, focused: b.chosen, hovered: hover == Some(i) }).collect();
        draw_tiles(buf, width, height, s, &rects, &looks);
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let label_h = (controls.font_px + 4.0) * controls.scale;
        for (b, r) in buttons.iter().zip(&rects) {
            let w = controls.width(fs, b.word);
            let x = (r[0] + (r[2] - r[0] - w) * 0.5).max(r[0] + char_w * 0.25);
            controls.text(fs, swash, buf, width, height, x, r[3] - label_h - 2.0 * s, r[2] as i32, b.word, Color(if b.enabled { DIM } else { GREY_INK }));
        }
        for (i, r) in rects.iter().enumerate() {
            controls.target(*r, Action::ProviderPick(i));
        }
        self.ui.toolbar_geom.tiles = rects;
        self.ui.toolbar_geom.tile_hover = hover;
    }

    /// The account screen for the window dump: the cards of the list and the pictures of a page with the rectangles they were painted at (none before the first frame).
    pub(crate) fn acct_json(&self) -> serde_json::Value {
        use serde_json::json;
        let rect = |r: Option<&[f32; 4]>| r.map(|r| json!(r));
        let cards: Vec<_> = self
            .account_cards()
            .iter()
            .enumerate()
            .map(|(i, c)| json!({"line": c.line, "icon": c.icon.name(), "text": c.text, "default": c.default, "tone": format!("{:?}", c.tone).to_lowercase(), "plus": c.plus, "account": c.account, "lost": c.lost, "signed_in": c.signed_in, "rect": rect(self.ui.toolbar_geom.acct.get(i)), "key_rect": self.ui.toolbar_geom.acct.get(i).filter(|_| c.lost || c.signed_in).map(|r| key_rect(*r, self.ui.scale.max(1.0), c.tone != Tone::None))}))
            .collect();
        let buttons: Vec<_> = self
            .account_buttons()
            .iter()
            .enumerate()
            .map(|(i, b)| json!({"icon": b.icon.name(), "key": b.key.to_string(), "word": b.word, "pending": b.pending, "rect": rect(self.ui.toolbar_geom.tiles.get(i))}))
            .collect();
        let providers: Vec<_> = self
            .provider_buttons()
            .iter()
            .enumerate()
            .map(|(i, b)| json!({"provider": b.provider, "icon": b.icon.name(), "word": b.word, "chosen": b.chosen, "enabled": b.enabled, "rect": rect(self.ui.toolbar_geom.tiles.get(i))}))
            .collect();
        json!({"cards": cards, "buttons": buttons, "providers": providers, "login": self.login_json()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::scroll_oracle::app;

    fn acct(id: &str, provider: &str, label: &str, default: bool) -> (String, String, String, bool) {
        (id.into(), provider.into(), label.into(), default)
    }

    /// A window with the accounts screen open on these accounts (no host: they are put in by hand).
    fn list(accounts: Vec<(String, String, String, bool)>) -> App {
        let mut app = app(1.0, false);
        app.panel_open(Step::Accounts);
        app.ui.panel.as_mut().unwrap().accounts = accounts;
        app
    }

    fn three() -> App {
        list(vec![acct("a1", "claude", "Work", true), acct("a2", "codex", "Home", true), acct("a3", "claude", "Other", false)])
    }

    #[test]
    fn a_card_of_an_account_whose_login_is_lost_says_so_and_the_card_of_a_new_account_never_does() {
        let mut app = three();
        assert!(app.account_cards().iter().all(|c| !c.lost), "nothing is lost until the host says so");
        app.ui.signin.signed_out.insert("a2".into());
        let lost: Vec<(String, bool)> = app.account_cards().iter().map(|c| (c.account.clone(), c.lost)).collect();
        assert_eq!(lost, [("a1".to_string(), false), ("a2".to_string(), true), ("a3".to_string(), false), (String::new(), false)], "the plus has no account");
    }

    #[test]
    fn a_card_of_an_account_the_host_says_is_signed_in_has_the_green_key_and_a_lost_one_the_red_key_never_both() {
        let mut app = three();
        app.signin_note_accounts(&[serde_json::json!({"account": "a1", "signed_in": true}), serde_json::json!({"account": "a2", "signed_in": false}), serde_json::json!({"account": "a3", "signed_in": null})]);
        let keys: Vec<(String, bool, bool)> = app.account_cards().iter().map(|c| (c.account.clone(), c.lost, c.signed_in)).collect();
        assert_eq!(keys, [("a1".to_string(), false, true), ("a2".to_string(), true, false), ("a3".to_string(), false, false), (String::new(), false, false)], "green = signed in, red = lost, none = not known, and the plus has none");
    }

    #[test]
    fn the_key_is_drawn_half_as_big_again_about_the_centre_of_its_target_and_its_ring_stays_inside_the_card() {
        for s in [1.0_f32, 2.0] {
            let card = [10.0 * s, 100.0, 300.0 * s, 100.0 + 16.0 * s];
            let target = key_rect(card, s, true);
            let ink = key_ink(target);
            let side = ink[2] - ink[0];
            assert!((side - 1.5 * (target[2] - target[0])).abs() < 0.01 && (ink[3] - ink[1] - side).abs() < 0.01, "a square half as big again at {s}");
            assert!(((ink[0] + ink[2]) - (target[0] + target[2])).abs() < 0.01 && ((ink[1] + ink[3]) - (target[1] + target[3])).abs() < 0.01, "about the same centre at {s}");
            assert!(side * 0.54 <= card[3] - card[1], "the ring (about 0.54 of the side) is not taller than the card at {s}");
        }
    }

    #[test]
    fn the_key_of_a_lost_login_lies_at_the_right_end_of_the_card_left_of_the_quota_disc() {
        for s in [1.0_f32, 2.0] {
            let card = [10.0 * s, 100.0, 300.0 * s, 100.0 + 30.0 * s];
            for disc in [false, true] {
                let k = key_rect(card, s, disc);
                assert!(k[0] >= card[0] && k[2] <= card[2] && k[1] == card[1] && k[3] == card[3] && k[2] > k[0], "inside the card at {s}, disc {disc}: {k:?}");
                assert_eq!(k[2] - k[0], card[3] - card[1], "a square of the card's height");
            }
            assert_eq!(key_rect(card, s, true)[2], key_rect(card, s, false)[2] - (card[3] - card[1]), "the disc of the quota takes the right end, the key is left of it");
        }
    }

    #[test]
    fn what_is_left_of_a_quota_is_a_tone_by_the_least_of_the_two_figures() {
        assert_eq!(tone_of(None, None), Tone::None);
        assert_eq!(tone_of(Some(3), None), Tone::Critical);
        assert_eq!(tone_of(Some(100), Some(4)), Tone::Critical, "the least counts, the short figure too");
        assert_eq!(tone_of(Some(5), None), Tone::Low, "under 5 is critical, 5 is not");
        assert_eq!(tone_of(Some(19), Some(80)), Tone::Low);
        assert_eq!(tone_of(None, Some(20)), Tone::Ok);
        assert_eq!(tone_of(Some(90), Some(60)), Tone::Ok);
    }

    #[test]
    fn the_list_is_a_card_for_each_account_in_the_line_of_its_number_and_a_plus_two_lines_under_the_last() {
        let mut app = three();
        app.ui.quotas.insert("a2".into(), (Some(3), Some(50)));
        app.ui.ssh_hosts.insert("a3".into(), "far".into());
        let cards = app.account_cards();
        assert_eq!(cards.iter().map(|c| (c.line, c.icon, c.plus)).collect::<Vec<_>>(), [(0, Icon::Claude, false), (1, Icon::Codex, false), (2, Icon::Claude, false), (4, Icon::Plus, true)]);
        assert_eq!(cards.iter().map(|c| c.default).collect::<Vec<_>>(), [true, true, false, false]);
        assert_eq!(cards.iter().map(|c| c.tone).collect::<Vec<_>>(), [Tone::None, Tone::Critical, Tone::None, Tone::None]);
        assert_eq!(cards[2].text, "Other [ssh: far]", "an account on an ssh host says so, as the line does");
        assert_eq!(cards[3].text, "New account");
    }

    #[test]
    fn with_no_account_there_is_only_the_plus_under_the_sentence_and_with_more_than_nine_only_nine_are_cards() {
        let none = list(Vec::new());
        assert_eq!(none.account_cards().iter().map(|c| (c.line, c.plus)).collect::<Vec<_>>(), [(2, true)], "the sentence is line 0, a blank line 1, the key A line 2");
        let many = list((1..=11).map(|i| acct(&format!("a{i}"), "claude", &format!("L{i}"), i == 1)).collect());
        let cards = many.account_cards();
        assert_eq!(cards.len(), 10, "nine accounts and the plus: the digit keys name nine");
        assert_eq!(cards[9].line, 10);
    }

    #[test]
    fn there_are_no_cards_and_no_pictures_on_any_other_screen() {
        let mut app = app(1.0, false);
        assert!(app.account_cards().is_empty() && app.account_buttons().is_empty());
        app.panel_open(Step::Accounts);
        assert!(app.account_buttons().is_empty(), "the list has cards, not the six pictures");
        app.ui.panel.as_mut().unwrap().step = Step::Actions;
        assert!(app.account_cards().is_empty(), "the page has the six pictures, not cards");
    }

    #[test]
    fn an_accounts_page_has_six_pictures_for_the_six_keys_and_the_one_asked_for_once_is_pending() {
        let mut app = three();
        app.ui.panel.as_mut().unwrap().step = Step::Actions;
        let b = app.account_buttons();
        assert_eq!(b.iter().map(|b| (b.icon, b.key)).collect::<Vec<_>>(), [(Icon::Key, 's'), (Icon::Pencil, 'r'), (Icon::Star, 'f'), (Icon::Box, 'k'), (Icon::Trash, 'd'), (Icon::TrashX, 'e')]);
        assert!(b.iter().all(|b| !b.pending));
        assert_eq!(b.iter().map(|b| b.word).collect::<Vec<_>>(), ["Sign in", "Rename", "Default", "Keyring", "Remove", "Wipe"]);
        app.ui.panel.as_mut().unwrap().confirm = Some('e');
        assert_eq!(app.account_buttons().iter().map(|b| b.pending).collect::<Vec<_>>(), [false, false, false, false, false, true]);
    }

    #[test]
    fn a_card_covers_the_line_whose_click_does_what_the_card_says() {
        let n = three().account_cards().len();
        for (i, card) in three().account_cards().iter().enumerate() {
            let mut app = three();
            assert!(app.accounts_or_label_click(card.line), "the line {} of card {i} is clickable", card.line);
            let p = app.ui.panel.as_ref().unwrap();
            if card.plus {
                assert_ne!(p.step, Step::Accounts, "the plus leaves the list for the new account's screen");
            } else {
                assert_eq!((p.step, p.account.as_str()), (Step::Actions, ["a1", "a2", "a3"][i]), "the card {i} opens its own account");
            }
        }
        assert_eq!(n, 4);
        let mut none = list(Vec::new());
        assert!(none.accounts_or_label_click(none.account_cards()[0].line), "with no account the plus is the line of the key A under the sentence");
        assert_ne!(none.ui.panel.as_ref().unwrap().step, Step::Accounts);
    }

    #[test]
    fn a_click_on_a_picture_does_what_its_key_does() {
        let mut app = three();
        app.ui.panel.as_mut().unwrap().step = Step::Actions;
        app.ui.panel.as_mut().unwrap().account = "a2".into();
        assert!(app.account_click(&Action::AccountAct('d')));
        assert!(app.ui.panel.as_ref().unwrap().notice.starts_with("Could not list the sessions"), "the bin ran the key D, which asks the host who is bound first (it has no host here): {}", app.ui.panel.as_ref().unwrap().notice);
        assert!(app.account_click(&Action::AccountAct('f')));
        assert!(app.ui.panel.as_ref().unwrap().notice.starts_with("Not changed"), "the star ran the key F (the window has no host here): {}", app.ui.panel.as_ref().unwrap().notice);
    }

    #[test]
    fn an_action_that_is_not_one_of_the_six_pictures_is_not_taken() {
        let mut app = three();
        assert!(!app.account_click(&Action::WizardPick(0)));
        assert_eq!(app.ui.panel.as_ref().unwrap().step, Step::Accounts);
    }

    /// The screen of a new account, opened from the list (no form): `agy_found` is whether the program is on this machine (the unit tests start with none found).
    fn adding(agy_found: bool) -> App {
        let mut app = three();
        app.open_add_account_from_accounts();
        app.ui.panel.as_mut().unwrap().agy = agy_found;
        app
    }

    fn provider_of(app: &App) -> String {
        app.ui.panel.as_ref().unwrap().provider.clone()
    }

    #[test]
    fn the_provider_of_a_new_account_is_three_pictures_claude_agy_codex_and_the_one_chosen_is_marked() {
        let app = adding(true);
        let b = app.provider_buttons();
        assert_eq!(b.iter().map(|b| (b.provider, b.icon, b.word, b.chosen, b.enabled)).collect::<Vec<_>>(), [("claude", Icon::Claude, "Claude", true, true), ("agy", Icon::Agy, "agy", false, true), ("codex", Icon::Codex, "Codex", false, true)]);
        assert!(!adding(false).provider_buttons()[1].enabled, "the picture of a program that is not here is grey");
        assert!(adding(false).provider_buttons().iter().filter(|b| b.provider != "agy").all(|b| b.enabled));
        let mut other = adding(true);
        other.ui.panel.as_mut().unwrap().provider = "codex".into();
        assert_eq!(other.provider_buttons().iter().map(|b| b.chosen).collect::<Vec<_>>(), [false, false, true]);
    }

    #[test]
    fn there_are_no_provider_pictures_on_any_other_screen_nor_when_the_form_has_chosen_the_provider() {
        let mut app = three();
        assert!(app.provider_buttons().is_empty(), "the list");
        app.ui.panel.as_mut().unwrap().step = Step::Actions;
        assert!(app.provider_buttons().is_empty(), "an account's page");
        let mut asked = adding(true);
        assert!(!asked.provider_buttons().is_empty());
        asked.form_open();
        asked.ui.panel.as_mut().unwrap().step = Step::Label;
        assert!(asked.provider_buttons().is_empty(), "a new account asked for by the form is of the provider the form is on");
    }

    #[test]
    fn a_click_on_a_picture_chooses_its_provider_agy_has_no_host_and_a_picture_that_cannot_be_chosen_says_why() {
        let mut app = adding(true);
        app.ui.panel.as_mut().unwrap().ssh_hosts = vec!["gpu-box".into()];
        app.cycle_label_host(1);
        assert_eq!(app.ui.panel.as_ref().unwrap().new_ssh_host.as_deref(), Some("gpu-box"));
        assert!(app.account_click(&Action::ProviderPick(1)));
        assert_eq!(provider_of(&app), "agy");
        assert_eq!(app.ui.panel.as_ref().unwrap().new_ssh_host, None, "the host chosen for Claude is not carried to a program that runs here only");
        app.cycle_label_host(1);
        assert_eq!(app.ui.panel.as_ref().unwrap().new_ssh_host, None, "and none can be chosen for it");
        assert!(app.account_click(&Action::ProviderPick(2)));
        assert_eq!(provider_of(&app), "codex");
        let mut grey = adding(false);
        assert!(grey.account_click(&Action::ProviderPick(1)));
        assert_eq!(provider_of(&grey), "claude", "not taken");
        assert_eq!(grey.ui.panel.as_ref().unwrap().notice, "agy is not installed on this machine.");
        assert!(grey.account_click(&Action::ProviderPick(2)));
        assert!(grey.ui.panel.as_ref().unwrap().notice.is_empty(), "a picture that is taken clears what was said");
        assert!(!grey.account_click(&Action::ProviderPick(7)) || provider_of(&grey) == "codex", "a number that is no picture changes nothing");
    }

    #[test]
    fn tab_goes_round_the_providers_that_can_be_chosen_and_back_with_shift() {
        let mut app = adding(true);
        let mut seen = vec![provider_of(&app)];
        for _ in 0..3 {
            app.cycle_label_provider(1);
            seen.push(provider_of(&app));
        }
        assert_eq!(seen, ["claude", "agy", "codex", "claude"]);
        app.cycle_label_provider(-1);
        assert_eq!(provider_of(&app), "codex");
        let mut grey = adding(false);
        grey.cycle_label_provider(1);
        assert_eq!(provider_of(&grey), "codex", "the grey one is skipped");
        grey.cycle_label_provider(1);
        assert_eq!(provider_of(&grey), "claude");
    }

    #[test]
    fn the_screen_of_a_new_agy_account_says_that_the_sign_in_is_the_persons_and_what_the_account_keeps() {
        let mut app = adding(true);
        assert!(!app.panel_view().unwrap().1.iter().any(|l| l.starts_with("Sign-in:")), "Claude signs in inside its account");
        assert!(app.accounts_or_label_click(PROVIDER_LINES));
        let (_, body) = app.panel_view().unwrap();
        assert_eq!(body[PROVIDER_LINES + 1], "Sign-in:  yours, of this desktop. The account keeps its own settings and chats.", "{body:?}");
    }

    #[test]
    fn the_lines_keep_six_blank_lines_for_the_pictures_then_the_provider_and_the_host_but_the_host_never_for_agy() {
        let mut app = adding(true);
        let (title, body) = app.panel_view().unwrap();
        assert_eq!(title, "New claude account");
        assert!(body[..PROVIDER_LINES].iter().all(|l| l.trim().is_empty() && !l.is_empty()), "blank lines with a space in them (an empty line has no height): {body:?}");
        assert!(body[PROVIDER_LINES].starts_with("Provider: < claude >") && body[PROVIDER_LINES + 1].starts_with("Target:"), "{body:?}");
        assert!(app.accounts_or_label_click(PROVIDER_LINES), "the line of the provider is a click on the provider");
        assert_eq!(provider_of(&app), "agy");
        let (title, body) = app.panel_view().unwrap();
        assert_eq!(title, "New agy account");
        assert!(body[PROVIDER_LINES].starts_with("Provider: < agy >") && !body.iter().any(|l| l.starts_with("Target:")), "{body:?}");
        assert!(!app.accounts_or_label_click(PROVIDER_LINES + 1), "no host to click for agy");
        app.ui.panel.as_mut().unwrap().ssh_hosts = vec!["gpu-box".into()];
        assert!(app.accounts_or_label_click(PROVIDER_LINES), "the next provider");
        assert_eq!(provider_of(&app), "codex");
        assert!(app.accounts_or_label_click(PROVIDER_LINES + 1) && app.ui.panel.as_ref().unwrap().new_ssh_host.as_deref() == Some("gpu-box"), "the line of the target cycles the host for Codex");
        assert!(!app.accounts_or_label_click(0), "the blank lines under the pictures are no click");
    }

    #[test]
    fn a_new_account_opens_on_the_provider_last_chosen_if_it_is_one_of_the_three_pictures_that_can_be_chosen_else_on_claude() {
        let mut app = three();
        app.ui.panel.as_mut().unwrap().provider = "agy".into();
        app.open_add_account_from_accounts();
        assert_eq!(provider_of(&app), "claude", "the program is not found (the unit tests find none): its picture is grey, and a grey picture is never the one chosen");
        app.ui.panel.as_mut().unwrap().step = Step::Accounts;
        app.ui.panel.as_mut().unwrap().provider = "codex".into();
        app.open_add_account_from_accounts();
        assert_eq!(provider_of(&app), "codex", "the one chosen last stays");
        app.ui.panel.as_mut().unwrap().provider = "local".into();
        app.open_add_account_from_accounts();
        assert_eq!(provider_of(&app), "claude", "a provider that is no picture is not a provider of accounts");
    }

    #[test]
    fn an_account_of_agy_is_listed_with_the_picture_of_agy() {
        let app = list(vec![acct("g1", "agy", "Google", true)]);
        assert_eq!(app.account_cards()[0].icon, Icon::Agy);
    }
}
