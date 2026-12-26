//! How much the conversation of a session holds, as the window shows it (M31-P07v, the owner's words of 2026-12-26): a small **square** in the colours of the memory mark, green below the warning,
//! orange from it, red from the person's own limit (200,000 tokens unless `memory.json` says otherwise). The round mark is the memory: it says how much a session uses and asks nothing. The square is
//! what the question of `ctxask.rs` follows.

use std::sync::atomic::{AtomicU64, Ordering};

use lico_memguard::{ContextLimits, Level};
use serde_json::Value;

use super::memrow;
use super::Row;
use crate::gui::controls::{fill, Rect};

/// The figures the host sent (the defaults until it does).
static WARN: AtomicU64 = AtomicU64::new(160_000);
static LIMIT: AtomicU64 = AtomicU64::new(200_000);

pub fn limits() -> ContextLimits {
    ContextLimits { warn: WARN.load(Ordering::Relaxed), limit: LIMIT.load(Ordering::Relaxed) }
}

/// Takes the limits of a `status` reply when they are usable.
pub fn set_limits(status: &Value) {
    let said = |key: &str| status["context_limits"][key].as_u64().unwrap_or(0);
    let l = ContextLimits { warn: said("warn"), limit: said("limit") };
    if l.valid() {
        WARN.store(l.warn, Ordering::Relaxed);
        LIMIT.store(l.limit, Ordering::Relaxed);
    }
}

/// The level of a conversation that holds `fill`.
pub fn level_of((used, size): (u64, Option<u64>)) -> Level {
    limits().level(used, size)
}

/// The level of a running session's conversation; none while its program has not said how much it holds.
pub fn level(row: &Row) -> Option<Level> {
    row.fill.filter(|_| row.state == "running").map(level_of)
}

pub fn name(level: Level) -> &'static str {
    match level {
        Level::Ok => "ok",
        Level::Orange => "orange",
        Level::Red => "red",
    }
}

/// `301k`, `1.05M`: the tokens as the status line writes them.
pub fn tokens(n: u64) -> String {
    if n < 1000 { n.to_string() } else if n < 1_000_000 { format!("{}k", n / 1000) } else { format!("{:.2}M", n as f64 / 1e6) }
}

/// The words of the hint for a conversation: `context 301k, over your limit of 200k`.
pub fn hint(row: &Row) -> Option<String> {
    let (level, (used, _)) = (level(row)?, row.fill?);
    let tail = match level {
        Level::Ok => String::new(),
        Level::Orange => format!(", near your limit of {}", tokens(limits().limit)),
        Level::Red if used >= limits().limit => format!(", over your limit of {}", tokens(limits().limit)),
        Level::Red => ", nearly all its model can hold".into(),
    };
    Some(format!("context {}{tail}", tokens(used)))
}

/// The square in the middle of `r`, in the colour of `level`.
pub fn draw(buf: &mut [u32], width: usize, height: usize, r: Rect, level: Level) {
    let ink = memrow::ink(level, memrow::GREEN);
    let argb = 0xFF00_0000 | (u32::from(ink.r()) << 16) | (u32::from(ink.g()) << 8) | u32::from(ink.b());
    let half = (r[2] - r[0]).min(r[3] - r[1]) * 0.44; // a square of the height of a disc looks larger than it
    let (cx, cy) = ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
    fill(buf, width, height, [(cx - half).round(), (cy - half).round(), (cx + half).round(), (cy + half).round()], argb);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(used: u64, size: Option<u64>, state: &str) -> Row {
        Row { fill: Some((used, size)), state: state.into(), ..Default::default() }
    }

    #[test]
    fn the_persons_limit_decides_and_a_smaller_window_is_full_before_it() {
        let table = [
            (row(301_000, Some(1_050_000), "running"), Some(Level::Red)), // 29 percent of the window, and over the limit all the same
            (row(170_000, Some(1_050_000), "running"), Some(Level::Orange)),
            (row(120_000, Some(1_050_000), "running"), Some(Level::Ok)),
            (row(200_000, None, "running"), Some(Level::Red)),
            (row(180_000, Some(200_000), "running"), Some(Level::Red)),
            (row(140_000, Some(200_000), "running"), Some(Level::Orange)),
            (row(301_000, None, "disconnected"), None),
            (Row { state: "running".into(), ..Default::default() }, None),
        ];
        for (row, want) in table {
            assert_eq!(level(&row), want, "{:?} {}", row.fill, row.state);
        }
        assert_eq!(hint(&row(301_400, Some(1_050_000), "running")).unwrap(), "context 301k, over your limit of 200k");
        assert_eq!(hint(&row(185_000, Some(200_000), "running")).unwrap(), "context 185k, nearly all its model can hold");
        assert_eq!(hint(&row(12_000, None, "running")).unwrap(), "context 12k");
    }
}
