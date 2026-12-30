//! Cadences a test may shorten (M25-P28c-5-T). A host started by a test can be told to look more often than a person's host does, so that a test waits for the look and not for the
//! whole of the person's interval. The variable only ever **shortens**: a value outside `floor..=default`, or one that is not a whole number of milliseconds, is ignored and the
//! default stands, so no setting can make the host look slower or hammer a directory. It names no other module.

use std::time::Duration;

/// `default` unless `raw` is a whole number of milliseconds from `floor` to `default`.
pub fn millis_from(raw: Option<&str>, floor: u64, default: u64) -> u64 {
    raw.and_then(|v| v.trim().parse::<u64>().ok()).filter(|n| (floor..=default).contains(n)).unwrap_or(default)
}

/// The cadence named by the variable `name`, in the bounds above; read each time it is called, so a caller keeps the answer (`OnceLock`).
pub fn shortened(name: &str, floor: Duration, default: Duration) -> Duration {
    Duration::from_millis(millis_from(std::env::var(name).ok().as_deref(), floor.as_millis() as u64, default.as_millis() as u64))
}

#[cfg(test)]
#[path = "../../../tests/components/util/unit/knob__tests.rs"]
mod tests;
