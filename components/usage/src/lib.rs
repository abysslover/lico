//! How many tokens each program used on each day (`M33-P21`, the owner's words of 2026-12-27). The numbers come from the records Claude Code and Codex write themselves, so a conversation held
//! outside Lico counts too. A record is read once; later only what was added to it. What is kept is one small file: the sums of the days, and for each record how far it was read.

mod book;
mod line;
mod read;

pub use book::{turn_used, turns, Book, Seen};
pub use line::{claude_line, codex_line, Said};
pub use read::{count, records, Record, MAX_LINE};

/// The tokens of one day or one answer. `fresh`: read by the model for the first time (what the person and the tools gave, and what was put into the provider's cache); `again`: read again from the
/// cache, which is most of a long conversation and costs little; `out`: written by the model; `cache_write`: the subset of `fresh` representing prompt-cache creation writes (Claude `cache_creation_input_tokens`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Used {
    pub fresh: u64,
    pub again: u64,
    pub out: u64,
    pub cache_write: u64,
}

impl Used {
    pub fn add(&mut self, more: Used) {
        self.fresh = self.fresh.saturating_add(more.fresh);
        self.again = self.again.saturating_add(more.again);
        self.out = self.out.saturating_add(more.out);
        self.cache_write = self.cache_write.saturating_add(more.cache_write);
    }

    /// What was new in it: read for the first time (including cache writes) or written.
    pub fn work(&self) -> u64 {
        self.fresh.saturating_add(self.out)
    }

    /// Uncached input read tokens (`fresh - cache_write`).
    pub fn uncached_read(&self) -> u64 {
        self.fresh.saturating_sub(self.cache_write)
    }

    /// All tokens counted across every billing tier (`fresh + again + out`).
    pub fn total(&self) -> u64 {
        self.fresh.saturating_add(self.again).saturating_add(self.out)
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
#[path = "../../../tests/components/usage/unit/lib__tests.rs"]
mod tests;
