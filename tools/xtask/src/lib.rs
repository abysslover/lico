//! The tools of the component rules (M15-P02), std and `serde_json` only: the module graph of a crate read from its source text, the manifest and graph check of the
//! components, receipts (a hash over a component's inputs), the isolated test run with time and tree memory against a budget, the measure of solid files (`solid.rs`) and its cage, and the release acceptance (two clean
//! clones build the same bytes).

pub mod accept;
pub mod cage;
pub mod components;
pub mod files;
pub mod gate;
pub mod graph;
pub mod graph_use;
pub mod keep;
pub mod notices;
pub mod runner;
pub mod sha256;
pub mod solid;
pub mod solid_changes;
pub mod solid_kept;
pub mod solid_mirror;
pub mod solid_records;
pub mod solid_run;
pub mod solid_surface;
pub mod stage;
pub mod system;
pub mod toml;
