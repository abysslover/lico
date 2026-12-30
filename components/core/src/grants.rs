//! The yes of the person for a `capture` or a `clipboard_read` (plan M02-P04, S07a; D5): a GRANT, kept in the memory of the asking session.
//!
//! The yes does not capture and does not read: the result of those two is the person's data going to the agent, as the answer of a tool call, which a
//! notice cannot carry. So the yes only stores `(tool, target, expires)`, and the agent's NEXT call with the same canonical target takes it. A grant is
//! single use, lives `VALID_SECS`, at most `MAX_GRANTS` are held for a session (the oldest goes), and it is dropped with the session (it is a field of
//! `Pending`, which `drop_requests` replaces) and by a restart of the host (nothing is written to disk). The clock is a parameter, so a test can age one.

/// How long a grant can be taken after the yes, in seconds.
pub const VALID_SECS: u64 = 600;
/// How many grants one session holds at once.
pub const MAX_GRANTS: usize = 4;

#[derive(Debug)]
pub(crate) struct Grant {
    pub tool: &'static str,
    pub target: String,
    pub expires: u64,
}

#[derive(Debug, Default)]
pub struct Grants {
    pub(crate) list: Vec<Grant>,
}

impl Grants {
    /// Store a yes made at `now`. The same tool and target again is one grant (a yes is one use, never two); the oldest goes when there are `MAX_GRANTS`.
    pub fn give(&mut self, tool: &'static str, target: &str, now: u64) {
        self.list.retain(|g| g.expires > now && !(g.tool == tool && g.target == target));
        if self.list.len() >= MAX_GRANTS {
            self.list.remove(0);
        }
        self.list.push(Grant { tool, target: target.to_string(), expires: now + VALID_SECS });
    }

    /// Whether a live grant for exactly this tool and target is held (nothing is used).
    pub fn has(&self, tool: &str, target: &str, now: u64) -> bool {
        self.list.iter().any(|g| g.tool == tool && g.target == target && g.expires > now)
    }

    /// Use the grant for exactly this tool and target: true once, then false. The ones that have run out go with it.
    pub fn take(&mut self, tool: &str, target: &str, now: u64) -> bool {
        self.list.retain(|g| g.expires > now);
        match self.list.iter().position(|g| g.tool == tool && g.target == target) {
            Some(at) => {
                self.list.remove(at);
                true
            }
            None => false,
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn len(&self) -> usize {
        self.list.len()
    }
}

#[cfg(test)]
#[path = "../../../tests/components/core/unit/grants__tests.rs"]
mod tests;
