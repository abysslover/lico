//! The remembered pages in the window (M22-P05c): a click on a page's card in Chats opens it in a new tab, the menu's `Reopen closed tab` asks the host for the newest remembered page
//! that no tab shows, `Clear remembered pages` empties the list. The host holds the list (`pages.rs`), tells it in the Chats list (`session.chats` with `pages`) and gives the address
//! only from that list; the window sends an address only for a card it shows, as `browser.open` takes it (exact, never a search).

use serde_json::{json, Value};

use super::super::App;
use super::BrowserJob;

impl App {
    /// A click on the card of a remembered page: a new tab on that address.
    pub(crate) fn browser_open_page(&mut self, address: &str) {
        if self.socket.is_empty() {
            return;
        }
        self.browser_call(json!({"op": "browser.open", "url": address}), 30, BrowserJob::Open { local: false });
    }

    /// A click on a web address in a conversation (`weblink.rs`): the tab that shows it is shown and loads it anew, else a new tab; `local`: one for the services of this machine. A second click
    /// while the first one's tab is made or loads is for the same tab: its address is not known from the page yet.
    pub(crate) fn browser_open_address(&mut self, address: &str, local: bool) {
        let state = &mut self.ui.browser;
        state.links.retain(|(_, tab)| tab.is_empty() || state.tabs.iter().any(|t| t.id == *tab));
        let opened = state.links.iter().find(|(a, _)| a == address).map(|(_, tab)| tab.as_str());
        if opened == Some("") {
            return; // its tab comes to the front when the host has made it
        }
        let shows = |t: &&super::BTab| {
            let url = t.row["url"].as_str().unwrap_or("");
            let loads = t.row["loading"] == json!(true) || matches!(url, "" | "about:blank");
            t.local == local && (url.trim_end_matches('/') == address.trim_end_matches('/') || (loads && opened == Some(t.id.as_str())))
        };
        if let Some(tab) = state.tabs.iter().find(shows).map(|t| t.id.clone()) {
            self.browser_activate(&tab);
            return self.browser_call(json!({"op": "browser.go", "tab": tab, "address": address}), 30, BrowserJob::Go { tab });
        }
        state.links.retain(|(a, _)| a != address);
        state.links.push((address.to_string(), String::new()));
        let mut request = json!({"op": "browser.open", "url": address});
        if local {
            request["local"] = json!(true);
        }
        self.browser_call(request, 30, BrowserJob::Link { address: address.to_string(), local });
    }

    /// The host's answer to a tab opened from a conversation: a refused one is forgotten, so that the next click asks again.
    pub(crate) fn browser_linked(&mut self, address: String, local: bool, reply: Value) {
        self.ui.browser.links.retain(|(a, _)| *a != address);
        if let Some(tab) = reply["tab"].as_str().filter(|_| reply["ok"] == json!(1)) {
            self.ui.browser.links.push((address, tab.to_string()));
        }
        self.on_browser_async(BrowserJob::Open { local }, reply);
    }

    /// `Reopen closed tab`: the host opens the newest remembered page that no tab shows (`no_page` is told in the flash when there is none).
    pub(crate) fn browser_reopen(&mut self) {
        if self.socket.is_empty() {
            return;
        }
        self.browser_call(json!({"op": "browser.reopen"}), 30, BrowserJob::Open { local: false });
    }

    /// `Clear remembered pages`.
    pub(crate) fn browser_forget_pages(&mut self) {
        if self.socket.is_empty() {
            return;
        }
        self.browser_call(json!({"op": "browser.forget"}), 8, BrowserJob::Forget);
    }

    /// The host's answer to `browser.forget`: told in the flash, and the Chats list (when it is shown) loses the pages at once.
    pub(super) fn browser_forgot(&mut self, reply: &Value) {
        self.ui.flash = Some(match reply["forgotten"].as_u64() {
            _ if reply["ok"] != json!(1) => "the remembered pages could not be cleared".to_string(),
            Some(0) | None => "No remembered pages.".to_string(),
            Some(n) => format!("Remembered pages cleared ({n})."),
        });
        self.chats_sync_if_open(true);
        self.dirty = true;
    }
}
