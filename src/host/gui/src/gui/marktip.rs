//! What the two marks of a session say (M33-P37, the owner's words of 2026-12-28): the disc is the memory of the session and the square is how much its conversation holds. They are two things in one
//! place, so the pointer on either of them says both (`hovertip.rs` draws the box): the memory with its processes, the largest process when that makes the disc orange or red, and the context.

use super::chatcard::State;
use super::ui::{ctxrow, memrow, Row};
use lico_memguard::Level;

/// What stands in front of a line of the box: the picture of the card that the line is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mark {
    Memory(State),
    Context(Level),
    /// A warning or stalled line explaining why a session mark is orange or red.
    Warn(Level),
    /// A line of what was said last, by the person or the agent (`talktip.rs`).
    Said { person: bool },
    /// A name that was given: it is shown whole and as it is, in no other language (`M33-P54`).
    Name,
    /// Metadata or status text (archived, deleted, last spoken, URL, program, sub-agent count, toolbar help, reason).
    Meta,
    /// A session context line returned by `contexts_of(...)`.
    ContextLine,
    None,
}

/// The lines of the box of `row` at `now`; none for a session that does not run or of which nothing is known yet.
pub(super) fn lines(row: &Row, now: u64) -> Vec<(Mark, String)> {
    let kb = if row.rss_kb > 0 { row.rss_kb } else { row.memory_kb };
    if row.state != "running" || (kb == 0 && row.fill.is_none()) {
        return Vec::new();
    }
    let stalled = memrow::stalled(row, now);
    let level = memrow::level(row);
    let disc = Mark::Memory(State::Open(if stalled { level.max(Level::Orange) } else { level }));
    let mut out = vec![(disc, match (kb, row.processes) {
        (0, _) => "Memory not known yet".to_string(),
        (_, 0 | 1) => format!("Memory {}, 1 process", memrow::long(kb)),
        (_, n) => format!("Memory {}, {n} processes", memrow::long(kb)),
    })];
    let (largest, limit) = (memrow::long(row.max_rss_kb), memrow::long(memrow::limits().limit_mb * 1024));
    match level {
        Level::Ok => {}
        Level::Orange => out.push((Mark::Warn(Level::Orange), format!("Largest process {largest}, near your limit of {limit}"))),
        Level::Red => out.push((Mark::Warn(Level::Red), format!("Largest process {largest}, over your limit of {limit}"))),
    }
    if stalled {
        out.push((Mark::Warn(level.max(Level::Orange)), format!("Works, but its {}", lico_memguard::quiet_text(memrow::quiet_secs(row, now))))); // why a disc is orange whose memory is fine
    }
    out.push(match (ctxrow::level(row), ctxrow::hint(row)) {
        (Some(level), Some(hint)) => (Mark::Context(level), hint.replacen('c', "C", 1)),
        _ => (Mark::None, "Context fill not known yet".to_string()),
    });
    out
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/marktip_tests.rs"]
mod tests;
