//! Where the copies are, for a reader beside this component (M33-P52): the search of what was said reads the copy of a conversation whose own record is gone.

use std::path::{Path, PathBuf};

/// The copy of the folder one program keeps its conversations in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub program: &'static str,
    /// The account of Lico it was kept for, or another home of the program. None: the person's own.
    pub account: Option<String>,
    /// It is arranged as the folder of the program is.
    pub at: PathBuf,
}

/// The copies in the archive the person set, those of the programs' own homes first. None are there when no archive is set.
pub fn copies() -> Vec<Copy> {
    crate::config_file().and_then(|file| crate::read_settings(&file).dir).map_or(Vec::new(), |dir| copies_in(&dir))
}

pub(crate) fn copies_in(dir: &Path) -> Vec<Copy> {
    let of = |program: &'static str| {
        crate::sources::subfolders(&dir.join(program)).into_iter().map(move |(label, at)| Copy { program, account: (label != "main").then(|| label.strip_prefix("acct-").unwrap_or(&label).to_string()), at })
    };
    let mut copies: Vec<Copy> = ["claude", "codex", "agy"].into_iter().flat_map(of).collect();
    copies.sort_by_key(|copy| copy.account.is_some());
    copies
}
