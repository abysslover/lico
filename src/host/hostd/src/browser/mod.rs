//! The glue of the browser tab (`M17-P06`): the adapter itself is the component `lico-browser` (M28-P06i). What stays here is what only the host knows: where its state directory is
//! (`HostSurface`, the one thing the component asks, answered from the shared handle of the host) and the version of the program, which the component tells the engine as Lico's. It is
//! registered once, from the root; no hub names it. The system tests that run the real executable against the fake engine stay here too.

use lico_driver::Opaque;
use std::path::PathBuf;

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/browser/real_probe.rs"]
mod real_probe;
#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/browser/system_tests.rs"]
mod system_tests;
#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/browser/tests.rs"]
mod tests;

/// The host's side of the component's port: the state directory is the parent of the registry directory of the host's configuration.
struct HostSurface;

impl lico_browser::Surface for HostSurface {
    fn state_dir(&self, shared: &Opaque) -> Option<PathBuf> {
        let shared = shared.clone().downcast::<crate::core::Shared>().ok()?;
        shared.cfg.registry_dir.parent().map(PathBuf::from)
    }
}

/// Registers the browser's operations with the host (called once, from the root).
pub fn register() {
    lico_driver::register_ops(crate::workspace::Tagged::around(lico_browser::Browser::new(std::sync::Arc::new(HostSurface), env!("CARGO_PKG_VERSION")))); // each tab with its workspace (M29-P19)
}
