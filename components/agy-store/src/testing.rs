//! The stores that `make-agy-fixtures` writes with the real SQLite library, for whoever tests with the component (the unit tests of the reader and the tests of a
//! module that reads through it). Nothing here is a file of the owner's: every conversation in them is invented. Never in the production build.

/// A conversation of 40 turns in a file of small pages (512 bytes), so that the table is a tree of several levels and some steps overflow.
pub const PAGED: &[u8] = include_bytes!("../fixtures/paged.db");
/// What was said in `PAGED`, oldest first, as `make-agy-fixtures` wrote it down.
pub const PAGED_SAID: &str = include_str!("../fixtures/paged.json");
/// A store of another shape, which is refused.
pub const OTHER: &[u8] = include_bytes!("../fixtures/other.db");
/// A conversation whose last answer the program is still writing (status 1).
pub const RUNNING: &[u8] = include_bytes!("../fixtures/running.db");
/// The same conversation as `PAGED` as a program that is writing it leaves it: the last 14 steps only in the log `LOG`.
pub const WALLED: &[u8] = include_bytes!("../fixtures/walled.db");
/// The write-ahead log of `WALLED`.
pub const LOG: &[u8] = include_bytes!("../fixtures/walled.db-wal");
/// A store in the layout that was measured on the real stores (`user_version` 1 and the table text of `agy`).
pub const MEASURED: &[u8] = include_bytes!("../fixtures/measured.db");
/// The same header as `MEASURED` and another text of the table, which is refused.
pub const LAYOUT: &[u8] = include_bytes!("../fixtures/layout.db");
/// `MEASURED` with a saying of step format 1, which is refused.
pub const FORMAT: &[u8] = include_bytes!("../fixtures/format.db");
