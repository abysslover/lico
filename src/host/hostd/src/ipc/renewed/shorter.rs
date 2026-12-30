//! An Exit and Continue of agy that stays in the program which runs, and in its conversation (M36-P08): agy has no way to empty it, but it can make it short while it works. The path is the one of `in_place`, with its
//! marks, its patience and its late state; what is agy's own is here. The hand-over goes as the next message when the transcript of the conversation says that it is short (`shortened`), in the same step and before
//! anything else is given to the program. When it could not be made short everything is as it was.

use super::*;
use crate::program::Given;
use std::sync::mpsc::{channel, Receiver};

/// The conversation could not be made short, and nothing was changed.
pub(crate) const FAILED: &str = "not_shortened";

/// How much is told of what the steps gave since, in letters: the end of it.
const STEPS: usize = 1_500;

/// Whether agy is the program of `s`: its turns are not cut, and go on in the short context.
pub(super) fn is_agy(s: &Session) -> bool { s.provider == "agy" }

/// What the steps of `records` did and gave. The step that was finished before the conversation was made short is in no other place that agy would look at: the summary is one line, and the words were made before.
pub(super) fn steps(records: &[(i64, Vec<u8>)]) -> Option<String> {
    let of_a_step = |line: &str| (line.starts_with("> ") || line.starts_with("$ ") || line.starts_with("[tool] ") || line.starts_with("[patch] ")) && line.trim() != ">";
    let lines: Vec<String> = records.iter().map(|(_, line)| String::from_utf8_lossy(line).to_string()).filter(|line| of_a_step(line)).collect();
    let mut left = STEPS;
    let from = lines.len() - lines.iter().rev().take_while(|line| { let fits = line.chars().count() < left; left = left.saturating_sub(line.chars().count() + 1); fits }).count();
    let (more, told) = (if from > 0 { "  ... (more before it is in the record)\n" } else { "" }, lines[from..].iter().map(|line| format!("  {line}\n")).collect::<String>());
    (!told.is_empty()).then(|| format!("Your steps, and what they gave (a line with > is of a result; it may be of a step from before):\n{more}{told}"))
}

/// Whether agy holds something that would end with its program: the session stays in it then. What is not known is taken for held.
pub(super) fn stays(s: &Session) -> bool {
    let there = s.provider == "agy" && s.state == State::Running && s.codex_thread.is_some() && s.emptying.is_none();
    there && s.driver.as_ref().is_some_and(|link| s.busy || link.stand().holds || crate::chats::helpers::at_work(&s.id) > 0)
}

fn stand(s: &Session) -> lico_driver::Stand {
    s.driver.as_ref().map_or(Default::default(), |link| link.stand())
}

/// The turn that is open only waits for work of its own: nothing is cut in it.
pub(super) fn rests(s: &Session) -> bool { s.driver.is_some() && s.busy && s.resting }

/// Near the limit: whether nothing that this session runs stands in the way. The helpers of a program that is started again end with it; agy that stays keeps them, and has to be asked nothing by then. One whose
/// conversation could not be made short is tried again when a turn has ended.
pub(crate) fn lets_go_on(s: &Session) -> bool {
    if !stays(s) { return crate::chats::helpers::at_work(&s.id) == 0; }
    let stand = stand(s);
    !stand.asks && !stand.not_shortened
}

/// The change waits for the person: a permission or a question of agy is open, and nothing can be given to it that is not the answer.
pub(super) fn waits_for_an_answer(s: &Session) -> bool {
    s.driver.is_some() && s.state == State::Running && s.emptying.is_some() && (!s.approvals.is_empty() || stand(s).asks)
}

pub(super) fn failed(s: &Session) -> bool { stand(s).not_shortened }

/// Asks agy to make its conversation short, for the words `text`. The hand-over stands on the disk for it before it is asked.
pub(super) fn empties(shared: &Shared, s: &mut Session, text: &str) -> Result<Receiver<Emptied>, &'static str> {
    crate::ipc::smooth::for_the_same(shared, s, text);
    let (tell, told) = channel();
    let link = s.driver.as_mut().ok_or("session_disconnected")?;
    link.shorten(Box::new(move |done| { let _ = tell.send(if done { Emptied::Yes } else { Emptied::No }); }))?;
    Ok(told)
}

/// It is known whether the conversation of `s` is short now (`hooks::shortened`); a turn is `open` in it. The words it goes on with before all that waits. None: with no turn open, the hand-over stands before what
/// waits, or waits itself for the next message.
pub(crate) fn shortened(shared: &Shared, s: &mut Session, done: bool, open: bool) -> Option<(String, String)> {
    let asked = s.emptying.take();
    let late = if asked.is_none() && done { crate::ipc::smooth::late::comes(shared, s) } else { None }; // (agy made up for one that had failed)
    let known = asked.or(late).unwrap_or(s.next_seq - 1);
    let (ran, stops) = (s.busy, open && s.stopping);
    let worked = std::mem::take(&mut s.cut) || late.is_some() && in_place::works(s) && !rests(s);
    if open { s.set_busy(true); }
    let lead = if done {
        let since = in_place::said_since(s, known, &Given::default()).or_else(|| stops.then(in_place::is_stopped));
        crate::tokens::forget_fill(&s.id);
        s.begins_anew = true;
        s.begins_context(Begins::Shortened);
        crate::ipc::smooth::was_shortened(shared, s, since.as_deref());
        s.needs_no_compact();
        hand_over_now(shared, s, open && !stops, worked && !stops)
    } else {
        if asked.is_some() { crate::ipc::smooth::late::keeps(shared, s, known); }
        crate::ipc::smooth::put_back(shared, s);
        s.append(crate::tokens::NOT_COMPACTED.as_bytes().to_vec());
        (open && !stops).then(go_on_word) // (agy closed the turn with it, and hears of the end of what it runs in a turn alone)
    };
    if open {
        if !ran { s.peer_turn.goes_over(s.waiting.len() + 1); } // (nobody had asked for the turn that is open: it has a place of its own, and its words are nobody's answer)
        crate::input::changed_in_a_turn(s);
    } else {
        crate::input::changed(s);
        crate::calls::flush_deferred(s);
    }
    crate::flags::mark_dirty();
    lead
}

fn hand_over_now(shared: &Shared, s: &mut Session, open: bool, worked: bool) -> Option<(String, String)> {
    let id = format!("c-{}", lico_util::random::random_hex(8));
    let word = if worked { "Go on with the work from where it stopped." } else { "Nothing was stopped: what you run in the background goes on. Wait for its end as before, and say nothing of this." };
    let with_word = |words: String| format!("{words}[from lico | {} | go on]\n{word}", crate::transfer_words::hhmm_now());
    if open {
        return Some((id, with_word(crate::ipc::smooth::taken(shared, s).unwrap_or_default())));
    }
    let has = s.driver.as_ref().map_or(Vec::new(), |link| link.has());
    let speaks = |of_the_program: bool| s.waiting.iter().any(|(id, text)| has.contains(id) == of_the_program && !text.trim_start().starts_with('/'));
    if speaks(true) {
        return Some((id, crate::ipc::smooth::taken(shared, s)?)); // (its link puts them before the first of those)
    }
    if speaks(false) {
        crate::ipc::smooth::to_the_first_that_waits(shared, s);
        return None;
    }
    if s.stopping || !stand(s).runs && crate::chats::helpers::at_work(&s.id) == 0 {
        return None; // (nobody is woken for it: it goes with the next message)
    }
    let words = with_word(crate::ipc::smooth::taken(shared, s)?); // agy that waits for its work has to know of it: a turn of its own
    s.record_opening(&id, &words);
    s.peer_turn.goes_over(s.waiting.len() + 1);
    s.set_busy(true);
    Some((id, words))
}

#[cfg(test)]
#[path = "../../../../../../tests/host/hostd/unit/ipc/renewed/shorter_tests.rs"]
mod tests;
