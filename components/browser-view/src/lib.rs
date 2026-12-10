//! `lico-browser-view` (SPEC.md): the display-free model of one browser tab. It is driven with the person's intents (an address, a size, a pointer, a key) and the engine's events
//! (a frame, a navigation, a title) and answers with data to draw and effects for the host adapter to carry out. It opens no socket, draws nothing and reads no clock (the time is
//! given to `show` and `tick`). Depends on `lico-frame` only.

use lico_frame::{Image, Limits};

mod address;
mod search;
mod tab;
use address::{hidden_format_char, no_control};
pub use address::{clean, display_address, parse_address, AddressField, UrlError};
pub use search::{check_template, classify, search_url, SearchError, Typed, DEFAULT_SEARCH, MAX_TEMPLATE};

/// The addresses of the history of a tab: a person's back and forward, not an archive.
pub const MAX_HISTORY: usize = 100;
/// The longest address taken or shown: a real address is a few hundred characters; browsers stop near 2,000.
pub const MAX_URL: usize = 2048;
/// The longest title shown (characters): a tab label is short; the rest of a long title is not shown.
pub const MAX_TITLE: usize = 200;
/// The largest compressed frame kept: the cap of `lico-ws` and `lico-frame`. The first engine's largest frame was 69,612 bytes; Moli's PNG frame of a 1920 x 1200 page is 3.77 MB, just under it (M20-P01), which is why the host asks Moli for JPEG (the same page: 132 KB, M20-P02).
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
/// The largest page viewport: it bounds one decoded picture to 9.2 MB of memory in Lico's process.
pub const MAX_VIEWPORT_W: u32 = 1920;
pub const MAX_VIEWPORT_H: u32 = 1200;
/// The smallest page viewport (a page cannot be laid out in less).
pub const MIN_VIEWPORT: u32 = 64;
/// How long a shown tab waits for a frame before it asks for one screenshot: a still page sends one frame at once, so half a second is a slow moment.
pub const FALLBACK_AFTER_MS: u64 = 500;
/// The most characters of committed text sent to the page at once.
pub const MAX_INSERT: usize = 4096;
/// The longest notice of a tab, in characters: a line of text, not a page (the host in it is cleaned and cut first).
pub const MAX_NOTICE: usize = 300;
/// The longest host name shown in a notice (a DNS name is at most 253 characters).
const MAX_NOTICE_HOST: usize = 253;
/// What every tab of an engine that is not the pinned release shows.
/// The line a tab shows when the person opened it for this machine's own services (it can reach those and no other site).
pub const LOCAL_NOTE: &str = "this tab can reach services on this machine and no other site";
pub const UNPINNED_NOTICE: &str = "running an engine that is not the pinned release";

/// What the header says about where the person's typing goes (0.7.0): the engine draws no caret, so the window says it.
pub fn keys_hint(focus: Focus) -> &'static str {
    match focus {
        Focus::Page => "typing goes to the page (Ctrl+L: address)",
        Focus::Address => "typing goes to the address row (click the page to type in it)",
    }
}

/// Whether the address row takes the page's new address (0.7.0): the page's address changed and has a value, and the row is empty or still shows the page's last address
/// (the person has not edited it). A row the person has edited, or cleared and left, is theirs.
pub fn follows_page(row: &str, last_put: &str, page_url: &str) -> bool {
    !page_url.is_empty() && page_url != last_put && (row.is_empty() || row == last_put)
}
pub use tab::{Button, Effect, EngineEvent, Focus, KeyKind, MouseKind, Phase, Refusal, Tab};
