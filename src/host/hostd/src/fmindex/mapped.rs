//! A file read through the paging of the system, for the index of a unit of the history (`M25-P28c-4b`).
//!
//! A unit of the history is an index file of some 64 MiB, and a search of one word touches a few hundred pages of it. Read whole, as the small indexes of the files are, twelve units would cost 700 MiB of
//! reading and of memory for every search; mapped, a search touches what it needs and the system keeps the pages that were used lately. The map is read-only and private, of a file that is never written
//! after it is made (a unit is written once and replaced by a rename, never changed in place, and a file that is replaced stays whole under its old name for whoever has it open), so no page of it can
//! change or go away under a reader. The C functions are declared here by hand, as the host does everywhere (it has no dependency for them).

use std::fs::File;
use std::os::fd::AsRawFd;

type Result<T> = std::result::Result<T, &'static str>;

extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut u8;
    fn munmap(addr: *mut u8, len: usize) -> i32;
    fn madvise(addr: *mut u8, len: usize, advice: i32) -> i32;
    fn mincore(addr: *mut u8, len: usize, vec: *mut u8) -> i32;
    fn sysconf(name: i32) -> i64;
}

const PROT_READ: i32 = 1;
const MAP_PRIVATE: i32 = 2;
/// `MAP_FAILED` is the address `-1`.
const MAP_FAILED: usize = usize::MAX;
/// The pages are asked for in no order (a search jumps about the file): the system does not read ahead.
const MADV_RANDOM: i32 = 1;
/// The pages are let go of by this process (the file keeps them in the page cache while there is room; the next touch finds them there).
const MADV_DONTNEED: i32 = 4;
/// `sysconf` name of the size of a page.
const SC_PAGESIZE: i32 = 30;

/// A whole file, mapped read-only. It gives its bytes as a slice (`AsRef<[u8]>`) for as long as it lives.
pub struct Mapped {
    ptr: *const u8,
    len: usize,
}

// SAFETY: the map is read-only and private, and a `Mapped` hands out shared slices only; nothing in it changes after it is made, so any thread may read it, and it may be moved to another thread.
unsafe impl Send for Mapped {}
unsafe impl Sync for Mapped {}

impl Mapped {
    /// The file mapped: `unreadable` when its length cannot be told, `empty` for a file with no byte (nothing to map), `map_failed` when the system refuses.
    pub fn open(file: &File) -> Result<Mapped> {
        let len = usize::try_from(file.metadata().map_err(|_| "unreadable")?.len()).map_err(|_| "map_failed")?;
        if len == 0 {
            return Err("empty");
        }
        // SAFETY: a fresh read-only private map of `len` bytes of an open file, at no fixed address; the result is checked before it is used.
        let ptr = unsafe { mmap(std::ptr::null_mut(), len, PROT_READ, MAP_PRIVATE, file.as_raw_fd(), 0) };
        if ptr as usize == MAP_FAILED || ptr.is_null() {
            return Err("map_failed");
        }
        // SAFETY: the range is the map just made; the advice changes how pages are fetched, never what they hold.
        unsafe { madvise(ptr, len, MADV_RANDOM) };
        Ok(Mapped { ptr, len })
    }

    /// Let this process give the pages it touched back (its share of memory falls at once; a page that is touched again is read from the page cache or the disk). Nothing a reader sees changes.
    pub fn release(&self) {
        // SAFETY: the range is this map; the pages of a read-only private map of a file hold nothing but the file, so letting go of them loses nothing.
        unsafe { madvise(self.ptr as *mut u8, self.len, MADV_DONTNEED) };
    }

    /// How many of every thousand pages of this map are in the page cache, that is, would be read from memory and not from the disk when touched; none when the system cannot tell.
    pub fn resident_permille(&self) -> Option<u32> {
        // SAFETY: a plain query of the system for the size of a page.
        let page = usize::try_from(unsafe { sysconf(SC_PAGESIZE) }).ok().filter(|page| *page > 0)?;
        let pages = self.len.div_ceil(page);
        let mut said = vec![0u8; pages];
        // SAFETY: the range is this map, which starts on a page; `said` has the one byte for each page of it that the call writes, and nothing is read or changed in the map.
        if unsafe { mincore(self.ptr as *mut u8, self.len, said.as_mut_ptr()) } != 0 {
            return None;
        }
        let there = said.iter().filter(|byte| **byte & 1 == 1).count();
        u32::try_from(there * 1000 / pages).ok()
    }
}

impl AsRef<[u8]> for Mapped {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: `ptr` and `len` are the map made by `open`, which lives until `drop`; it is read-only and the file under it is never written (see the head of this file).
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: the map made by `open`, unmapped once; no slice of it can outlive `self`.
        unsafe { munmap(self.ptr as *mut u8, self.len) };
    }
}
