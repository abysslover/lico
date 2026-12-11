//! The glue of the browser tab: what the host answers the component through its port.

use super::HostSurface;
use lico_browser::Surface;
use lico_driver::Opaque;
use std::sync::Arc;

#[test]
fn the_state_directory_is_the_parent_of_the_registry_directory_of_the_hosts_own_handle() {
    let dir = std::env::temp_dir().join(format!("lico_browser_glue_{}", lico_util::random::random_hex(6)));
    let shared = crate::driver_hubs_tests::shared(&dir);
    let mut shared = Arc::try_unwrap(shared).ok().expect("the only owner");
    shared.cfg.registry_dir = dir.join("state").join("registry");
    let handle: Opaque = Arc::new(shared);
    assert_eq!(HostSurface.state_dir(&handle), Some(dir.join("state")));
}

#[test]
fn a_handle_that_is_not_the_hosts_has_no_state_directory() {
    let handle: Opaque = Arc::new(0u8);
    assert_eq!(HostSurface.state_dir(&handle), None);
}
