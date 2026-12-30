//! The terminal tab of the window (`M23-P03`): pure screen/grid/selection model (`screen`), key routing (`keys`),
//! `agy` binary discovery (`agy`), terminal tab state & watch/RPC orchestration (`view`, `TermHost`), and software painting (`paint`).

pub mod agy;
pub mod keys;
pub mod paint;
pub mod screen;
pub mod view;

pub use view::{
    call_watch, start_dir, start_target, ScrollDelta, StartContext, TTab, TabGeom, TermHost,
    TermJob, TermState,
};

#[cfg(test)]
#[path = "../../../tests/components/gui-terminal/unit/agy_tests.rs"]
mod agy_tests;
#[cfg(test)]
#[path = "../../../tests/components/gui-terminal/unit/keys_tests.rs"]
mod keys_tests;
#[cfg(test)]
#[path = "../../../tests/components/gui-terminal/unit/screen_tests.rs"]
mod screen_tests;
#[cfg(test)]
#[path = "../../../tests/components/gui-terminal/unit/view_tests.rs"]
mod view_tests;
