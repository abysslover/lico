//! Cadences a test may shorten (M25-P28c-5-T). A host started by a test can be told to look more often than a person's host does, so that a test waits for the look and not for the
//! whole of the person's interval. The variable only ever **shortens**: a value outside `floor..=default`, or one that is not a whole number of milliseconds, is ignored and the
//! default stands, so no setting can make the host look slower or hammer a directory. A leaf: it names no other module.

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
mod tests {
    use super::*;

    #[test]
    fn a_value_inside_the_bounds_shortens_the_cadence_and_anything_else_leaves_the_default() {
        assert_eq!(millis_from(Some("300"), 100, 2_000), 300);
        assert_eq!(millis_from(Some(" 300 "), 100, 2_000), 300, "a trailing newline or space is not a reason to ignore it");
        assert_eq!(millis_from(Some("100"), 100, 2_000), 100, "the floor itself is allowed");
        assert_eq!(millis_from(Some("2000"), 100, 2_000), 2_000, "the default itself is the same as none");
        for raw in [None, Some(""), Some("fast"), Some("-5"), Some("1.5"), Some("99"), Some("2001"), Some("999999999999999999999999")] {
            assert_eq!(millis_from(raw, 100, 2_000), 2_000, "{raw:?} is ignored: never longer than the person's interval, never shorter than the floor");
        }
    }

    #[test]
    fn the_cadence_of_a_name_nobody_set_is_the_default() {
        assert_eq!(shortened("LICO_KNOB_NOBODY_SETS_THIS", Duration::from_millis(100), Duration::from_secs(2)), Duration::from_secs(2));
    }
}
