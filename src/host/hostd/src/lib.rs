//! `lico-host`: the modules of the program except the window (`lico-gui`). The executable `lico` (`src/host/lico`) names the modules it runs; the window names the ones in `spec/host-gui.md`.

mod account_issue;
mod accounts;
mod admin;
mod agy;
mod board_cli;
mod find_cli; // `lico find WORDS`: the command line of the word search `find.words` (M25-P28e)
pub mod board_ops; // the operations of the board on the socket (M27-P01, moved out of `board` by M27-P02 so that `board` names nothing of the host)
mod decision_cli; // `lico decision list|get|answer`: the command line of the decision operations (M27-P02)
mod broker;
pub mod call_room;
mod call_limits; // the rate limits, card lines and provider/refusal helpers of agent calls, a leaf (M28-P10-S13)
mod calls;
pub mod capture;
mod choices_cli;
mod claude;
// The kernel is the component `lico-core` (M28-P07f); the modules keep their paths in the host (`crate::core::...`) through these names.
pub use lico_core::{approvals, core, echo, flags, grants, hooks, kept, peer_turn, pending_state, program, session, slot, stamps, wire};
mod parts;
#[cfg(test)]
mod hooks_tests;
#[cfg(test)]
pub(crate) mod program_calls_tests;
#[cfg(test)]
mod slot_tests;
pub mod input;
pub mod readback;
pub mod cli;
mod client;
pub mod clipboard;
mod continue_cli;
mod settings_cli;
pub mod browser;
mod browser_cli;
mod clipwrite;
pub mod codex;
mod computer;
mod pane;
mod create;
pub mod credcmd;
mod creds;
mod dbus;
mod folder_check; // the check of a folder a person picked, a leaf (M28-P10-S2)
mod capture_files; // the captures directory, its lock and the files of one work, a leaf (M28-P10-S10)
pub mod host_settings; // the host's settings file, a leaf (M28-P10-S4)
pub mod png_head; // the size of a PNG from its header, a leaf (M28-P10-S3)
mod settings_record; // what a person chose for a session as the registry record holds it, a leaf (M28-P10-S5)
pub mod safe_open; // the open of a file that follows no link and takes only a regular file of the user, a leaf (M28-P10-S3)
pub mod folders;
#[cfg(test)]
mod driver_hubs_tests;
#[cfg(test)]
mod test_shared;
#[cfg(test)]
mod ops_hubs_tests;
mod fsview;
pub mod handoff;
mod held;
mod continuation;
pub mod archive_cli;
mod history;
mod helper;
pub mod host;
mod http;
mod http_api; // the listener of the control API over loopback (M28-P07d): the top, which the tools server no longer sits under
pub mod ident;
mod inbox_read;
pub mod ipc;
mod keyring;
mod llm;
mod guard;
mod lifecycle;
pub mod local;
mod login;
mod login_cli;
mod mcp;
pub mod mcp_stdio;
pub mod memory;
pub mod mention;
pub mod native;
mod native_entries; // the Native entries of account.list with the count of their chats, above `native` and the chats (M28-P10-S6)
mod new_session;
mod notify;
mod offered_probe;
mod chats;
#[cfg(test)]
mod lead_table_tests;
mod pasted;
pub mod pending;
mod screentools;
mod claude_home;
pub mod records;
mod quota;
mod real_screen_cli;
mod registry;
mod sandbox_cli;
pub mod sandbox_ops;
mod search;
mod signin;
mod slash; // the listener of slash commands (M25-P28c-3): a leaf, names no other module
mod ssh;
mod ssh_remote;
pub mod terminal;
mod terminal_cli;
#[cfg(test)]
mod terminal_hubs_tests;
#[cfg(any(test, feature = "testing"))]
pub mod testgate;
mod tokens;
mod tools;
mod tools_sessions;
pub mod transfer;
mod vdisplay;
pub mod worktree;
pub mod xjob;

/// Registers the two programs a provider session runs (`claude`, `codex`) in the port the host owns (`program`); the executable calls it first, as for `browser::register`.
pub fn register_programs() {
    claude::register();
    codex::register();
}

/// Registers the parts that take a share in the life of a session (`parts`) in the registry the host owns (`hooks`); the executable calls it after `register_programs`.
pub fn register_parts() {
    parts::register();
}

/// A test builds no executable, so the registries that the executable fills (`register_programs`, `register_parts`) are filled by the first test that builds a host state, once.
#[cfg(test)]
pub(crate) fn seed_for_tests() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        register_programs();
        register_parts();
    });
}
