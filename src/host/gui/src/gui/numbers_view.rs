//! `M33-P21`: what the picture of the tab `Usage` shows, as plain values: `numbers_ui.rs` puts them together, `numbers_paint.rs` draws them. It knows nothing of the window, so the lines of the boards
//! (`board_ui.rs`), which the files window uses too, can carry a picture without knowing the Dashboard.

/// The numbers of the cross and of the three spans among the boxes that can be pressed (`Action::BoardTab`).
pub(crate) const CLOSE: usize = 50;
pub(crate) const SPANS: usize = 60;

/// The programs in the order of the picture: a program keeps its colour whatever the others did.
pub(crate) const PROGRAMS: [(&str, &str); 4] = [("claude", "Claude"), ("codex", "Codex"), ("agy", "Agy"), ("local", "Local LLM")];
/// The three spans: the word, and how many columns the picture has at most.
pub(crate) const SPAN: [(&str, usize); 3] = [("Day", 31), ("Week", 27), ("Month", 7)];

/// `[read for the first time, read again from the cache, written]` of each program of `PROGRAMS`.
pub(crate) type Used = [[u64; 3]; 4];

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
    /// The oldest first; none while nothing was counted.
    pub columns: Option<Vec<Column>>,
    /// Today, this week and this month.
    pub sums: [Used; 3],
    /// How many lines the picture takes, and whether the arrows are on the three spans.
    pub lines: usize,
    pub focused: bool,
}

/// What was new for the model or written by it: what the columns show.
pub(crate) fn work(used: &[u64; 3]) -> u64 {
    used[0].saturating_add(used[2])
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
