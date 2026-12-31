//! What a request to the host that does not block the window comes back as (`AsyncJob`) and its answer (`AsyncDone`): the window starts the request on a worker thread
//! (`App::spawn_host_call`) and handles the answer when the event loop gets it. Moved out of `panel.rs`, which has a size limit, without any change; the one request on a connection of its own
//! (`call_socket_within`) is here too, since `M25-P28e` needed the room.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use lico_os::unix::net::UnixStream;
use std::time::Duration;

use serde_json::{json, Value};

/// Per-session in-flight guards for asynchronous long-running RPCs so double-clicks never queue duplicate host calls.
#[derive(Default)]
pub(crate) struct InFlight {
    pub renew: HashSet<String>,
    pub cont: HashSet<String>,
    pub send: HashSet<String>,
    pub purge: HashSet<String>,
}

pub(crate) enum AsyncJob {
    FilesDir { req_id: u64, ssh_host: String, dir: String, keep_cursor: bool, fallback_tilde: bool, refreshed: bool },
    FilesPreview { req_id: u64, ssh_host: String, path: String, refreshed: bool },
    FolderWrite { req_id: u64, path: String, content: String },
    AccountCheck { req_id: u64, account: String },
    /// The host's answer to `account.keys` for the screen of an account's keyring (`M33-P28`).
    Services { account: String },
    /// The entries of one service (`account.keys.entries`), and the end of a key that was given to the keyring (`M33-P29`).
    ServiceUsers { account: String, service: String }, KeyKept { account: String },
    /// Non-blocking `account.keys.verify` check for `gh:<host>` (`M33-P79`).
    ServicesVerify { req_id: u64, account: String, host: String },
    SessionOptions { req_id: u64 },
    InitialDir,
    SessionStart { req_id: u64, created_cwd: Option<String>, one_touch: bool, renew_session: Option<String> },
    SessionRenew { session: String, generation: i64, agy: bool, switch_new: bool },
    SessionContinue { from: String, kind: &'static str, outside: bool },
    SessionPurge { ask: super::panel::confirm::Ask, worktree: Option<&'static str> },
    TransferSend { req_id: u64, from: String, to: String, source: super::panel::sendto::Source, text_len: usize },
    TabPlace { session: String, before: Option<String> },
    Display { op: &'static str, name: String },
    Search { req_id: u64, scope_all: bool },
    SearchJump { req_id: u64, session: String, seq: i64 },
    SidebarDir { req_id: u64, ssh_host: Option<String>, dir: String, keep_page: bool, fallback_root: bool },
    SidebarNavSave,
    SidebarChats { req_id: u64, scope_key: String, page: usize },
    /// The host's answer to what was said last in the conversation under the pointer (`M33-P39`, `talktip.rs`).
    Talk { of: String },
    ChatResume { req_id: u64, created_cwd: Option<String>, reading: bool },
    /// The host's answer to `session.archive` (`M31-P07o`).
    PutAway { provider: String, conversation: String, title: String, archived: bool, force: bool },
    CallGet { call_id: String }, CallSay { call_id: String, text: String },
    CallAction,
    /// The host's answer to the `call.start` of the page of no call; `text` is what is said in it next (`M33-P15`).
    CallStart { text: String },
    LlmFind { req_id: u64 },
    LocalScan { req_id: u64 },
    Sandbox { req_id: u64, op: &'static str },
    Browser(super::browser_view::BrowserJob),
    Terminal(super::terminal::TermJob),
    Archive { extract: bool },
    /// The system has no program for the file it was asked to open (`M32`).
    Unopened { path: String },
    /// The host's answer to `files.place`: files dropped onto a chat that works on another computer (`M29-P15`).
    Placed(super::drop_ui::Copying),
    /// The host's answer to `session.choices` or to `session.choose` for the window `Model and effort` (`M25-P14b`).
    Choices { req_id: u64 },
    /// The same answer for the list of `/` (`M31-P07y`).
    Slash { session: String },
    /// The host's answer to `find.words` for the window `Search words` (`M25-P28e`).
    Words { req_id: u64 },
    /// The host's answer to the `decision.list` of the Dashboard that waits for the board to change (`M27-P04c`).
    Dashboard { req_id: u64 },
    /// The host's answer to `reports.read` for Dashboard Decision Analytics and Search Reports.
    Reports { req_id: u64 },
    /// On-demand provider auto-installer IPC replies (`M34-P09`).
    ProviderInstallStart { provider: String },
    ProviderInstallStatus { req_id: u64, provider: String },
    ProviderInstallCancel { provider: String },
    /// `session.move` (45 s) and `project.migrate` (90 s) IPC replies.
    SessionMove { req_id: u64, session: String, dir: String },
    ProjectMigrate { req_id: u64, dry_run: bool, from: String, dir: String },
    /// Non-blocking fleet control IPC replies (`M33-P75`).
    Fleet { op: &'static str },
    /// On-demand loopback universal file preview reply (`M33-P96`).
    PreviewOpen { name: String },
    /// Non-blocking quota/reset credit query and direct reset IPC replies (`M33-P97`).
    QuotaRefresh { who: String },
    QuotaReset { who: String, account: Option<String> },
}

pub(crate) struct AsyncDone {
    pub job: AsyncJob,
    pub reply: Value,
}

/// One request on a connection of its own, waiting at most `seconds` for the reply.
pub(crate) fn call_socket_within(socket: &str, request: Value, seconds: u64) -> Value {
    let Ok(mut conn) = UnixStream::connect(socket) else { return json!({"ok": 0, "error": "host_unreachable"}) };
    conn.set_read_timeout(Some(Duration::from_secs(seconds))).ok();
    conn.set_write_timeout(Some(Duration::from_secs(seconds))).ok();
    let mut line = request.to_string();
    line.push('\n');
    if conn.write_all(line.as_bytes()).is_err() {
        return json!({"ok": 0, "error": "host_unreachable"});
    }
    let mut reader = BufReader::new(conn);
    loop {
        let mut reply = String::new();
        match reader.read_line(&mut reply) {
            Ok(n) if n > 0 => {
                if let Ok(value) = serde_json::from_str::<Value>(&reply) {
                    if value.get("ok").is_some() {
                        return value;
                    }
                }
            }
            _ => return json!({"ok": 0, "error": "host_timeout"}),
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/async_rpc_tests.rs"]
mod async_rpc_tests;
