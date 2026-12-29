//! The conversation of Codex that is emptied while its commands go on (M33-P24). Measured with 0.180.0: a second `thread/start` in the program that runs takes 10 ms, a command of the first thread goes on, and
//! its end is told to the client as before, as long as the first thread stays open. The host tells the agent (`left_running`), in the new thread, with the end of the earlier conversation before it. So nothing
//! has to be put into the new thread here.

use std::sync::mpsc::{self, Receiver, SyncSender};

use serde_json::Value;

use super::{codex_mut, rpc, thread_params, Pending};
use crate::program::{Emptied, Then};
use crate::session::Session;

pub(super) struct Asked {
    then: Then,
    tell: SyncSender<Emptied>,
}

impl Asked {
    /// Of a host that has ended since: its words for the new thread are gone (`after_a_new_build` took the session for one that stays), and the session says so.
    pub(super) fn of_another_host() -> Asked {
        Asked { then: Box::new(|s| s.begins_context(crate::contexts::Begins::Emptied)), tell: mpsc::sync_channel(1).0 }
    }
}

pub(super) fn begin(s: &mut Session, then: Then) -> Result<Receiver<Emptied>, &'static str> {
    let mode = s.mode;
    let link = codex_mut(&mut s.codex).ok_or("session_disconnected")?;
    let params = thread_params(mode, &link.cwd, None);
    let (tell, told) = mpsc::sync_channel(1);
    rpc(link, "thread/start", params, Pending::Anew(Asked { then, tell }), None)?;
    Ok(told)
}

pub(super) fn opened(s: &mut Session, asked: Asked, message: &Value) {
    let thread = message.pointer("/result/thread/id").and_then(Value::as_str);
    if let Some(thread) = thread {
        super::messages::flush_all(s); // (of commands that go on: what they print from now on is not of this conversation)
        s.holds(thread);
        if let Some(link) = codex_mut(&mut s.codex) { link.threads.goes_on_elsewhere(); }
        let goal = s.offered.said.goal.take(); // (of the earlier thread: one that is paused or stopped, `smooth::rests`)
        (asked.then)(s);
        if let Some(goal) = goal {
            super::goal::carry(s, &goal);
        }
    }
    let _ = asked.tell.try_send(if thread.is_some() { Emptied::Yes } else { Emptied::No });
}
