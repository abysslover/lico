//! Host screen-tool orchestration, helper job runner, real-screen grants, virtual displays,
//! clipboard write relay, pasted picture host adapters, and `xjob` dispatch (`lico-screen-tools`).

pub mod clipwrite;
pub mod computer;
pub mod helper;
pub mod pasted;
pub mod screentools;
#[cfg(any(test, feature = "testing"))]
pub mod testgate;
pub mod vdisplay;
pub mod xjob;

#[cfg(test)]
#[path = "../../../tests/components/screen-tools/unit/test_support.rs"]
mod test_support;

use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;

/// One block of a tool's answer.
#[derive(Debug, PartialEq)]
pub enum Block {
    Text(String),
    /// A picture: the base64 text of its bytes and its media type.
    Image { data: String, mime: &'static str },
}

/// What a tool answers: one text, or several blocks, the text first.
#[derive(Debug, PartialEq)]
pub enum Answer {
    Text(String),
    Blocks(Vec<Block>),
}

/// What an agent asks for that the person must allow first.
pub struct ApprovalRequest<'a> {
    pub tool: &'static str,
    pub target: &'a str,
    pub who: &'a str,
    pub card: &'a str,
    pub text: &'a str,
}

/// Outcome of asking for a person's approval.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    New(i64),
    Again(i64),
}

/// Port between `lico-screen-tools` and `lico-host` session approvals, notices, and clipboard relay.
pub trait ScreenToolsHost: Send + Sync {
    /// Path to the `lico` helper binary (`xjob`).
    fn job_bin(&self) -> &Path;
    /// Path to the host's handoff directory.
    fn handoff_dir(&self) -> &Path;
    /// Global counter of pending approval text bytes held across all sessions.
    fn held_text(&self) -> &Arc<AtomicUsize>;
    /// Whether `caller` currently exists, is not purged, and is `State::Running`.
    fn session_running(&self, caller: &str) -> bool;
    /// Whether `caller` holds a valid single-use grant for `(tool, target)` at `now`.
    fn has_grant(&self, caller: &str, tool: &str, target: &str, now: u64) -> bool;
    /// Consume a valid single-use grant for `(tool, target)` at `now`.
    fn take_grant(&self, caller: &str, tool: &str, target: &str, now: u64) -> bool;
    /// Store a single-use grant for `(tool, target)` at `now`.
    fn give_grant(&self, caller: &str, tool: &'static str, target: &str, now: u64) -> bool;
    /// Whether a picture, a read and a write are done with no question to the person (their standing word). Never asked for the person's own screen, which always needs their yes.
    fn unasked(&self) -> bool {
        false
    }
    /// Sweep expired pending requests on `caller`.
    fn sweep_pending(&self, caller: &str);
    /// Queue a pending approval card on `caller`'s row.
    fn pending_approval(
        &self,
        caller: &str,
        request: &ApprovalRequest<'_>,
        now: u64,
        held: &Arc<AtomicUsize>,
    ) -> Result<Asked, String>;
    /// Deliver an approval or relay outcome notice to `caller`.
    fn deliver_to_session(&self, caller: &str, approval_id: i64, words: &str);
    /// Whether a GUI window connection is currently attached to receive clipboard writes.
    fn clipboard_has_window(&self) -> bool;
    /// Relay a text clipboard write to the newest attached GUI window and wait for confirmation.
    fn clipboard_relay(&self, text: &str) -> Result<(), &'static str>;
    /// Optional hook for recording virtual-display memory usage for `session`.
    fn record_display_mem(&self, _session: &str, _display: &str) {}
}
