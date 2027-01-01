//! `lico-host`: the modules of the program except the window (`lico-gui`). The executable `lico` (`src/host/lico`) names the modules it runs; the window names the ones in `spec/host-gui.md`.

pub use lico_host_guard::{
    account_issue, broker, call_limits, client, guard, handoff, held, inbox_read, key_door, offered_probe, project_file, project_images, quota, tokens,
};
pub use lico_creds::{credcmd, creds, dbus, keyring};
pub use lico_host_fs::{
    capture_files, folder_check, fsview, host_settings, png_head, safe_open, settings_record, worktree,
};
pub use lico_screen::{capture, clipboard};
pub use lico_chats::{chats, claude_home, native, native_entries, readback, records};
mod chats_port;
pub use lico_screen_tools::{clipwrite, computer, pasted, vdisplay, xjob};
#[cfg(any(test, feature = "testing"))]
pub use lico_screen_tools::testgate;
pub use lico_ssh::{ssh, ssh_remote};
mod ssh_port;
pub use lico_calls::{
    call_room, calls, continuation, history, input, mention, mention_route, peer_reply, pending, transfer,
    transfer_words,
};
mod calls_host;

pub mod account_chrome; // managed regular-file DevToolsActivePort bridge for isolated agy account homes (M33-P68)
pub mod account_chrome_watch; // zero-polling Linux inotify watcher keeping DevToolsActivePort copies live (M33-P68)
pub mod account_gh_watch; // zero-polling Linux inotify watcher keeping token-free gh hosts.yml copies live (M33-P79)
pub mod account_keys; // the entries of the keyring an account may read (M33-P28)
pub mod account_rules; // the global rules of the person in the home of an account (M33-P49)
pub mod account_skills; // read-only global skills mirror for isolated account homes (M34-P10)
mod accounts;
pub mod address_open; // a web address in the person's own browser (M33-P27)
mod admin;
mod agent_answers; // what the agents of Codex answered, until the conversation has it (M36-P05)
mod agy;
pub mod board_ops; // the operations of the board on the socket (M27-P01, moved out of `board` by M27-P02 so that `board` names nothing of the host)
pub mod broadcast; // user-approved broadcast to all active unarchived provider sessions (M33-P74)
pub mod fleet_quota; // quota/error-stopped session detector and --to auto provider picker (M33-P75)
pub mod fleet_throttle; // Linux /proc CPU/iowait/RAM/load backpressure sampler for fleet batches (M33-P75)
mod claude;
// The kernel is the component `lico-core` (M28-P07f); the modules keep their paths in the host (`crate::core::...`) through these names.
pub use lico_core::{approvals, core, echo, flags, grants, hooks, kept, peer_turn, pending_state, program, session, slot, stamps, wire};
pub use lico_core::contexts; // the contexts of a session, told apart by their order (M33-P59)
mod parts;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/hooks_tests.rs"]
mod hooks_tests;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/hostile_tests.rs"]
mod hostile_tests;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/program_calls_tests.rs"]
pub(crate) mod program_calls_tests;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/slot_tests.rs"]
mod slot_tests;
pub mod cli;
pub use lico_cli::{archive_cli, mcp_stdio};
pub mod browser;
mod browser_cli;
pub mod codex;
mod pane;
mod place;
mod create;
mod earlier; // the conversations a session went on from: kept in the registry, and found again for the ones of before (M33-P34)
mod contexts_before; // the numbers of the contexts that sessions had before they were counted (M33-P59)
mod seat;
mod file_place;
pub mod folders;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/driver_hubs_tests.rs"]
mod driver_hubs_tests;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/test_shared.rs"]
mod test_shared;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/ops_hubs_tests.rs"]
mod ops_hubs_tests;
pub mod host;
mod http;
mod http_api; // the listener of the control API over loopback (M28-P07d): the top, which the tools server no longer sits under
pub mod ident;
pub mod image_store;
pub mod ipc;
pub mod preview_html;
pub mod preview_srv;
mod llm;
mod lifecycle;
mod limits; // what is left of the limits of every program, for the last line of the window (M31-P16)
pub mod quota_ops; // official provider reset credit refresh and direct consume (`M33-P97`)
pub mod local;
mod login;
mod mcp;
pub mod memory;
mod new_session;
mod notify;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/lead_table_tests.rs"]
mod lead_table_tests;
mod put_away;
pub mod provider_install;
mod registry;
mod renew; // the host becomes another build of itself and its programs go on (M31-P12)
pub mod sandbox_ops;
mod screen_tools_host;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/screen_tools_host_tests.rs"]
mod screen_tools_host_tests;
mod search;
pub mod session_tmp;
mod signin;
pub mod terminal;
#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/terminal_hubs_tests.rs"]
mod terminal_hubs_tests;
mod tools;
mod tools_sessions;
mod workspace;

/// Registers the two programs a provider session runs (`claude`, `codex`) in the port the host owns (`program`); the executable calls it first, as for `browser::register`.
pub fn register_programs() {
    claude::register();
    codex::register();
    quota_ops::register_codex_ping(codex::ping_rate_limits);
}

/// Registers the parts that take a share in the life of a session (`parts`) in the registry the host owns (`hooks`); the executable calls it after `register_programs`.
pub fn register_parts() {
    lico_calls::register_host(std::sync::Arc::new(calls_host::HostCalls));
    parts::register();
    signin::register_signed_in_hook(quota_ops::prewarm_account);
}

/// A test builds no executable, so the registries that the executable fills (`register_programs`, `register_parts`) are filled by the first test that builds a host state, once.
#[cfg(test)]
pub(crate) fn seed_for_tests() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        register_programs();
        register_parts();
        provider_install::register();
    });
}
