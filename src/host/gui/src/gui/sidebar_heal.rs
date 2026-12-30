//! A listing the host did not answer is asked again (`M25-P33`).
//!
//! The left column asks the host for its first listing of the folders, and for the list of Chats, once, when the first line of the host's status is handled. When the host
//! is being replaced at that moment (a window of a new build replaces the host of an old one), or is not yet listening, the request finds no host, the answer is
//! `host_unreachable`, and the column stayed on `(loading...)` and `Cannot read (host_unreachable)` for good, because nothing asked again. Now it does: once a second
//! (the tick of the window) and at once when the window is attached to a new host, the column asks again for what it has never had. Only a host that did not
//! answer is asked again; a folder that cannot be read, or a listing the column already has, is left alone.

use super::*;

/// The two answers that say the host was not there to be asked (a refusal of the host itself is never one of them).
fn host_missing(error: Option<&str>) -> bool {
    matches!(error, Some("host_unreachable" | "host_timeout"))
}

impl App {
    pub(crate) fn sidebar_heal(&mut self) {
        if !self.sidebar_shown() || self.socket.is_empty() || self.updating {
            return; // the host is being replaced by this window: it says when the new one is there
        }
        let sb = &self.ui.sidebar;
        if sb.initialized && sb.loading.is_none() && sb.cwd.is_empty() && host_missing(sb.error.as_deref()) {
            self.ui.sidebar.initialized = false; // the start of the column runs again, as the first time
            self.ui.sidebar.error = None;
            self.maybe_init_sidebar();
        }
        let chats = &self.ui.sidebar.chats;
        if !chats.loading && host_missing(chats.error.as_deref()) {
            let page = chats.page;
            self.chats_start_fetch(page, false);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/sidebar_heal_tests.rs"]
mod tests;
