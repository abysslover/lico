//! A session that is off is opened again because another session asked for it by its name (M33-P51). The owner's rule: a name is one session. No second one is made beside it; its earlier conversation stays
//! above, and below one line `[new context]` it goes on at once with the work it is given.

use std::sync::Arc;

use crate::core::{self, Reply, Shared};

/// Opens `session`, which is off, and lets `give` send it the work, when there is some. `anew`: in an empty context that knows the last turns; else, and when nothing was said in it yet, in the conversation it had.
pub(crate) fn run(shared: &Arc<Shared>, session: &str, anew: bool, give: Option<&dyn Fn() -> Reply>) -> Result<(), &'static str> {
    crate::held::refuse_resume(shared, session)?;
    crate::put_away::refuse_resume(shared, session)?;
    let done = match give.filter(|_| anew) {
        Some(give) => super::renewed::with_work(shared, session, give),
        None => Err("no_conversation_yet"),
    };
    let done = match done {
        Err("no_conversation_yet") => as_it_was(shared, session).and_then(|opened| give.map_or(Ok(opened), |give| give())),
        done => done,
    };
    done?;
    crate::guard::clear(session);
    super::bots_ops::resumed(shared, session); // a pinned Bot is kept alive again
    Ok(())
}

fn as_it_was(shared: &Arc<Shared>, session: &str) -> Reply {
    super::smooth::resuming(shared, session);
    let found = core::find(shared, session).ok_or("unknown_session")?;
    let (conversation, generation) = { let s = found.lock().unwrap(); (s.codex_thread.clone(), s.generation as i64) };
    let opened = core::session_resume(shared, session, generation);
    crate::lifecycle::log_resume("session.resume", session, conversation.as_deref(), false, false, Some("host:agent_create"), &opened);
    if opened.is_ok() {
        crate::input::started(shared, session);
    }
    opened
}
