//! Fast and non-window/non-talks stage tests (`accounts`, `agy`, `cli`, `far`, `host`, `isolation`, `teardown`, `tools`, `tree`).

#[path = "all/shared.rs"]
#[allow(dead_code)]
mod shared;

#[path = "all/accounts/mod.rs"]
mod accounts;
#[path = "all/agy/mod.rs"]
mod agy;
#[path = "all/cli/mod.rs"]
mod cli;
#[path = "all/far/mod.rs"]
mod far;
#[path = "all/host/mod.rs"]
mod host;
#[path = "all/isolation/mod.rs"]
mod isolation;
#[path = "all/teardown.rs"]
mod teardown;
#[path = "all/tools/mod.rs"]
mod tools;
#[path = "all/tree/mod.rs"]
mod tree;
