//! agy's own record of a conversation: the SQLite file `<home>/.gemini/antigravity-cli/conversations/<id>.db`, read by the reader of `M25-P26` (`lico-agy-store`, no SQLite library, read-only).
//! The program writes no version into it, so its layout is the version: `user_version` of the header and the text that made the table of steps must be the measured ones (`versions.rs`),
//! and a step of another format is refused by the reader itself. The words of the person (step type 14) and of the program (15) are read, newest page first, until the bound; a tool's
//! step is never read. The logs under `brain/` are not a source (no version, lines the program cuts).

use std::path::Path;

use super::{versions, Found, Refusal, Said};
use lico_agy_store::{layout, read_page, store_path, Limits, Refused};

/// What one page of the store holds: sayings, bytes of their text, steps looked at.
const PAGE: Limits = Limits { said: 5000, bytes: 1 << 20, rows: 200_000 };
/// The most pages read for one conversation (a page is at least one step further down).
const MAX_PAGES: usize = 100_000;

/// A refusal of the reader of the store, as the one of the adapter.
pub(super) fn refusal(refused: Refused) -> Refusal {
    match refused.0 {
        "being_written" | "changing" => Refusal::Busy,
        "not_a_file" | "open" => Refusal::NotFound,
        "not_private" | "header" | "read" => Refusal::Unreadable,
        what => Refusal::Layout { program: "agy", what },
    }
}

pub(super) fn read(home: &Path, id: &str, cap: usize) -> Result<Found, Refusal> {
    let path = store_path(home, id).ok_or(Refusal::NotFound)?;
    read_with(&path, cap, PAGE)
}

/// The store at `path`, read a page of `page` at a time.
pub(super) fn read_with(path: &Path, cap: usize, page: Limits) -> Result<Found, Refusal> {
    let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    let found = layout(path).map_err(refusal)?;
    if found.user_version != versions::AGY_USER_VERSION {
        return Err(Refusal::Layout { program: "agy", what: "user_version" });
    }
    if found.steps != versions::AGY_STEPS {
        return Err(Refusal::Layout { program: "agy", what: "table of steps" });
    }
    let (mut pages, mut bytes, mut before, mut above) = (Vec::new(), 0usize, None, None::<i64>);
    for _ in 0..MAX_PAGES {
        let got = read_page(path, before, page).map_err(refusal)?;
        bytes += got.said.iter().map(|s| s.text.len()).sum::<usize>();
        pages.push(got.said);
        match got.next_before {
            Some(next) if bytes < cap => before = Some(next),
            Some(next) => {
                above = Some(next);
                break;
            }
            None => break,
        }
    }
    let said = pages.into_iter().rev().flatten().map(|s| Said { user: s.user, text: s.text, at: u64::try_from(s.at).ok().filter(|at| *at > 0) }).collect();
    Ok(Found { program: "agy", id, versions: Vec::new(), folder: None, title: None, said, left_out: above.map_or(0, |n| usize::try_from(n).unwrap_or(0)), skipped: 0 })
}
