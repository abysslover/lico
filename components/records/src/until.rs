//! A read of a record that ends at a deadline (`M25-P28c-5`): a search of the conversations answers within its call, and a record of a gigabyte read as a stream may take longer than the call has.
//!
//! The deadline is kept for the thread that reads (`until`), and the two readers that read a record line by line (`claude::parse`, `codex::parse`) wrap what they read in `Late`: once the deadline has
//! passed the next read of the stream fails with `TimedOut`, which those readers already take for an unreadable record. Nothing is shared with another thread, and a thread with no deadline reads as
//! it always did. The check is made once for each read of the buffer in front of the parser (64 KiB), not for each line.

use std::cell::Cell;
use std::io::{self, Read};
use std::time::Instant;

thread_local! {
    static UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// While it lives, the records read on this thread stop at `deadline`; when it is dropped the deadline that stood before comes back.
pub struct Until(Option<Instant>);

pub fn until(deadline: Instant) -> Until {
    Until(UNTIL.with(|at| at.replace(Some(deadline))))
}

impl Drop for Until {
    fn drop(&mut self) {
        UNTIL.with(|at| at.set(self.0));
    }
}

/// The deadline now kept for this thread (the tests ask what a read would be bound by).
#[cfg(any(test, feature = "testing"))]
pub(crate) fn current() -> Option<Instant> {
    UNTIL.with(Cell::get)
}

/// A stream that fails with `TimedOut` from the deadline of this thread on (and reads as it is when the thread has none).
pub(super) struct Late<R>(pub(super) R);

impl<R: Read> Read for Late<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if UNTIL.with(Cell::get).is_some_and(|at| Instant::now() >= at) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.0.read(buf)
    }
}
