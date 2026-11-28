//! The write-ahead log beside a store (`M25-P32`). A conversation that a program is writing is not in its file alone: SQLite in WAL mode appends each finished transaction to `<file>-wal` as
//! *frames* (a page of the file each) and folds them into the file later (a checkpoint). To read the conversation as the program sees it, the last committed frame of each page is read in
//! the place of the page of the file. The format is the documented one (the file format of SQLite 3, "WAL"): a header of 32 bytes (a magic that also says in which byte order the checksums
//! are made, the version, the page size, the number of the checkpoint, two salts, and the checksum of those 24 bytes), then frames of a header of 24 bytes (the page, the size of the
//! database in pages after the frame when it ends a transaction and zero when it does not, the two salts, and a running checksum) and a page.
//!
//! A frame counts when its salts are the header's and its checksum follows from the one before; the first frame that does not ends the log (the rest is what an earlier use of the file left,
//! or a write that is not finished). Of the frames that count, only those up to the last one that ends a transaction are read: a transaction that is not finished is not there yet.
//! The reader takes no lock and writes nothing; the caller asks `unchanged` after a read and reads again when the log was started anew under it.

use std::collections::HashMap;
use std::fs::File;
use std::os::unix::fs::FileExt;

use super::sqlite::Refused;

/// The longest log that is read (a log that a checkpoint never folded back grows without bound; a conversation's is a few megabytes).
pub const MAX_WAL: u64 = 64 * 1024 * 1024;

const MAGIC_LITTLE: u32 = 0x377f_0682;
const MAGIC_BIG: u32 = 0x377f_0683;
const VERSION: u32 = 3_007_000;
const HEADER: usize = 32;
const FRAME_HEADER: usize = 24;

pub struct Wal {
    file: File,
    page_size: usize,
    /// For each page, where the bytes of its last committed frame start in the log's file.
    frames: HashMap<u32, u64>,
    /// The size of the database in pages as the last committed transaction left it (0: the log holds no committed transaction).
    pub pages: u32,
    /// How many frames were looked at in this read (not the ones a resume skipped): what a read costs, for the tests.
    #[cfg_attr(not(test), allow(dead_code))]
    pub looked: usize,
    header: [u8; HEADER],
    /// Where the last committed transaction ends in the file and the running checksum there: where a later read goes on from.
    end: u64,
    sum: (u32, u32),
}

/// What a read of the log leaves for the next: the log grows by appending, and a log of tens of megabytes (one that no checkpoint folded back) must not be read again from its start
/// every time it grows by a few frames. It holds only where the last committed transaction ended, so that the frames after it (a write in progress) are looked at again.
#[derive(Clone)]
pub struct Resume {
    header: [u8; HEADER],
    page_size: usize,
    end: u64,
    sum: (u32, u32),
    frames: HashMap<u32, u64>,
    pages: u32,
}

fn word(big: bool, b: &[u8]) -> u32 {
    let bytes: [u8; 4] = b.try_into().unwrap_or([0; 4]);
    if big {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    }
}

/// SQLite's running checksum over `data` (a multiple of eight bytes), from the pair `from`.
pub(super) fn checksum(big: bool, from: (u32, u32), data: &[u8]) -> (u32, u32) {
    let (mut s0, mut s1) = from;
    for pair in data.chunks_exact(8) {
        s0 = s0.wrapping_add(word(big, &pair[..4])).wrapping_add(s1);
        s1 = s1.wrapping_add(word(big, &pair[4..])).wrapping_add(s0);
    }
    (s0, s1)
}

fn be32(b: &[u8]) -> u32 {
    word(true, b)
}

impl Wal {
    /// Reads the log `file` of a database whose pages are `page_size` bytes: `Ok(None)` for a log that holds nothing yet (a program that left cleanly leaves an empty one), a name for a file that is
    /// not a log of this database. The log is read to the frames that count (from where `resume` says when it is the same log); nothing of a page is kept in memory.
    pub fn open(file: File, page_size: usize, resume: Option<Resume>) -> Result<Option<Wal>, Refused> {
        let len = file.metadata().map_err(|_| Refused("wal_read"))?.len();
        if len == 0 {
            return Ok(None);
        }
        if len > MAX_WAL {
            return Err(Refused("wal_large"));
        }
        let mut header = [0u8; HEADER];
        file.read_exact_at(&mut header, 0).map_err(|_| Refused("wal_header"))?;
        let magic = be32(&header[..4]);
        if magic != MAGIC_LITTLE && magic != MAGIC_BIG {
            return Err(Refused("wal_magic"));
        }
        let big = magic == MAGIC_BIG;
        if be32(&header[4..8]) != VERSION {
            return Err(Refused("wal_version"));
        }
        if usize::try_from(be32(&header[8..12])) != Ok(page_size) {
            return Err(Refused("wal_page_size"));
        }
        let start = (be32(&header[24..28]), be32(&header[28..32]));
        if checksum(big, (0, 0), &header[..24]) != start {
            return Err(Refused("wal_checksum"));
        }
        let salts = &header[16..24];
        let frame_len = FRAME_HEADER + page_size;
        let (mut frames, mut pages, mut end, mut committed) = match resume.filter(|r| r.header == header && r.page_size == page_size && r.end <= len) {
            Some(r) => (r.frames, r.pages, r.end, r.sum),
            None => (HashMap::new(), 0, HEADER as u64, start),
        };
        let (mut sum, mut at, mut looked) = (committed, end, 0usize);
        let (mut buf, mut open) = (vec![0u8; frame_len], Vec::<(u32, u64)>::new());
        while at + frame_len as u64 <= len {
            if file.read_exact_at(&mut buf, at).is_err() || &buf[8..16] != salts {
                break; // the end of what this log holds
            }
            looked += 1;
            sum = checksum(big, checksum(big, sum, &buf[..8]), &buf[FRAME_HEADER..]);
            if sum != (be32(&buf[16..20]), be32(&buf[20..24])) {
                break; // a frame that is not finished, or a stale one: the log ends before it
            }
            let (page, commit) = (be32(&buf[..4]), be32(&buf[4..8]));
            if page == 0 {
                return Err(Refused("wal_frame"));
            }
            open.push((page, at + FRAME_HEADER as u64));
            at += frame_len as u64;
            if commit != 0 {
                for (page, offset) in open.drain(..) {
                    frames.insert(page, offset); // the last committed frame of a page wins
                }
                (pages, end, committed) = (commit, at, sum);
            }
        }
        Ok(Some(Wal { file, page_size, frames, pages, looked, header, end, sum: committed }))
    }

    /// What the next read of this log goes on from.
    pub fn resume(&self) -> Resume {
        Resume { header: self.header, page_size: self.page_size, end: self.end, sum: self.sum, frames: self.frames.clone(), pages: self.pages }
    }

    /// How many pages the log holds a committed frame of.
    #[cfg(test)]
    pub fn held(&self) -> usize {
        self.frames.len()
    }

    /// Reads the page `n` into `buf` from its last committed frame; `None` when the log has none (the page is the file's).
    pub fn read_page(&self, n: u32, buf: &mut [u8]) -> Option<Result<(), Refused>> {
        let at = *self.frames.get(&n)?;
        debug_assert_eq!(buf.len(), self.page_size);
        Some(self.file.read_exact_at(buf, at).map_err(|_| Refused("wal_read")))
    }

    /// Whether the log still begins as it did when it was read: a log that was started anew since (a checkpoint folded it back and a program began it again) has other salts, and what was read
    /// from it is not to be trusted.
    pub fn unchanged(&self) -> bool {
        let mut now = [0u8; HEADER];
        self.file.read_exact_at(&mut now, 0).is_ok() && now == self.header
    }
}
