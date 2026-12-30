//! `lico-creds`: D-Bus Secret Service client, owner-only credential metadata store, and the `lico-cred` CLI entrypoint.

pub mod credcmd;
pub mod creds;
pub mod dbus;
pub mod gate;
pub mod keyring;
#[cfg(windows)]
mod keyring_win;
#[cfg(test)]
#[path = "../../../tests/components/creds/unit/test_support.rs"]
mod test_support;
