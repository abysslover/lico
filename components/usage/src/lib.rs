//! How many tokens each program used on each day (`M33-P21`, the owner's words of 2026-12-27). The numbers come from the records Claude Code and Codex write themselves, so a conversation held
//! outside Lico counts too. A record is read once; later only what was added to it. What is kept is one small file: the sums of the days, and for each record how far it was read.

mod book;
mod line;
mod read;

pub use book::{turn_used, turns, Book, Seen};
pub use line::{claude_line, codex_line, Said};
pub use read::{count, records, Record, MAX_LINE};

/// The tokens of one day or one answer. `fresh`: read by the model for the first time (what the person and the tools gave, and what was put into the provider's cache); `again`: read again from the
/// cache, which is most of a long conversation and costs little; `out`: written by the model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Used {
    pub fresh: u64,
    pub again: u64,
    pub out: u64,
}

impl Used {
    pub fn add(&mut self, more: Used) {
        self.fresh = self.fresh.saturating_add(more.fresh);
        self.again = self.again.saturating_add(more.again);
        self.out = self.out.saturating_add(more.out);
    }

    /// What was new in it: read for the first time or written.
    pub fn work(&self) -> u64 {
        self.fresh.saturating_add(self.out)
    }
}

/// The day a moment belongs to, in the time of this machine: days since 1970.
pub fn day_of(secs: u64) -> i64 {
    let secs = secs as i64;
    (secs + lico_util::time::utc_offset(secs)).div_euclid(86_400)
}

/// `2026-12-27` for a day.
pub fn day_text(day: i64) -> String {
    let c = lico_util::time::civil(day * 86_400, 0);
    format!("{:04}-{:02}-{:02}", c.year, c.month, c.day)
}

/// The day of `2026-12-27`.
pub fn day_from(text: &str) -> Option<i64> {
    (text.len() == 10).then(|| lico_util::time::parse_iso8601_ts(&format!("{text}T00:00:00Z")))?.map(|secs| (secs / 86_400) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_written_and_read_back_and_a_sum_never_goes_round() {
        assert_eq!((day_text(20_814), day_from("2026-12-27")), ("2026-12-27".to_string(), Some(20_814)));
        assert_eq!((day_from("2026-12-2"), day_from("2026-13-27"), day_from("yesterday!")), (None, None, None));
        let mut used = Used { fresh: u64::MAX, again: 1, out: 2 };
        used.add(Used { fresh: 1, again: 1, out: 1 });
        assert_eq!((used, used.work()), (Used { fresh: u64::MAX, again: 2, out: 3 }, u64::MAX));
        let noon = 20_814 * 86_400 + 43_200;
        assert!((day_of(noon) - 20_814).abs() <= 1, "within the day beside it, whatever the machine's zone is");
    }
}
