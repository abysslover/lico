//! `M33-P21`: what the picture of the tab `Usage` shows, as plain values: `numbers_ui.rs` puts them together, `numbers_paint.rs` draws them. It knows nothing of the window, so the lines of the boards
//! (`board_ui.rs`), which the files window uses too, can carry a picture without knowing the Dashboard.

/// The numbers of the cross, the three spans, view modes, cached toggle, and program filter among the boxes that can be pressed (`Action::BoardTab`).
pub(crate) const CLOSE: usize = 50;
pub(crate) const SPANS: usize = 60;
pub(crate) const MODES: usize = 64; // 64 = By tier, 65 = By program
pub(crate) const CACHE_TOGGLE: usize = 66;
pub(crate) const PROG_FILTER: usize = 67;

/// The programs in the order of the picture: a program keeps its colour whatever the others did.
pub(crate) const PROGRAMS: [(&str, &str); 4] = [("claude", "Claude"), ("codex", "Codex"), ("agy", "Agy"), ("local", "Local LLM")];
/// The three spans: the word, and how many columns the picture has at most.
pub(crate) const SPAN: [(&str, usize); 3] = [("Day", 31), ("Week", 27), ("Month", 7)];
/// The two chart views: billing tiers (default) and programs.
pub(crate) const MODES_LABEL: [&str; 2] = ["By tier", "By program"];

/// `[fresh, again, out, cache_write]` of each program of `PROGRAMS`.
/// `fresh` is `input_tokens + cache_write` so `work()` remains backward-compatible.
pub(crate) type Used = [[u64; 4]; 4];

/// One column of the picture.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Column {
    /// The words under it (`12-27`, `2026-12`).
    pub name: String,
    pub used: Used,
}

/// What is drawn over the lines of the tab.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct View {
    pub sessions: Option<[u64; 4]>,
    pub index: Option<(bool, u64, u64)>,
    pub counting: Option<u8>,
    pub span: usize,
    /// `0 = By tier` (default), `1 = By program`.
    pub mode: usize,
    /// Whether `Cached read` is included in the bar stacks (default `true`).
    pub show_cached: bool,
    /// Optional program filter in `By tier` mode (`None` = all programs).
    pub program: Option<usize>,
    /// The oldest first; none while nothing was counted.
    pub columns: Option<Vec<Column>>,
    /// Today, this week and this month.
    pub sums: [Used; 3],
    /// How many lines the picture takes, and whether the arrows are on the three spans.
    pub lines: usize,
    pub focused: bool,
}

/// What was new for the model or written by it (`fresh + out`), excluding cached reads.
pub(crate) fn work(used: &[u64; 4]) -> u64 {
    used[0].saturating_add(used[2])
}

/// Uncached input read tokens billed at 1x (`fresh - cache_write`).
pub(crate) fn uncached_read(used: &[u64; 4]) -> u64 {
    used[0].saturating_sub(used[3])
}

/// Prompt-cache creation write tokens (Claude `cache_creation_input_tokens`).
pub(crate) fn cache_write(used: &[u64; 4]) -> u64 {
    used[3]
}

/// Prompt-cache read tokens (`again` / `cache_read_input_tokens` / `cached_input_tokens`).
pub(crate) fn cached_read(used: &[u64; 4]) -> u64 {
    used[1]
}

/// Output tokens written by the model (`out`).
pub(crate) fn written(used: &[u64; 4]) -> u64 {
    used[2]
}

/// All tokens including cached reads (`fresh + again + out`).
pub(crate) fn total_with_cache(used: &[u64; 4]) -> u64 {
    work(used).saturating_add(used[1])
}

/// Billing tier totals `[Output, Cache write, Input (Read), Cached read]` (bottom-to-top stack order),
/// summed over all programs or filtered to a single program index.
pub(crate) fn tier_totals(used: &Used, filter: Option<usize>) -> [u64; 4] {
    let mut out = [0u64; 4];
    for (p, u) in used.iter().enumerate() {
        if filter.is_none_or(|f| f == p) {
            out[0] = out[0].saturating_add(written(u));
            out[1] = out[1].saturating_add(cache_write(u));
            out[2] = out[2].saturating_add(uncached_read(u));
            out[3] = out[3].saturating_add(cached_read(u));
        }
    }
    out
}

/// `950`, `12k`, `1.2M`, `34M`, `5.6B`: a number of tokens in as few signs as tell its size.
pub(crate) fn short(n: u64) -> String {
    let (unit, sign) = match n {
        0..=999 => return n.to_string(),
        1_000..=999_499 => (1e3, "k"),
        999_500..=999_499_999 => (1e6, "M"),
        _ => (1e9, "B"),
    };
    let value = n as f64 / unit;
    if value < 9.95 { format!("{value:.1}{sign}") } else { format!("{value:.0}{sign}") }
}

/// `12,034`.
pub(crate) fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let parts: Vec<&str> = digits.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or_default()).collect();
    parts.join(",")
}
