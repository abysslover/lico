//! The browser tab's adapter (`M17-P06`, `M20`, `M22-P05c`), a component since M28-P06i: a browser tab with no window of its own. It starts the engine (Moli, a pinned release,
//! hash-checked) only when a tab asks, behind `lico-sandbox` and the fetch guard `lico-proxy`, drives it with `lico-cdp`, keeps one `lico-browser-view` model per tab, installs the engine
//! when it is absent, and ends the engine with the last tab. It plugs in through the driver port (`lico_driver::register_ops`, called by the host with `Browser::new`).
//!
//! The component owns no session, account, hub or window. Of the host it asks one thing, through `Surface`: where the state directory is (the owner's setting file `browser.json`, the
//! remembered pages and the engine's scratch folders live in it). The host also gives the version of the program, so that the user agent says the program's, not the component's.

mod engine;
mod fonts;
mod installer;
mod map;
mod ops;
mod pages_ops;
mod profile;
mod reserved;
mod search;
mod sha256;
mod supervisor;
mod watch;
mod window_ops;
#[cfg(test)]
#[path = "../../../tests/components/browser/unit/ops_install_tests.rs"]
mod ops_install_tests;
#[cfg(test)]
#[path = "../../../tests/components/browser/unit/pages_ops_tests.rs"]
mod pages_ops_tests;
#[cfg(test)]
#[path = "../../../tests/components/browser/unit/search_tests.rs"]
mod search_tests;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use ops::Browser;

use lico_driver::Opaque;
use std::path::PathBuf;

/// What the adapter asks of the host: the state directory of the host the call came from.
pub trait Surface: Send + Sync {
    /// The state directory of the host that `shared` (the opaque handle the driver port passes on every call) belongs to; `None` when the handle is not the host's.
    fn state_dir(&self, shared: &Opaque) -> Option<PathBuf>;
}
