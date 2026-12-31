//! `lico-cli`: the `lico` CLI command dispatch, socket request builders, and `mcp-stdio` tool relay.
//!
//! Zero dependency on `lico-host`; `browser_cli` operations are injected via [`cli::BrowserCliPort`].

pub mod archive_cli;
pub mod bare;
pub mod board_cli;
pub mod broadcast_cli;
pub mod catalog_cli;
pub mod choices_cli;
pub mod cli;
pub mod continue_cli;
pub mod decision_cli;
pub mod find_cli;
pub mod fleet_cli;
pub mod login_cli;
pub mod mcp_stdio;
pub mod migrate_cli;
pub mod provider_cli;
pub mod real_screen_cli;
pub mod report_cli;
pub mod sandbox_cli;
pub mod session_cli;
pub mod session_ops_cli;
mod session_name;
pub mod skill_cli;
pub mod settings_cli;
pub mod terminal_cli;
pub mod wait_cli;
