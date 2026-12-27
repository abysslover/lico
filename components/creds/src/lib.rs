//! `lico-creds`: D-Bus Secret Service client, owner-only credential metadata store, and the `lico-cred` CLI entrypoint.

pub mod credcmd;
pub mod creds;
pub mod dbus;
pub mod gate;
pub mod keyring;
#[cfg(test)]
mod test_support;
