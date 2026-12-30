//! Session transfers, handoff formatting, agent `send`/`history` tools, pending approvals, input routing, mentions, Call Rooms, and continuation builders (`lico-calls`).

pub mod call_room;
pub mod calls;
pub mod continuation;
pub mod history;
pub mod input;
pub mod mention;
pub mod mention_route;
pub mod peer_reply;
pub mod pending;
pub mod port;
pub mod transfer;
pub mod transfer_words;

#[cfg(any(test, feature = "testing"))]
pub mod test_support;

pub use port::{register_host, CallsHost, ResolvedImages};
#[cfg(any(test, feature = "testing"))]
pub use port::with_host;
