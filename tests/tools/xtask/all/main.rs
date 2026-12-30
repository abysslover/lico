//! Consolidated integration test binary for `lico-xtask`: links once and runs all integration suites in parallel threads.

mod arch_guards;
mod batched_receipts;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod cage;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod cage_answers;
mod files;
mod gate;
mod keep;
mod notices;
mod runner_hygiene;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod solid_measure;
mod solid_mirror;
mod solid_records;
mod solid_source;
mod solid_tree;
mod surface_receipts;
mod tools;
