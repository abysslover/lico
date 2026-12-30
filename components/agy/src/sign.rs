//! The sure sign that a conversation was made short (M36-P08): a step `CHECKPOINT` that `agy` writes into the transcript of the conversation. The end of the `/compact` prompt is none, it ends the same way when no
//! summary could be made (measured with 1.6.5). Only what was written after the prompt went out is looked at, so that a sign of an earlier time is not taken for this one.

use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// How much of the file is looked at in one go, and the longest step that can be a sign.
const MOST: u64 = 16 << 20;

pub struct Sign {
    path: PathBuf,
    /// Where the part begins that was not looked at yet: always the beginning of a line.
    pub at: u64,
}

/// Whether the transcript can be read here at all.
pub fn readable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) && File::open(path).is_ok()
}

impl Sign {
    /// From now on. None when nothing can be seen here.
    pub fn after(path: &Path) -> Option<Sign> {
        readable(path).then(|| Sign { path: path.to_path_buf(), at: std::fs::metadata(path).map_or(0, |meta| meta.len()) })
    }

    pub fn from(path: &Path, at: u64) -> Sign {
        Sign { path: path.to_path_buf(), at }
    }

    /// Whether the sign was written since the last look.
    pub fn is_there(&mut self) -> bool {
        self.look().unwrap_or(false)
    }

    fn look(&mut self) -> std::io::Result<bool> {
        let mut file = File::open(&self.path)?;
        let long = file.metadata()?.len();
        if long < self.at {
            self.at = long; // (another file: what stands in it is of another time)
        }
        file.seek(SeekFrom::Start(self.at))?;
        let mut new = Vec::new();
        file.take(MOST).read_to_end(&mut new)?;
        let whole = match new.iter().rposition(|byte| *byte == b'\n') {
            Some(end) => end + 1,
            None if new.len() as u64 == MOST => new.len(),
            None => 0, // (the program is still writing it)
        };
        self.at += whole as u64;
        let is_sign = |line: &[u8]| serde_json::from_slice::<Value>(line).is_ok_and(|step| step["type"] == "CHECKPOINT");
        Ok(new[..whole].split(|byte| *byte == b'\n').any(is_sign))
    }
}
