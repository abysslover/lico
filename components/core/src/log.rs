//! The sequenced log of the lines a session showed. It is kept in owner-only `.seg` files of the log folder, or, for a session whose conversation is kept on
//! another computer (`M30-P02`, the owner's answer B of 2026-12-23), in the memory of this process alone: no file of this computer holds a word of it, and the
//! lines are made again from the record there when the conversation is opened.
//!
//! A log in memory is bounded (`MEMORY_MAX`): past it the oldest segments are let go, as a log with a `retain` lets its oldest files go. Readers hold a
//! `LogView`, which reads the same records from either place.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use lico_os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::session::now_secs;

const HEADER: usize = 12; // u32 length + u64 sequence
/// The most bytes of lines a log holds in memory; older segments are let go (the conversation itself is whole in its record).
pub const MEMORY_MAX: usize = 16 * 1024 * 1024;
/// The records of one segment of a log in memory, and its bytes: small, so that what is let go at the bound is little.
const MEMORY_SEGMENT: usize = 256;
const MEMORY_SEGMENT_BYTES: usize = 1024 * 1024;

/// The bytes of the segments of a log in memory, each with its first sequence, oldest first.
type Held = Arc<Mutex<Vec<(i64, Vec<u8>)>>>;

#[derive(Clone)]
pub struct LogView {
    pub dir: PathBuf,
    id: String,
    segments: Vec<(i64, usize)>,
    memory: Option<Held>,
}

pub struct Log {
    view: LogView,
    sizes: Vec<usize>, // bytes of each segment, parallel to view.segments
    segment_records: usize,
    retain: usize,
    writer: Option<File>,
    dirty: bool, // appended since the last sync to disk
    pub(crate) times: crate::stamps::Book, // when each record was written, in a file beside the log folder (`M24-P11a`); of a log in memory, in memory
}

/// What a restart found wrong with a log: bytes of a torn tail set aside, and whole segments set aside.
#[derive(Default)]
pub struct Recovery {
    pub torn_bytes: usize,
    pub segments_set_aside: usize,
}

impl Log {
    pub fn new(dir: &Path, id: &str, retain: usize) -> Log {
        Log {
            view: LogView { dir: dir.to_path_buf(), id: id.to_string(), segments: Vec::new(), memory: None },
            sizes: Vec::new(), segment_records: if retain == 0 { 4096 } else { (retain / 4).clamp(16, 4096) }, retain, // `retain` 0: every record is kept (see `prune`)
            writer: None, dirty: false, times: crate::stamps::Book::new(dir, id),
        }
    }

    /// Open segments on disk; any cut or out-of-order tail is moved aside to owner-only `.damaged` files.
    pub fn recover(dir: &Path, id: &str, retain: usize) -> (Log, i64, Recovery) {
        let mut log = Log::new(dir, id, retain);
        let mut report = Recovery::default();
        let mut files: Vec<(i64, PathBuf)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let rest = name.strip_prefix(id)?.strip_prefix('.')?.strip_suffix(".seg")?;
                Some((rest.parse::<i64>().ok()?, e.path()))
            })
            .collect();
        files.sort();
        let mut next: i64 = 0;
        let mut broken = false;
        for (first, path) in files {
            if broken || (!log.view.segments.is_empty() && first != next) {
                broken = true;
                let _ = std::fs::rename(&path, path.with_extension("seg.damaged"));
                report.segments_set_aside += 1;
                continue;
            }
            let Ok(data) = std::fs::read(&path) else { continue };
            let (mut at, mut count) = (0usize, 0i64);
            while at + HEADER <= data.len() {
                let length = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
                let seq = u64::from_le_bytes(data[at + 4..at + 12].try_into().unwrap()) as i64;
                if seq != first + count || length > 16 * 1024 * 1024 || at + HEADER + length > data.len() {
                    break;
                }
                at += HEADER + length;
                count += 1;
            }
            if at < data.len() {
                broken = true;
                report.torn_bytes += data.len() - at;
                let aside = path.with_extension("seg.damaged");
                if let Ok(mut out) = OpenOptions::new().create(true).append(true).mode(0o600).open(&aside) {
                    let _ = out.write_all(&data[at..]);
                }
                if let Ok(file) = OpenOptions::new().write(true).open(&path) {
                    let _ = file.set_len(at as u64);
                }
            }
            if count == 0 {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            log.view.segments.push((first, count as usize));
            log.sizes.push(at);
            next = first + count;
        }
        log.times.drop_from(next); // runs of records a torn tail took away
        (log, next, report)
    }

    /// Keeps the lines in the memory of this process from now on, and in no file. What the files hold is read into memory first (the newest `MEMORY_MAX`
    /// bytes of it, by whole segments) and every file of the session goes: its segments, what was set aside of a damaged tail, and the file of its times.
    pub fn to_memory(&mut self) {
        if self.view.memory.is_some() {
            return;
        }
        self.writer = None;
        let (mut held, mut kept, mut from) = (Vec::new(), 0usize, self.view.segments.len());
        for (index, (first, _)) in self.view.segments.iter().enumerate().rev() {
            let Ok(data) = std::fs::read(Self::path(&self.view, *first)) else { break };
            if !held.is_empty() && kept + data.len() > MEMORY_MAX {
                break;
            }
            kept += data.len();
            held.push((*first, data));
            from = index;
        }
        held.reverse();
        self.remove_files();
        self.view.segments.drain(..from);
        self.sizes = held.iter().map(|segment: &(i64, Vec<u8>)| segment.1.len()).collect();
        if let Some(first) = self.view.segments.first() {
            self.times.drop_before(first.0);
        }
        self.times.forget_file();
        self.segment_records = MEMORY_SEGMENT;
        self.dirty = false;
        self.view.memory = Some(Arc::new(Mutex::new(held)));
    }

    /// Whether the lines are kept in memory and in no file.
    pub fn in_memory(&self) -> bool {
        self.view.memory.is_some()
    }

    pub fn sync(&mut self) {
        if self.dirty {
            if let Some(writer) = self.writer.as_ref() {
                let _ = writer.sync_data();
            }
            self.dirty = false;
        }
    }

    fn path(view: &LogView, first: i64) -> PathBuf {
        view.dir.join(format!("{}.{:020}.seg", view.id, first))
    }

    pub fn oldest(&self, next_seq: i64) -> i64 {
        self.view.segments.first().map_or(next_seq, |s| s.0)
    }

    pub fn view(&self) -> LogView {
        self.view.clone()
    }

    /// The bytes of this log in files of this computer: none of a log in memory.
    pub fn disk_bytes(&self) -> usize {
        if self.in_memory() { 0 } else { self.sizes.iter().sum() }
    }

    /// When the lines `from..until` were written (see `stamps::answer`).
    pub fn stamps(&self, from: i64, until: i64) -> crate::stamps::Answer {
        crate::stamps::answer(self.times.stamps(), &self.view.segments, &|first| Self::path(&self.view, first), from, until)
    }

    /// Every segment file of this session, and what was set aside from a damaged tail (it is part of the conversation too).
    fn remove_files(&self) {
        for (first, _) in &self.view.segments {
            let _ = std::fs::remove_file(Self::path(&self.view, *first));
        }
        if let Ok(entries) = std::fs::read_dir(&self.view.dir) {
            let prefix = format!("{}.", self.view.id);
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with(&prefix) && name.ends_with(".seg.damaged") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    /// Delete every record of this session.
    pub fn purge(&mut self) {
        self.writer = None;
        self.remove_files();
        if let Some(held) = &self.view.memory {
            held.lock().unwrap().clear();
        }
        self.view.segments.clear();
        self.sizes.clear();
        self.times.purge();
        lico_agy_store::cursor::forget(&self.view.dir, &self.view.id);
    }

    pub fn append(&mut self, seq: i64, data: &[u8], secs: Option<u64>) -> std::io::Result<()> {
        let memory = self.view.memory.clone();
        let heavy = memory.is_some() && self.sizes.last().is_some_and(|bytes| *bytes >= MEMORY_SEGMENT_BYTES);
        let full = heavy || self.view.segments.last().map_or(true, |s| s.1 >= self.segment_records);
        if full || (memory.is_none() && self.writer.is_none()) {
            match &memory {
                Some(held) => held.lock().unwrap().push((seq, Vec::new())),
                None => self.writer = Some(OpenOptions::new().create_new(true).append(true).mode(0o600).open(Self::path(&self.view, seq))?),
            }
            self.view.segments.push((seq, 0)); // bookkeeping only after the file exists
            self.sizes.push(0);
            self.prune();
        }
        let mut record = Vec::with_capacity(HEADER + data.len());
        record.extend_from_slice(&(data.len() as u32).to_le_bytes());
        record.extend_from_slice(&(seq as u64).to_le_bytes());
        record.extend_from_slice(data);
        match &memory {
            Some(held) => {
                if let Some(last) = held.lock().unwrap().last_mut() {
                    last.1.extend_from_slice(&record);
                }
            }
            None => {
                self.writer.as_mut().expect("writer").write_all(&record)?;
                self.dirty = true;
            }
        }
        self.times.note(seq, secs.unwrap_or_else(now_secs));
        if let Some(last) = self.view.segments.last_mut() {
            last.1 += 1;
        }
        if let Some(last) = self.sizes.last_mut() {
            *last += record.len();
        }
        Ok(())
    }

    /// Drop whole oldest segments while the rest still holds the retained count; `retain` 0 (the default of the host, the owner's rule of 2026-11-27: the record is whole) drops
    /// none. A log in memory also drops its oldest segments while it holds more than `MEMORY_MAX` bytes.
    fn prune(&mut self) {
        loop {
            let total: usize = self.view.segments.iter().map(|s| s.1).sum();
            let Some(first) = self.view.segments.first().copied().filter(|_| self.view.segments.len() > 1) else { break };
            let by_count = self.retain != 0 && total - first.1 >= self.retain;
            let by_bytes = self.in_memory() && self.sizes.iter().sum::<usize>() > MEMORY_MAX;
            if !by_count && !by_bytes {
                break;
            }
            match &self.view.memory {
                Some(held) => held.lock().unwrap().retain(|segment| segment.0 != first.0),
                None => {
                    let _ = std::fs::remove_file(Self::path(&self.view, first.0));
                }
            }
            self.view.segments.remove(0);
            self.sizes.remove(0);
            self.times.drop_before(self.view.segments[0].0);
        }
    }
}

/// The bytes of the segment that begins at `first`, from memory: none of a segment that was let go since the view was taken.
fn held_bytes(held: &Held, first: i64) -> Vec<u8> {
    held.lock().unwrap().iter().find(|segment| segment.0 == first).map(|segment| segment.1.clone()).unwrap_or_default()
}

impl LogView {
    /// Records with `from <= seq < until`, at most `limit`, read from the segments.
    pub fn read(&self, from: i64, until: i64, limit: usize) -> std::io::Result<Vec<(i64, Vec<u8>)>> {
        let mut out = Vec::new();
        for (index, (first, _)) in self.segments.iter().enumerate() {
            let next_first = self.segments.get(index + 1).map_or(i64::MAX, |s| s.0);
            if next_first <= from || *first >= until {
                continue; // no line asked for is in it: its file is not opened (it may be gone since the view was taken)
            }
            let data = match &self.memory {
                Some(held) => held_bytes(held, *first),
                None => {
                    let mut data = Vec::new();
                    File::open(Log::path(self, *first))?.read_to_end(&mut data)?;
                    data
                }
            };
            let mut at = 0;
            while at + HEADER <= data.len() {
                let length = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
                let seq = u64::from_le_bytes(data[at + 4..at + 12].try_into().unwrap()) as i64;
                if at + HEADER + length > data.len() {
                    break;
                }
                if seq >= until {
                    return Ok(out);
                }
                if seq >= from {
                    out.push((seq, data[at + HEADER..at + HEADER + length].to_vec()));
                    if out.len() >= limit {
                        return Ok(out);
                    }
                }
                at += HEADER + length;
            }
        }
        Ok(out)
    }

    /// Streams every record of this session one segment at a time, stopping early when `visit` returns `false`.
    pub fn scan_each(&self, mut visit: impl FnMut(i64, &[u8]) -> bool) -> std::io::Result<()> {
        for (first, _) in &self.segments {
            let data = match &self.memory {
                Some(held) => held_bytes(held, *first),
                None => {
                    let Ok(mut file) = File::open(Log::path(self, *first)) else {
                        continue; // let go since the view was taken
                    };
                    let mut data = Vec::new();
                    file.read_to_end(&mut data)?;
                    data
                }
            };
            let mut at = 0;
            while at + HEADER <= data.len() {
                let length = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
                let seq = u64::from_le_bytes(data[at + 4..at + 12].try_into().unwrap()) as i64;
                if at + HEADER + length > data.len() {
                    break;
                }
                if !visit(seq, &data[at + HEADER..at + HEADER + length]) {
                    return Ok(());
                }
                at += HEADER + length;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/components/core/unit/log_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/components/core/unit/log_recover_tests.rs"]
mod recover_tests;
