//! A lost login in the window (`M25-P23b`, the owner's words of 2026-11-27: when the login of an account is lost, show it as lost, and a click on that opens the sign-in screen to renew it; and
//! when a turn fails because of the login, go to that screen by itself and come back to the session when it is done).
//!
//! The host says an account is signed out in `account.list` (`signed_in` false: the provider's own program was asked, or a turn said so) and a session whose turn failed with
//! `authentication_failed` has that issue in its row. This file turns both into a mark and a way: the key of a lost login on the cards of the Chats tab and of the list of accounts (the
//! picture of the sign-in that already exists, no word), a click on it opening the sign-in screen of that account, and the same screen opening by itself, once, for the session in front when its
//! turn fails. The screen is the one of the account's page (`start_login`); what this file adds is where Esc or a success returns to (`Back`). Nothing here reads a login file.

use std::collections::HashSet;

use serde_json::{json, Value};

use super::controls::Action;
use super::panel::Step;
use super::ui::Row;
use super::App;

/// The issue a failed login leaves on a session.
const FAILED: &str = "authentication_failed";

/// The provider's own default home (`native-claude`, `native-codex`): the person's login, which Lico neither reads nor writes, so there is nothing to sign in to here.
fn is_native(account: &str) -> bool {
    account == lico_host::native::CLAUDE_ID || account == lico_host::native::CODEX_ID
}

/// Where a click on the key leaves to when the screen is done: the list of accounts when the click was on one of its cards (`step` is the open panel's), else the place of the click.
fn back_of_click(step: Option<Step>) -> Back {
    if step == Some(Step::Accounts) { Back::Accounts } else { Back::Place }
}

/// The session and its account that the sign-in screen is to open for: the session in front, when its turn failed because of the login, it is not ended, it has an account of Lico (a session on the
/// person's own login has none), no screen is open and the screen was not opened for this failure before.
fn watch_target(rows: &[Row], front: &str, opened_for: &HashSet<String>, panel_open: bool) -> Option<(String, String)> {
    let row = rows.iter().find(|r| r.session == front && r.issue == FAILED && !r.account.is_empty() && !is_native(&r.account) && r.native.is_empty() && r.state != "exited")?;
    (!panel_open && !opened_for.contains(&row.session)).then(|| (row.session.clone(), row.account.clone()))
}

/// The key of a login in the window (`M25-P25`): the red one for a lost login, the green one for a login that is signed in, none when the state is not known or there is no account of Lico's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    None,
    In,
    Lost,
}

impl Mark {
    pub fn name(self) -> &'static str {
        match self {
            Mark::None => "",
            Mark::In => "in",
            Mark::Lost => "lost",
        }
    }
}

/// The colours of the two keys: the red of a critical figure and the green of a good one, as the cards of the accounts have them.
pub(crate) const KEY_LOST: u32 = 0xFFE0_5A5A;
pub(crate) const KEY_IN: u32 = 0xFF68_E0A8;

/// The key at the left of the strip of a session (`M25-P25`): the click target, a square `side` high with its top-left at (`x`, `y`), and the rectangle the picture is drawn in, half as big again about the
/// same centre (the picture is a wide shape that fills little of its square, as on the cards of the accounts).
pub(crate) fn strip_key(x: f32, y: f32, side: f32) -> ([f32; 4], [f32; 4]) {
    let (c, half) = (side * 0.5, side * 0.75);
    ([x, y, x + side, y + side], [x + c - half, y + c - half, x + c + half, y + c + half])
}

/// An account of Lico's that is lost has the red key, else one the host says is signed in the green one; the person's own login and a session with no account have none.
fn mark_of(account: &str, lost: bool, signed_in: bool) -> Mark {
    if account.is_empty() || is_native(account) {
        Mark::None
    } else if lost {
        Mark::Lost
    } else if signed_in {
        Mark::In
    } else {
        Mark::None
    }
}

/// Where the person is taken back to when the sign-in screen is done, by a success or by Esc.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Back {
    /// The place the sign-in was asked from: the screen closes and what was in front (a session, the Chats list) is in front again.
    Place,
    /// The list of accounts, when the key on one of its cards was clicked.
    Accounts,
}

impl Back {
    fn name(self) -> &'static str {
        match self {
            Back::Place => "place",
            Back::Accounts => "accounts",
        }
    }
}

#[derive(Default)]
pub struct State {
    /// The accounts the host says are signed out (`signed_in` false in `account.list`).
    pub signed_out: HashSet<String>,
    /// The accounts the host says are signed in (`signed_in` true): the green key (`M25-P25`).
    pub signed_in: HashSet<String>,
    /// The sessions the screen was opened for by a failure. A session leaves the set when its issue is gone, so that a later failure opens the screen again, and Esc does not open it twice.
    pub opened_for: HashSet<String>,
}

impl App {
    /// Takes the sign-in states out of the host's list of accounts: an account the host says is signed out is lost; one it says is signed in has the green key; one it does not know has neither.
    pub(crate) fn signin_note_accounts(&mut self, accounts: &[Value]) {
        let named = |state: bool| -> HashSet<String> { accounts.iter().filter(|a| a["signed_in"] == json!(state)).filter_map(|a| a["account"].as_str().map(str::to_string)).collect() };
        (self.ui.signin.signed_out, self.ui.signin.signed_in) = (named(false), named(true));
    }

    /// The key of an account's login: lost (red), signed in (green) or none. A login that a turn just failed on is lost although the host still says signed in (until its next answer).
    pub(crate) fn signin_mark(&self, account: &str) -> Mark {
        mark_of(account, self.signin_lost(account), self.ui.signin.signed_in.contains(account))
    }

    /// Whether the login of an account is lost: the host says it is signed out, or a session of it has just failed because of the login.
    pub(crate) fn signin_lost(&self, account: &str) -> bool {
        !account.is_empty() && !is_native(account) && (self.ui.signin.signed_out.contains(account) || self.ui.rows.iter().any(|r| r.account == account && r.issue == FAILED))
    }

    /// Opens the sign-in screen of an account, the one of its page, and starts the sign-in; `back` says where Esc or a success leaves it. An account the host does not list (removed) opens nothing.
    pub(crate) fn signin_open(&mut self, account: &str, back: Back) {
        self.panel_open(Step::Accounts); // reads the accounts from the host
        self.signin_enter(account, back);
    }

    /// The sign-in screen of an account of the list the open panel holds.
    fn signin_enter(&mut self, account: &str, back: Back) {
        let found = self.ui.panel.as_ref().and_then(|p| p.accounts.iter().find(|a| a.0 == account).cloned());
        let Some((id, provider, _, _)) = found else {
            self.panel_close();
            return;
        };
        if let Some(p) = self.ui.panel.as_mut() {
            (p.account, p.provider, p.step, p.back) = (id, provider, Step::Actions, Some(back));
        }
        self.start_login("browser");
        self.dirty = true;
    }

    /// A click on the key of a lost login: the sign-in screen of that account. From the list of accounts Esc and a success go back to the list; from anywhere else, to the place of the click.
    pub(crate) fn signin_click(&mut self, action: &Action) -> bool {
        let Action::SignIn(account) = action else { return false };
        self.signin_open(account, back_of_click(self.ui.panel.as_ref().map(|p| p.step)));
        true
    }

    /// The sign-in that a lost login opened has succeeded: the account is no longer lost and the person is back where they were. False when the screen was not opened for a lost login.
    pub(crate) fn signin_done(&mut self) -> bool {
        let Some((account, back)) = self.ui.panel.as_ref().and_then(|p| Some((p.account.clone(), p.back?))) else { return false };
        self.ui.signin.signed_out.remove(&account);
        self.ui.signin.signed_in.insert(account.clone()); // a sign-in that ended well: the key is green at once, the host's next list says the same
        match back {
            Back::Place => {
                if let Some(p) = self.ui.panel.as_mut() {
                    p.step = Step::Actions; // a finished sign-in has nothing to cancel when the panel closes
                }
                self.panel_close();
                self.ui.flash = Some("Signed in.".into());
            }
            Back::Accounts => {
                self.panel_open(Step::Accounts);
                if let Some(p) = self.ui.panel.as_mut() {
                    p.notice = "Signed in.".into();
                }
            }
        }
        self.dirty = true;
        true
    }

    /// Esc on a sign-in screen that a lost login opened: the sign-in ends and the person is back where they were. False for any other screen (its Esc is the usual one).
    pub(crate) fn signin_escape(&mut self) -> bool {
        let Some(back) = self.ui.panel.as_ref().filter(|p| p.step == Step::Login).and_then(|p| p.back) else { return false };
        match back {
            Back::Place => self.panel_close(), // closing the screen cancels the unfinished sign-in
            Back::Accounts => self.panel_open(Step::Accounts),
        }
        self.dirty = true;
        true
    }

    /// After the sessions are read: the session in front, when its turn has just failed because of the login and it has an account of Lico, gets the sign-in screen of that account, once for
    /// each failure. A session on the person's own login has no account here (nothing to sign in to), a screen that is open is not taken over, and one that Esc left is not opened again.
    pub(crate) fn signin_watch(&mut self) {
        let failing: HashSet<&str> = self.ui.rows.iter().filter(|r| r.issue == FAILED).map(|r| r.session.as_str()).collect();
        self.ui.signin.opened_for.retain(|s| failing.contains(s.as_str()));
        let Some((session, account)) = watch_target(&self.ui.rows, &self.session, &self.ui.signin.opened_for, self.ui.panel.is_some()) else { return };
        self.ui.signin.opened_for.insert(session);
        self.signin_open(&account, Back::Place);
    }

    /// What the window state says: the accounts that are lost, the sessions the screen was opened for, and where the open screen returns to.
    pub(crate) fn signin_json(&self) -> Value {
        let sorted = |set: &HashSet<String>| {
            let mut v: Vec<&String> = set.iter().collect();
            v.sort();
            json!(v)
        };
        json!({"signed_out": sorted(&self.ui.signin.signed_out), "opened_for": sorted(&self.ui.signin.opened_for), "back": self.ui.panel.as_ref().and_then(|p| p.back).map(Back::name)})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/signin_ui_tests.rs"]
mod tests;
