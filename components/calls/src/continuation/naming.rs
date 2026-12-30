//! The name a session gets when it goes on and nobody gave it one (M33-P09): the project of its folder, in the way the person names their other sessions. No word of ours is in it: what stands before
//! and behind the project (`Pri-Lico-Review`) is learnt from the names they gave. Pure: the folder and the names that are known come in.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const MAX_NAME: usize = 60;
/// In how many projects a word must stand beside the project's name to be a habit and not a name given once.
const HABIT: usize = 2;
const JOINTS: [char; 3] = ['-', '_', ' '];

/// The project of a folder: `17_lico` is `Lico`, `03_word_list` is `WordList`, and a code in front (`SEG_ocular_segmentation`, `TRI-UI_web`) is the name itself.
fn project(folder: &str) -> Option<String> {
    let whole = Path::new(folder).file_name()?.to_str()?;
    let named = whole.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(['_', '-']);
    let named = if named.is_empty() { whole } else { named };
    if let Some((code, _)) = named.split_once('_') {
        if code.len() > 1 && code.starts_with(|c: char| c.is_ascii_uppercase()) && code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-') {
            return Some(code.to_string());
        }
    }
    let joined: String = named
        .split(['_', '-', ' ', '.'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut letters = part.chars();
            letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
        })
        .collect();
    Some(joined).filter(|name| !name.is_empty())
}

/// What a name has before and behind its project: `Pri-Lico-Review` is `Pri-` and `-Review`. Behind it one word counts, no number and no sentence (`Lico-2`, `Lico-fix-the-login`).
fn around(folder: &str, name: &str) -> Option<(String, String)> {
    let project = project(folder)?;
    name.match_indices(project.as_str()).find_map(|(at, _)| {
        let (before, after) = (&name[..at], &name[at + project.len()..]);
        let word = after.strip_prefix(JOINTS);
        let one_word = word.is_some_and(|w| !w.is_empty() && !w.contains(JOINTS) && !w.chars().all(|c| c.is_ascii_digit()));
        ((before.is_empty() || before.ends_with(JOINTS)) && (after.is_empty() || one_word)).then(|| (before.to_string(), after.to_string()))
    })
}

/// The part that most projects have, when at least `HABIT` of them have it; of two that are as common the first in the alphabet, so that the answer does not change with the order.
fn habit(parts: impl Iterator<Item = (PathBuf, String)>) -> String {
    let seen: BTreeSet<(String, PathBuf)> = parts.map(|(folder, part)| (part, folder)).collect();
    let count = |part: &str| seen.iter().filter(|(p, _)| p == part).count();
    let mut best = (HABIT - 1, "");
    for (part, _) in &seen {
        if count(part) > best.0 {
            best = (count(part), part);
        }
    }
    best.1.to_string()
}

/// What stands before the project (learnt from the folders of the same group: the same parent or grandparent) and behind it (learnt from all of them).
fn habits(folder: &str, known: &[(String, String)]) -> (String, String) {
    let group = |f: &str| Path::new(f).parent().and_then(Path::parent).map(Path::to_path_buf);
    let here = group(folder);
    let named = || known.iter().filter_map(|(f, name)| around(f, name).map(|parts| (f, parts)));
    let before = habit(named().filter(|(f, _)| here.is_some() && group(f) == here).map(|(f, (before, _))| (PathBuf::from(f), before)));
    (before, habit(named().map(|(f, (_, after))| (PathBuf::from(f), after))))
}

/// The name for a session in `folder`: what the project already goes by in `known` (folder and name of each session), else one made from the folder. `taken` are the names of the sessions that are
/// open: a second one of the same name could not be called by it, so it gets a number.
pub fn session_name(folder: &str, known: &[(String, String)], taken: &[String]) -> Option<String> {
    let (before, after) = habits(folder, known);
    let used = known.iter().filter(|(f, _)| f == folder && !after.is_empty()).find_map(|(_, name)| name.strip_suffix(after.as_str()).filter(|base| !base.is_empty()));
    let first = match used {
        Some(base) => format!("{base}{after}"),
        None => format!("{before}{}{after}", project(folder)?),
    };
    let free = |name: &String| !taken.contains(name);
    let name = if free(&first) { Some(first) } else { (2..100).map(|n| format!("{first}-{n}")).find(free) };
    name.filter(|n| n.chars().count() <= MAX_NAME)
}

#[cfg(test)]
#[path = "../../../../tests/components/calls/unit/continuation/naming__tests.rs"]
mod tests;
