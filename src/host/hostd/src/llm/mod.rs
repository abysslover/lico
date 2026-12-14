//! Thin hostd adapter over `lico_ssh::llm`, keeping the `llm_endpoints` approval tool in `hostd`.

pub mod tool;

pub use lico_ssh::llm::{discover, proc_root, remote, run, set_proc_root, BUDGET};
