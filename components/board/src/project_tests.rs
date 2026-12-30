//! Tests of the project of a board (M27-P01): which folder is the project, its id, a move, and that nothing is written in the folder.

use crate::testing::scratch;
use super::*;
use lico_os::unix::fs::MetadataExt;

fn listing(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let m = e.metadata().unwrap();
            all.push(format!("{} {} {}", e.path().display(), m.len(), m.mtime_nsec()));
            if m.is_dir() {
                stack.push(e.path());
            }
        }
    }
    all.sort();
    all
}

#[test]
fn a_folder_without_git_is_its_own_project_and_a_folder_with_git_is_found_from_below() {
    let state = scratch();
    let plain = scratch();
    assert_eq!(project::root_of(&plain).unwrap(), lico_os::real_path(&plain).unwrap());
    let repo = scratch();
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join("src/deep/er")).unwrap();
    assert_eq!(project::root_of(&repo.join("src/deep/er")).unwrap(), lico_os::real_path(&repo).unwrap());
    let a = project::for_folder(&state, &repo).unwrap();
    let b = project::for_folder(&state, &repo.join("src/deep")).unwrap();
    assert_eq!(a, b, "two folders of one repository are one project");
    assert!(project::valid_id(&a.id));
}

#[test]
fn a_git_file_as_a_worktree_has_marks_the_root_too() {
    let state = scratch();
    let tree = scratch();
    std::fs::write(tree.join(".git"), "gitdir: elsewhere").unwrap();
    std::fs::create_dir_all(tree.join("sub")).unwrap();
    assert_eq!(project::for_folder(&state, &tree.join("sub")).unwrap().dir, lico_os::real_path(&tree).unwrap().to_string_lossy());
}

#[test]
fn a_folder_that_is_gone_or_is_a_file_has_no_project() {
    let state = scratch();
    let dir = scratch();
    assert_eq!(project::for_folder(&state, &dir.join("missing")).err(), Some(Error::Refused("dir_missing")));
    std::fs::write(dir.join("f"), "x").unwrap();
    assert_eq!(project::for_folder(&state, &dir.join("f")).err(), Some(Error::Refused("not_a_dir")));
    assert!(project::load(&state).unwrap().is_empty());
}

#[test]
fn a_project_is_made_once_and_the_record_is_owner_only() {
    let state = scratch();
    let dir = scratch();
    let first = project::for_folder(&state, &dir).unwrap();
    assert_eq!(project::for_folder(&state, &dir).unwrap(), first);
    assert_eq!(project::load(&state).unwrap(), vec![first.clone()]);
    assert_eq!(state.join("projects.json").metadata().unwrap().mode() & 0o777, 0o600);
    assert_eq!(project::get(&state, &first.id).unwrap(), first);
}

#[test]
fn nothing_is_written_in_the_folder_of_a_project() {
    let state = scratch();
    let dir = scratch();
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    let before = listing(&dir);
    let boards = Boards::new(&state);
    let p = project::for_folder(&state, &dir).unwrap();
    boards.with(&p.id, |b| b.note_put("k", "text", None).map(|_| ())).unwrap();
    assert_eq!(listing(&dir), before);
}

#[test]
fn a_move_keeps_the_id_and_the_board_and_the_folder_it_leaves_is_a_former_folder() {
    let state = scratch();
    let (old, new) = (scratch(), scratch());
    let boards = Boards::new(&state);
    let p = project::for_folder(&state, &old).unwrap();
    boards.with(&p.id, |b| b.note_put("k", "kept", None).map(|_| ())).unwrap();
    let moved = project::move_to(&state, &p.id, &new).unwrap().unwrap();
    assert_eq!((moved.id.as_str(), moved.dir.as_str()), (p.id.as_str(), lico_os::real_path(&new).unwrap().to_str().unwrap()));
    assert_eq!(moved.former, vec![p.dir.clone()]);
    assert_eq!(boards.with(&p.id, |b| b.note_get("k").map(|n| n.text)).unwrap(), "kept");
    assert_eq!(project::for_folder(&state, &new).unwrap().id, p.id);
    assert_eq!(project::for_folder(&state, &old).unwrap().id, p.id, "the old folder still finds its project");
}

#[test]
fn a_move_to_the_folder_it_is_in_changes_nothing_and_a_folder_of_another_project_is_refused() {
    let state = scratch();
    let (a_dir, b_dir) = (scratch(), scratch());
    let a = project::for_folder(&state, &a_dir).unwrap();
    let b = project::for_folder(&state, &b_dir).unwrap();
    let bytes = std::fs::read(state.join("projects.json")).unwrap();
    assert_eq!(project::move_to(&state, &a.id, &a_dir).unwrap(), None);
    assert_eq!(project::move_to(&state, &a.id, &b_dir).err(), Some(Error::Refused("project_exists")));
    assert_eq!(project::move_to(&state, &a.id, &a_dir.join("gone")).err(), Some(Error::Refused("dir_missing")));
    assert_eq!(project::move_to(&state, "000000000000", &a_dir).err(), Some(Error::NotFound));
    assert_eq!(std::fs::read(state.join("projects.json")).unwrap(), bytes);
    assert_eq!(project::get(&state, &b.id).unwrap(), b);
}

#[test]
fn the_former_folders_are_at_most_eight_newest_first_and_none_twice_and_never_the_folder_it_is_in() {
    let state = scratch();
    let first = scratch();
    let p = project::for_folder(&state, &first).unwrap();
    let homes: Vec<PathBuf> = (0..11).map(|_| scratch()).collect();
    for h in &homes {
        project::move_to(&state, &p.id, h).unwrap();
    }
    let now = project::get(&state, &p.id).unwrap();
    assert_eq!(now.former.len(), project::MAX_FORMER);
    assert_eq!(now.former[0], lico_os::real_path(&homes[9]).unwrap().to_string_lossy());
    project::move_to(&state, &p.id, &homes[9]).unwrap();
    let back = project::get(&state, &p.id).unwrap();
    assert!(!back.former.contains(&back.dir) && back.former.iter().collect::<std::collections::HashSet<_>>().len() == back.former.len());
    assert_eq!(back.dir, lico_os::real_path(&homes[9]).unwrap().to_string_lossy());
}

#[test]
fn a_record_that_cannot_be_read_is_an_error_and_is_never_written_over() {
    let state = scratch();
    std::fs::write(state.join("projects.json"), "{ not json").unwrap();
    let dir = scratch();
    assert!(matches!(project::for_folder(&state, &dir).err(), Some(Error::Damaged(_))));
    assert_eq!(std::fs::read(state.join("projects.json")).unwrap(), b"{ not json");
    std::fs::write(state.join("projects.json"), "{\"projects\":[{\"project\":\"zz\",\"dir\":\"x\"}]}").unwrap();
    assert!(matches!(project::load(&state).err(), Some(Error::Damaged(_))));
}

#[test]
fn find_for_dir_does_not_create_projects_and_finds_gone_or_former_dirs() {
    let state = scratch();
    let (old, new, empty) = (scratch(), scratch(), scratch());
    assert_eq!(project::find_for_dir(&state, empty.to_str().unwrap()).unwrap(), None);
    assert!(project::load(&state).unwrap().is_empty(), "read-only lookup never writes projects.json");

    let p = project::for_folder(&state, &old).unwrap();
    assert_eq!(project::find_for_dir(&state, &p.dir).unwrap().as_ref().map(|x| &x.id), Some(&p.id));
    assert_eq!(project::check_move_target(&state, Some(&p.id), new.to_str().unwrap()).unwrap(), true);
    assert_eq!(project::check_move_target(&state, Some(&p.id), &p.dir).unwrap(), false);

    // Works even after the old directory is removed from disk.
    std::fs::remove_dir_all(&old).unwrap();
    assert_eq!(project::find_for_dir(&state, &p.dir).unwrap().as_ref().map(|x| &x.id), Some(&p.id));

    let other = project::for_folder(&state, &new).unwrap();
    assert_eq!(project::check_move_target(&state, Some(&p.id), &other.dir), Err(Error::Refused("project_exists")));
    assert_eq!(project::check_move_target(&state, None, &other.dir), Err(Error::Refused("project_exists")));
    assert_eq!(project::check_move_target(&state, Some("000000000000"), empty.to_str().unwrap()), Err(Error::NotFound));
}
