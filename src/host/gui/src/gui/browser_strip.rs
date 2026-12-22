//! `M27-P04b`: the tab of an address prompt. The browser icon of the toolbar shows a tab in the strip at once (the owner's words of 2026-12-09: pressing the browser makes a tab); the host has no tab
//! until an address is typed, so this one is the window's own entry: it is the page that waits for an address, it has no host id, and it goes away when the address is sent (the host's tab takes its
//! place), when another tab is chosen, or when its cross is pressed.

use super::App;

/// The id the tab of the address prompt has in the strip; a host tab never has it (host ids are `b` and a number).
pub(crate) const PROMPT_TAB: &str = "new";

impl App {
    /// The browser tabs of the strip as `(id, caption, selected, local)`: the host's tabs of the folder shown, then the prompt's own tab while an address is waited for.
    pub(crate) fn browser_strip_entries(&self) -> Vec<(String, String, bool, bool)> {
        let shown = self.browser_active();
        let active = self.ui.browser.active.as_deref();
        let folder = self.workspace_now(); // M29-P19: the tabs of the folder of the left side, and the tab in front
        let here = |t: &&super::browser_view::BTab| super::ui::folder_tabs::here(folder.as_deref(), t.row["workspace"].as_str(), shown && active == Some(t.id.as_str()));
        let mut entries: Vec<_> = self.ui.browser.tabs.iter().filter(here).map(|t| (t.id.clone(), super::browser_view::caption(t), shown && active == Some(t.id.as_str()), t.local)).collect();
        if let Some(local) = self.ui.browser.prompt {
            entries.push((PROMPT_TAB.to_string(), format!("\u{1f310}{} New tab", if local { "/L" } else { "" }), shown && active.is_none(), local));
        }
        entries
    }

    /// The prompt's tab is chosen: the address row comes back with what was typed in it.
    pub(crate) fn browser_prompt_choose(&mut self) {
        if let Some(local) = self.ui.browser.prompt {
            self.browser_prompt(local);
        }
    }

    /// The prompt's tab is closed with its cross: no address is sent and the prompt is gone. When the prompt was in front, the last browser tab comes forward, else the view is empty.
    pub(crate) fn browser_prompt_close(&mut self) {
        let in_front = self.browser_active();
        match self.ui.browser.tabs.last().map(|t| t.id.clone()) {
            Some(next) if in_front => self.browser_activate(&next), // (it leaves the prompt and parks what was typed)
            _ => {
                self.ed.park("browser:new", "");
                self.ui.browser.prompt = None;
                if in_front {
                    self.view = None;
                }
            }
        }
        self.dirty = true;
    }
}
