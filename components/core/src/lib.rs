//! The kernel of the host (M28-P07f): the shared state and its operations, the session, the two ports (`program`, `hooks`) and the leaves they are made of. The host re-exports
//! the modules by name; nothing here names a module of the host.

pub mod approvals;
pub mod contexts;
pub mod core;
pub mod echo;
pub mod flags;
pub mod grants;
pub mod hooks;
pub mod kept;
pub mod log;
pub mod peer_turn;
pub mod pending_state;
pub mod program;
pub mod session;
pub mod slot;
pub mod stamps;
pub mod wire;
