//! Thin host adapter wiring `lico-screen-tools` (`ScreenToolsHost`, `vdisplay`, `computer::real`) into `lico-host`.

use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, OnceLock};

use serde_json::{json, Map, Value};

use crate::core::{self, Shared};
use crate::mcp::{Answer as McpAnswer, Block as McpBlock};
use crate::memory::Figure;
use crate::pending::{self, Asked as HostAsked, Request as HostRequest};
use crate::session::State;
use lico_screen_tools::{
    clipwrite, computer, screentools, vdisplay, Answer, ApprovalRequest, Asked, Block, ScreenToolsHost,
};

/// Asks for the person's own screen with a card of the Dashboard: the number of the card and whether it was there already; none when the session has no project. The boards are above this module, so the
/// root says who does it (`parts`).
pub(crate) type AskWithCard = fn(&Shared, &str, &str) -> Option<Result<(i64, bool), String>>;
pub(crate) static ASK_WITH_CARD: OnceLock<AskWithCard> = OnceLock::new();

#[derive(Clone)]
pub(crate) struct HostTools(pub(crate) Arc<Shared>);

impl ScreenToolsHost for HostTools {
    fn job_bin(&self) -> &Path {
        &self.0.cfg.job_bin
    }

    fn handoff_dir(&self) -> &Path {
        &self.0.cfg.handoff_dir
    }

    fn held_text(&self) -> &Arc<AtomicUsize> {
        pending::held_text()
    }

    fn session_running(&self, caller: &str) -> bool {
        core::find(&self.0, caller).is_some_and(|found| {
            let s = found.lock().unwrap();
            !s.purged && s.state == State::Running
        })
    }

    fn has_grant(&self, caller: &str, tool: &str, target: &str, now: u64) -> bool {
        core::find(&self.0, caller).is_some_and(|found| found.lock().unwrap().pending.grants.has(tool, target, now))
    }

    fn take_grant(&self, caller: &str, tool: &str, target: &str, now: u64) -> bool {
        core::find(&self.0, caller).is_some_and(|found| found.lock().unwrap().pending.grants.take(tool, target, now))
    }

    fn give_grant(&self, caller: &str, tool: &'static str, target: &str, now: u64) -> bool {
        core::find(&self.0, caller).map(|found| found.lock().unwrap().pending.grants.give(tool, target, now)).is_some()
    }

    fn unasked(&self) -> bool {
        pending::unasked(&self.0)
    }

    fn sweep_pending(&self, caller: &str) {
        pending::sweep(&self.0, caller);
    }

    fn pending_approval(
        &self,
        caller: &str,
        request: &ApprovalRequest<'_>,
        now: u64,
        held: &Arc<AtomicUsize>,
    ) -> Result<Asked, String> {
        if request.tool == "computer" {
            if let Some(asked) = ASK_WITH_CARD.get().and_then(|ask| ask(&self.0, caller, request.text)) {
                return asked.map(|(card, again)| if again { Asked::Again(card) } else { Asked::New(card) });
            }
        }
        let host_req = HostRequest {
            tool: request.tool,
            target: request.target,
            who: request.who,
            card: request.card,
            text: request.text,
        };
        pending::ask(&self.0, caller, &host_req, now, held).map(|asked| match asked {
            HostAsked::New(id) => Asked::New(id),
            HostAsked::Again(id) => Asked::Again(id),
        })
    }

    fn deliver_to_session(&self, caller: &str, approval_id: i64, words: &str) {
        pending::notify(&self.0, caller, approval_id, words);
    }

    fn clipboard_has_window(&self) -> bool {
        clipwrite::has_window(&self.0)
    }

    fn clipboard_relay(&self, text: &str) -> Result<(), &'static str> {
        let mut request = Map::new();
        request.insert("kind".into(), json!("text"));
        request.insert("text".into(), json!(text));
        request.insert("timeout_ms".into(), json!(clipwrite::TIMEOUT_DEFAULT_MS));
        clipwrite::write(&self.0, &request).map(|_| ())
    }
}

fn into_mcp(answer: Answer) -> McpAnswer {
    match answer {
        Answer::Text(t) => McpAnswer::Text(t),
        Answer::Blocks(blocks) => McpAnswer::Blocks(
            blocks
                .into_iter()
                .map(|b| match b {
                    Block::Text(t) => McpBlock::Text(t),
                    Block::Image { data, mime } => McpBlock::Image { data, mime },
                })
                .collect(),
        ),
    }
}

pub(crate) fn capture(shared: &Arc<Shared>, caller: &str, arguments: &Map<String, Value>) -> Result<McpAnswer, String> {
    screentools::capture(&HostTools(shared.clone()), caller, arguments).map(into_mcp)
}

pub(crate) fn clipboard_read(shared: &Arc<Shared>, caller: &str, arguments: &Map<String, Value>) -> Result<McpAnswer, String> {
    screentools::clipboard_read(&HostTools(shared.clone()), caller, arguments).map(into_mcp)
}

pub(crate) fn clipboard_write(shared: &Arc<Shared>, caller: &str, arguments: &Map<String, Value>) -> Result<McpAnswer, String> {
    screentools::clipboard_write(&HostTools(shared.clone()), caller, arguments).map(into_mcp)
}

pub(crate) fn computer(shared: &Arc<Shared>, caller: &str, arguments: &Map<String, Value>) -> Result<McpAnswer, String> {
    computer::computer(&HostTools(shared.clone()), caller, arguments).map(into_mcp)
}

pub(crate) fn perform_screentools(
    shared: &Arc<Shared>, caller: &str, id: i64, tool: &str, target: &str, who: &str, text: &str,
) -> Result<String, String> {
    screentools::perform(&HostTools(shared.clone()), caller, id, tool, target, who, text)
}

pub(crate) fn perform_computer(shared: &Arc<Shared>, caller: &str) -> Result<String, String> {
    computer::perform(&HostTools(shared.clone()), caller)
}

pub(crate) fn real_status_json(shared: &Shared) -> Value {
    computer::real::status_json_with(shared, crate::transfer::session_label)
}

pub(crate) fn vdisplay_info(session: &str) -> Option<(String, Figure)> {
    vdisplay::info(session).map(|(disp, m)| {
        (
            disp,
            Figure {
                private_kb: m.private_kb,
                rss_kb: m.rss_kb,
                max_rss_kb: m.max_rss_kb,
                main_rss_kb: 0, // (a display is no program of a session)
                processes: m.processes,
            },
        )
    })
}
