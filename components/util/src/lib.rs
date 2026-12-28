//! `lico-util`: small pure functions that several parts of Lico share (the interface is `SPEC.md`). It owns no state, no file, no socket and no policy.

pub mod base64;
pub mod flags;
pub mod heap;
pub mod hex;
pub mod knob;
pub mod random;
pub mod sha256;
pub mod shape;
pub mod size;
pub mod synthetic;
pub mod time;
