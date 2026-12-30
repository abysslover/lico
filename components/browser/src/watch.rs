//! `browser.watch` (M17-P07): the window's one blocking call for a shown tab. The host holds it on a condition variable (no timer) until the tab has changed, then answers with
//! the tab's row and, when the window's frame is older, the newest compressed frame. The window asks again only after it has painted, so a frame that is newer than the painter
//! can use is never sent: the host keeps only the newest one. At most one watch waits for a tab (a newer watch supersedes the older), and a close, a hide and a stop wake and
//! release every watch of the tab.

use super::supervisor::Hub;
use serde_json::Value;

#[derive(Debug, PartialEq)]
pub enum Watch {
    /// The tab is gone (closed, or the host is stopping).
    Gone,
    /// A newer watch of the same tab took over.
    Superseded,
    /// The tab is hidden: nothing is watched until it is shown again.
    Hidden,
    /// What changed: the change number, the tab's row, and the newest frame when it is newer than the window's (its number and its compressed bytes).
    Now { seq: u64, row: Value, frame: Option<(u64, Vec<u8>)> },
}

/// Waits (with no timeout) until tab `tab` has a change number above `seq`, or a frame above `frame_seq` when `want_frame`; see the head of this file.
pub fn watch(hub: &Hub, tab: &str, seq: u64, frame_seq: u64, want_frame: bool, row: &dyn Fn(&super::supervisor::Entry) -> Value) -> Watch {
    let mut tabs = hub.tabs.lock().unwrap();
    let mine = match tabs.iter_mut().find(|e| e.id == tab) {
        Some(e) => {
            e.watch_gen += 1;
            e.watch_gen
        }
        None => return Watch::Gone,
    };
    hub.changed.notify_all(); // the watch that was waiting wakes and sees that it is superseded
    loop {
        let Some(e) = tabs.iter().find(|e| e.id == tab) else { return Watch::Gone };
        if e.watch_gen != mine {
            return Watch::Superseded;
        }
        if !e.tab.shown() {
            return Watch::Hidden;
        }
        let newer_frame = want_frame && e.tab.frame_seq() > frame_seq;
        if e.change > seq || newer_frame {
            let frame = if newer_frame { e.tab.newest_frame().map(|b| (e.tab.frame_seq(), b.to_vec())) } else { None };
            return Watch::Now { seq: e.change, row: row(e), frame };
        }
        tabs = hub.changed.wait(tabs).unwrap();
    }
}

#[cfg(test)]
#[path = "../../../tests/components/browser/unit/watch__tests.rs"]
mod tests;
