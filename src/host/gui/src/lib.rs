//! `lico-gui`: the window of the program. The module is still called `gui`, so that the name of every test and every path inside it is what it was in one crate; the host modules it uses are named in `spec/host-gui.md`.

pub mod gui;
pub use gui::{open_apart, run};
