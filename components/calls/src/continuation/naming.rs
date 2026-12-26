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
mod tests {
    use super::*;

    fn known(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter().map(|(f, n)| (f.to_string(), n.to_string())).collect()
    }

    #[test]
    fn the_name_is_the_project_of_the_folder_and_no_word_of_ours() {
        for (folder, name) in [
            ("/w/a/17_lico", "Lico"),
            ("/w/a/03_word_list", "WordList"),
            ("/w/a/SEG_ocular_segmentation", "SEG"),
            ("/w/a/TRI-UI_web_app", "TRI-UI"),
            ("/w/a/notes", "Notes"),
            ("/w/a/2026", "2026"),
            ("/w/a/A_b", "AB"),
        ] {
            assert_eq!(session_name(folder, &[], &[]).as_deref(), Some(name), "{folder}");
        }
        assert_eq!(session_name("/", &[], &[]), None);
        assert_eq!(session_name(&format!("/w/{}", "x".repeat(61)), &[], &[]), None, "a name the host would refuse is no name");
    }

    #[test]
    fn what_the_person_writes_round_their_projects_is_learnt() {
        let all = known(&[
            ("/w/m/p1/01_avatar", "Pri-Avatar-Critique"),
            ("/w/m/p1/01_avatar", "Pri-Avatar-Helper"),
            ("/w/m/p1/02_director", "Pri-Director-Critique"),
            ("/x/y/z/SEG_eye", "SEG-Critique"),
            ("/x/y/z/web", "TRI-UI-Critique"),
        ]);
        assert_eq!(session_name("/w/m/p0/17_lico", &all, &[]).as_deref(), Some("Pri-Lico-Critique"), "another phase of the same group");
        assert_eq!(session_name("/x/y/z/CVE_vision", &all, &[]).as_deref(), Some("CVE-Critique"), "what stands in front belongs to the group");
        assert_eq!(session_name("/x/y/z/web", &all, &[]).as_deref(), Some("TRI-UI-Critique"), "the name the project goes by wins over its folder");
        let other = known(&[("/h/one", "One review"), ("/h/two", "Two review"), ("/h/two", "Two")]);
        assert_eq!(session_name("/h/three", &other, &[]).as_deref(), Some("Three review"), "any word, not one that is known here");
    }

    #[test]
    fn a_name_given_once_is_no_habit() {
        let once = known(&[("/w/a/avatar", "Avatar-Critique"), ("/w/a/avatar", "old-Avatar"), ("/w/a/web", "Web-fix-the-login"), ("/w/a/list", "List-2"), ("/w/a/more", "More-2")]);
        assert_eq!(session_name("/w/a/lico", &once, &[]).as_deref(), Some("Lico"));
        let plain = known(&[("/w/a/avatar", "Avatar"), ("/w/a/web", "Web"), ("/w/a/list", "List"), ("/w/a/avatar", "Avatar-Test"), ("/w/a/web", "Web-Test")]);
        assert_eq!(session_name("/w/a/lico", &plain, &[]).as_deref(), Some("Lico"), "most of the projects go by their own name");
    }

    #[test]
    fn a_name_that_an_open_session_has_gets_a_number() {
        let taken = ["Lico".to_string(), "Lico-2".to_string()];
        assert_eq!(session_name("/w/a/17_lico", &[], &taken[..1]).as_deref(), Some("Lico-2"));
        assert_eq!(session_name("/w/a/17_lico", &[], &taken).as_deref(), Some("Lico-3"));
    }
}
