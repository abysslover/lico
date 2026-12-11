//! A small, read-only reader of the SQLite file `agy` keeps a conversation in (`M25-P26`).
//!
//! The product has no SQLite library (the offline build carries none), and it needs very little of one: the rows of one table, newest first, in pages. A rowid table is a B-tree of
//! pages; the rows are read from the right-most leaf backwards and only the pages that hold them are read, so what a read costs is the part asked for and not the file (a 104 MB file, the
//! last 50 rows: a few pages). Nothing is written, nothing is opened but the one file, and anything that is not what this reader was made for is **refused by name**, never guessed:
//! a file that is not SQLite 3, a text encoding other than UTF-8, a page that points outside the file, a cell that does not fit its page, a tree deeper than any real one. The format is
//! the documented one (the file format of SQLite 3: the header, the table B-tree pages, the record format, the overflow chain); a file in the middle of a write (a write-ahead log beside
//! it that holds frames) is not read at all, see `mod.rs`.

use std::fs::File;
use std::os::unix::fs::{FileExt, MetadataExt};

use super::wal::{Resume, Wal};

/// Why a file is not read: a name, no sentence.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Refused(pub &'static str);

/// The deepest tree followed: a real table of any size is under ten levels deep.
const MAX_DEPTH: usize = 24;
/// The most pages one read may touch (a loop in a damaged file ends here).
const MAX_PAGES_TOUCHED: usize = 20_000;
/// A row whose payload is longer than this is not read in full (`payload` says `None`): a step of that size is a tool's output, never what a person said.
pub const MAX_PAYLOAD: usize = 512 * 1024;

const TABLE_LEAF: u8 = 0x0D;
const TABLE_INTERIOR: u8 = 0x05;

pub struct Db {
    file: File,
    page_size: usize,
    usable: usize,
    pages: u32,
    /// The write-ahead log beside the file, when it holds committed pages (`M25-P32`): a page it has is read from it, in the place of the file's.
    wal: Option<Wal>,
    /// How many pages were read from the file: what a read costs, which the tests hold to the part asked for.
    pub reads: std::cell::Cell<usize>,
}

/// One row of a table B-tree as the leaf cell holds it: the local part of the payload and where the rest is.
pub struct Row {
    pub rowid: i64,
    pub total: usize,
    pub local: Vec<u8>,
    overflow: u32,
}

/// The columns of a payload in SQLite's record format.
pub struct Record<'a> {
    data: &'a [u8],
    serials: Vec<u64>,
    offsets: Vec<usize>,
}

pub fn varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut n: u64 = 0;
    for i in 0..9 {
        let x = *b.get(*at)?;
        *at += 1;
        if i == 8 {
            return Some((n << 8) | u64::from(x));
        }
        n = (n << 7) | u64::from(x & 0x7F);
        if x & 0x80 == 0 {
            return Some(n);
        }
    }
    None
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?)))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

impl Db {
    #[cfg(test)]
    pub fn open(file: File) -> Result<Db, Refused> {
        Db::open_walled(file, None)
    }

    /// The file with the log beside it: the pages the log holds are the pages of the file, as the program that wrote them sees it, and the size of the file is the size the last transaction left.
    pub fn open_walled(file: File, wal: Option<Wal>) -> Result<Db, Refused> {
        let mut head = [0u8; 100];
        file.read_exact_at(&mut head, 0).map_err(|_| Refused("header"))?;
        if &head[..16] != b"SQLite format 3\0" {
            return Err(Refused("not_sqlite"));
        }
        let page_size = match usize::from(u16::from_be_bytes([head[16], head[17]])) {
            1 => 65536,
            n if n >= 512 && n.is_power_of_two() => n,
            _ => return Err(Refused("page_size")),
        };
        let reserved = usize::from(head[20]);
        if page_size - reserved < 480 {
            return Err(Refused("page_size"));
        }
        if u32::from_be_bytes([head[56], head[57], head[58], head[59]]) != 1 {
            return Err(Refused("encoding")); // only UTF-8 text is read
        }
        let len = file.metadata().map_err(|_| Refused("header"))?.len();
        let pages = u32::try_from(len / page_size as u64).map_err(|_| Refused("size"))?;
        if pages == 0 {
            return Err(Refused("size"));
        }
        let pages = wal.as_ref().map_or(pages, |w| if w.pages > 0 { w.pages } else { pages });
        Ok(Db { file, page_size, usable: page_size - reserved, pages, wal, reads: std::cell::Cell::new(0) })
    }

    /// The size of a page of this file in bytes: what the log is read with.
    pub fn page_size_of(file: &File) -> Result<usize, Refused> {
        let mut head = [0u8; 18];
        file.read_exact_at(&mut head, 0).map_err(|_| Refused("header"))?;
        Ok(match usize::from(u16::from_be_bytes([head[16], head[17]])) {
            1 => 65536,
            n if n >= 512 && n.is_power_of_two() => n,
            _ => return Err(Refused("page_size")),
        })
    }

    /// What the next read of the log goes on from (`None` when there is no log with anything in it).
    pub fn resume(&self) -> Option<Resume> {
        self.wal.as_ref().map(Wal::resume)
    }

    /// The pages the log holds a committed frame of, and how many frames this read looked at (for the tests).
    #[cfg(test)]
    pub fn wal_counts(&self) -> Option<(usize, usize)> {
        self.wal.as_ref().map(|w| (w.held(), w.looked))
    }

    /// When the file was last written and how long it is: what a read checks again at its end, because a checkpoint (the log folded back into the file) changes both.
    pub fn stamp(&self) -> Option<(i64, i64, u64)> {
        self.file.metadata().ok().map(|m| (m.mtime(), m.mtime_nsec(), m.len()))
    }

    /// Whether the log (when there is one) is still the one that was read.
    pub fn log_unchanged(&self) -> bool {
        self.wal.as_ref().map_or(true, Wal::unchanged)
    }

    fn page(&self, n: u32) -> Result<Vec<u8>, Refused> {
        if n == 0 || n > self.pages {
            return Err(Refused("page_range"));
        }
        self.reads.set(self.reads.get() + 1);
        let mut buf = vec![0u8; self.page_size];
        if let Some(from_log) = self.wal.as_ref().and_then(|w| w.read_page(n, &mut buf)) {
            from_log?;
            return Ok(buf);
        }
        self.file.read_exact_at(&mut buf, u64::from(n - 1) * self.page_size as u64).map_err(|_| Refused("read"))?;
        Ok(buf)
    }

    /// The rows of the table whose root page is `root` with a rowid below `before`, newest first; `visit` says whether to go on.
    pub fn rows_before(&self, root: u32, before: i64, visit: &mut dyn FnMut(Row) -> Result<bool, Refused>) -> Result<(), Refused> {
        let mut touched = 0usize;
        self.walk(root, before, 0, &mut touched, visit).map(|_| ())
    }

    /// The rows of the table whose root page is `root` with a rowid above `after`, oldest first; `visit` says whether to go on.
    pub fn rows_after(&self, root: u32, after: i64, visit: &mut dyn FnMut(Row) -> Result<bool, Refused>) -> Result<(), Refused> {
        let mut touched = 0usize;
        self.walk_up(root, after, 0, &mut touched, visit).map(|_| ())
    }

    fn walk_up(&self, page_no: u32, after: i64, depth: usize, touched: &mut usize, visit: &mut dyn FnMut(Row) -> Result<bool, Refused>) -> Result<bool, Refused> {
        *touched += 1;
        if depth > MAX_DEPTH || *touched > MAX_PAGES_TOUCHED {
            return Err(Refused("tree"));
        }
        let page = self.page(page_no)?;
        let h = if page_no == 1 { 100 } else { 0 };
        let kind = *page.get(h).ok_or(Refused("page"))?;
        let count = be16(&page, h + 3).ok_or(Refused("page"))?;
        match kind {
            TABLE_INTERIOR => {
                let right = be32(&page, h + 8).ok_or(Refused("page"))?;
                for i in 0..count {
                    let off = be16(&page, h + 12 + 2 * i).ok_or(Refused("cell"))?;
                    let child = be32(&page, off).ok_or(Refused("cell"))?;
                    let mut at = off + 4;
                    let key = varint(&page, &mut at).ok_or(Refused("cell"))? as i64;
                    // the child holds rowids up to its key: when that is not above `after` nothing of it is wanted
                    if key > after && !self.walk_up(child, after, depth + 1, touched, visit)? {
                        return Ok(false);
                    }
                }
                self.walk_up(right, after, depth + 1, touched, visit)
            }
            TABLE_LEAF => {
                for i in 0..count {
                    let off = be16(&page, h + 8 + 2 * i).ok_or(Refused("cell"))?;
                    let row = self.leaf_cell(&page, off)?;
                    if row.rowid > after && !visit(row)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            _ => Err(Refused("page_kind")),
        }
    }

    fn walk(&self, page_no: u32, before: i64, depth: usize, touched: &mut usize, visit: &mut dyn FnMut(Row) -> Result<bool, Refused>) -> Result<bool, Refused> {
        *touched += 1;
        if depth > MAX_DEPTH || *touched > MAX_PAGES_TOUCHED {
            return Err(Refused("tree"));
        }
        let page = self.page(page_no)?;
        let h = if page_no == 1 { 100 } else { 0 };
        let kind = *page.get(h).ok_or(Refused("page"))?;
        let count = be16(&page, h + 3).ok_or(Refused("page"))?;
        match kind {
            TABLE_INTERIOR => {
                let right = be32(&page, h + 8).ok_or(Refused("page"))?;
                let mut cells: Vec<(u32, i64)> = Vec::with_capacity(count);
                for i in 0..count {
                    let off = be16(&page, h + 12 + 2 * i).ok_or(Refused("cell"))?;
                    let child = be32(&page, off).ok_or(Refused("cell"))?;
                    let mut at = off + 4;
                    let key = varint(&page, &mut at).ok_or(Refused("cell"))? as i64;
                    cells.push((child, key));
                }
                // the right-most child holds the rowids above the last key; child i holds those above the key before it and up to its own
                let last = cells.last().map_or(i64::MIN, |c| c.1);
                if last == i64::MIN || last.saturating_add(1) < before {
                    if !self.walk(right, before, depth + 1, touched, visit)? {
                        return Ok(false);
                    }
                }
                for i in (0..cells.len()).rev() {
                    let lowest = if i == 0 { i64::MIN } else { cells[i - 1].1.saturating_add(1) };
                    if lowest < before && !self.walk(cells[i].0, before, depth + 1, touched, visit)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            TABLE_LEAF => {
                for i in (0..count).rev() {
                    let off = be16(&page, h + 8 + 2 * i).ok_or(Refused("cell"))?;
                    let row = self.leaf_cell(&page, off)?;
                    if row.rowid < before && !visit(row)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            _ => Err(Refused("page_kind")),
        }
    }

    fn leaf_cell(&self, page: &[u8], off: usize) -> Result<Row, Refused> {
        let mut at = off;
        let total = varint(page, &mut at).ok_or(Refused("cell"))? as usize;
        let rowid = varint(page, &mut at).ok_or(Refused("cell"))? as i64;
        let u = self.usable;
        let max_local = u - 35;
        let (local_len, overflow_at) = if total <= max_local {
            (total, false)
        } else {
            let min_local = ((u - 12) * 32 / 255) - 23;
            let k = min_local + (total - min_local) % (u - 4);
            (if k <= max_local { k } else { min_local }, true)
        };
        let local = page.get(at..at + local_len).ok_or(Refused("cell"))?.to_vec();
        let overflow = if overflow_at { be32(page, at + local_len).ok_or(Refused("cell"))? } else { 0 };
        Ok(Row { rowid, total, local, overflow })
    }

    /// The whole payload of a row, following its overflow pages; `None` when it is longer than `max`.
    pub fn payload(&self, row: &Row, max: usize) -> Result<Option<Vec<u8>>, Refused> {
        if row.total > max {
            return Ok(None);
        }
        let mut out = Vec::with_capacity(row.total);
        out.extend_from_slice(&row.local);
        let mut next = row.overflow;
        let mut hops = 0usize;
        while out.len() < row.total {
            hops += 1;
            if next == 0 || hops > row.total / (self.usable - 4) + 2 {
                return Err(Refused("overflow"));
            }
            let page = self.page(next)?;
            let take = (row.total - out.len()).min(self.usable - 4);
            out.extend_from_slice(page.get(4..4 + take).ok_or(Refused("overflow"))?);
            next = be32(&page, 0).ok_or(Refused("overflow"))?;
        }
        Ok(Some(out))
    }

    /// The version number the program wrote into the header of the file (`PRAGMA user_version`).
    pub fn user_version(&self) -> Result<u32, Refused> {
        be32(&self.page(1)?, 60).ok_or(Refused("header"))
    }

    /// The root page and the `CREATE TABLE` text of a table, from the schema table on page 1.
    pub fn table(&self, name: &str) -> Result<(u32, String), Refused> {
        let mut found: Option<(u32, String)> = None;
        self.rows_before(1, i64::MAX, &mut |row| {
            let data = match self.payload(&row, 64 * 1024)? {
                Some(d) => d,
                None => return Ok(true),
            };
            if let Some(r) = record(&data) {
                if r.text(0) == Some("table") && r.text(1) == Some(name) {
                    if let (Some(root), Some(sql)) = (r.int(3), r.text(4)) {
                        found = Some((u32::try_from(root).map_err(|_| Refused("schema"))?, sql.to_string()));
                        return Ok(false);
                    }
                }
            }
            Ok(true)
        })?;
        found.ok_or(Refused("no_table"))
    }
}

/// A payload as columns; `None` when the header does not make sense.
pub fn record(data: &[u8]) -> Option<Record<'_>> {
    let mut at = 0usize;
    let header = varint(data, &mut at)? as usize;
    if header == 0 || header > data.len() {
        return None;
    }
    let mut serials = Vec::new();
    let mut offsets = Vec::new();
    let mut pos = header;
    while at < header {
        let s = varint(data, &mut at)?;
        serials.push(s);
        offsets.push(pos);
        pos = pos.checked_add(size_of(s)?)?;
        if serials.len() > 2000 {
            return None;
        }
    }
    Some(Record { data, serials, offsets })
}

fn size_of(serial: u64) -> Option<usize> {
    Some(match serial {
        0 | 8 | 9 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 6,
        6 | 7 => 8,
        10 | 11 => return None,
        n if n % 2 == 0 => usize::try_from((n - 12) / 2).ok()?,
        n => usize::try_from((n - 13) / 2).ok()?,
    })
}

impl<'a> Record<'a> {
    #[cfg(test)]
    pub fn columns(&self) -> usize {
        self.serials.len()
    }

    fn span(&self, col: usize) -> Option<&'a [u8]> {
        let (s, o) = (*self.serials.get(col)?, *self.offsets.get(col)?);
        self.data.get(o..o.checked_add(size_of(s)?)?)
    }

    /// An integer column (a value that is not wholly in the data is `None`, so is a column of another kind).
    pub fn int(&self, col: usize) -> Option<i64> {
        let s = *self.serials.get(col)?;
        match s {
            8 => Some(0),
            9 => Some(1),
            1..=6 => {
                let b = self.span(col)?;
                let mut n: i64 = if b[0] & 0x80 != 0 { -1 } else { 0 };
                for x in b {
                    n = (n << 8) | i64::from(*x);
                }
                Some(n)
            }
            _ => None,
        }
    }

    pub fn blob(&self, col: usize) -> Option<&'a [u8]> {
        match self.serials.get(col)? {
            n if *n >= 12 && n % 2 == 0 => self.span(col),
            _ => None,
        }
    }

    pub fn text(&self, col: usize) -> Option<&'a str> {
        match self.serials.get(col)? {
            n if *n >= 13 && n % 2 == 1 => std::str::from_utf8(self.span(col)?).ok(),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn is_null(&self, col: usize) -> bool {
        self.serials.get(col) == Some(&0)
    }
}
