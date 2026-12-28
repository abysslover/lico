use super::*;
use crate::handoff::{mode_of, Scratch};
use std::os::unix::fs::symlink;

fn project(tag: &str) -> (Scratch, PathBuf) {
    let dir = Scratch::new(tag);
    let folder = dir.0.join("work");
    std::fs::create_dir(&folder).unwrap();
    (dir, folder)
}

#[test]
fn a_file_is_kept_in_the_project_by_month_day_and_number() {
    let (_dir, work) = project("project-keep");
    let first = keep(&work, "20261228", "A_to_B", "message", b"one").unwrap();
    let second = keep(&work, "20261228", "B_to_A", "message", b"two").unwrap();
    let other = keep(&work, "20270102", "A_to_B", "history", b"three").unwrap();
    let place = work.join(".lico/doc/handoffs");
    assert_eq!(first, place.join("202612/20261228/00001_A_to_B/message.md"));
    assert_eq!(second, place.join("202612/20261228/00002_B_to_A/message.md"), "the next number of the day, whatever the title");
    assert_eq!(other, place.join("202701/20270102/00001_A_to_B/history.md"), "a day begins at one");
    assert_eq!([&first, &second, &other].map(|p| std::fs::read(p).unwrap()), [b"one".to_vec(), b"two".to_vec(), b"three".to_vec()]);
    for private in [&place, &place.join("202612"), &place.join("202612/20261228"), &first.parent().unwrap().to_path_buf()] {
        assert_eq!(mode_of(private), 0o700, "{private:?}");
    }
    assert_eq!([mode_of(&first), mode_of(&work.join(".lico")), mode_of(&work.join(".lico/doc"))], [0o600, 0o755, 0o755]);
    std::fs::create_dir(place.join("202612/20261228/00041_by_hand")).unwrap();
    std::fs::create_dir(place.join("202612/20261228/900_not_a_number")).unwrap();
    assert!(keep(&work, "20261228", "x", "message", b"").unwrap().ends_with("00042_x/message.md"), "after the greatest that is there");
}

#[test]
fn files_kept_at_once_have_numbers_of_their_own() {
    let (_dir, work) = project("project-many");
    let made: Vec<_> = (0..12).map(|n| { let work = work.clone(); std::thread::spawn(move || keep(&work, "20261228", &format!("t{n}"), "message", b"x").unwrap()) }).collect();
    let mut numbers: Vec<String> = made.into_iter().map(|t| t.join().unwrap().parent().unwrap().file_name().unwrap().to_string_lossy()[..5].to_string()).collect();
    numbers.sort();
    assert_eq!(numbers, (1..=12).map(|n| format!("{n:05}")).collect::<Vec<_>>());
}

#[test]
fn git_leaves_the_folder_out_and_no_file_of_the_project_is_changed() {
    let (_dir, work) = project("project-git");
    std::fs::write(work.join(".gitignore"), "mine\n").unwrap();
    keep(&work, "20261228", "x", "message", b"x").unwrap();
    let own = work.join(".lico/doc/handoffs/.gitignore");
    assert!(std::fs::read_to_string(&own).unwrap().lines().any(|l| l == "*"));
    assert_eq!(std::fs::read_to_string(work.join(".gitignore")).unwrap(), "mine\n");
    std::fs::write(&own, "changed by the person\n").unwrap();
    keep(&work, "20261228", "x", "message", b"x").unwrap();
    assert_eq!(std::fs::read_to_string(&own).unwrap(), "changed by the person\n", "one that is there is left as it is");
}

#[test]
fn a_link_on_the_way_and_a_name_the_host_did_not_make_are_refused() {
    for link in [".lico", ".lico/doc", ".lico/doc/handoffs", ".lico/doc/handoffs/202612", ".lico/doc/handoffs/202612/20261228"] {
        let (dir, work) = project("project-link");
        let away = dir.0.join("away");
        std::fs::create_dir(&away).unwrap();
        std::fs::create_dir_all(work.join(link).parent().unwrap()).unwrap();
        symlink(&away, work.join(link)).unwrap();
        assert!(keep(&work, "20261228", "x", "message", b"x").is_err(), "{link}");
        assert_eq!(std::fs::read_dir(&away).unwrap().count(), 0, "nothing was written through {link}");
    }
    let (_dir, work) = project("project-names");
    for (date, title, kind) in [("2026122", "x", "m"), ("2026122a", "x", "m"), ("20261228", "", "m"), ("20261228", "a/b", "m"), ("20261228", "a\nb", "m"), ("20261228", "x", "../m"), ("20261228", "x", "")] {
        assert!(keep(&work, date, title, kind, b"x").is_err(), "{date:?} {title:?} {kind:?}");
    }
    assert!(!work.join(".lico").exists(), "and nothing is made for them");
    assert!(keep(&work.join("gone"), "20261228", "x", "message", b"x").is_err() && !work.join("gone").exists(), "a project that is not there is not made");
}

#[test]
fn the_project_is_the_folder_or_the_repository_of_a_worktree_and_never_the_home() {
    assert_eq!(project_of(Some("/work/a"), None), Some("/work/a".into()));
    assert_eq!(project_of(Some("/state/worktrees/s1"), Some("/work/a")), Some("/work/a".into()));
    assert_eq!(project_of(None, None), None);
    for none in ["/", "work", "", "/work/a\nb"] {
        assert_eq!(project_of(Some(none), None), None, "{none:?}");
    }
    let home = std::env::var("HOME").unwrap();
    assert_eq!(project_of(Some(&home), None), None);
    assert_eq!(project_of(Some(&format!("{home}/a")), None), Some(format!("{home}/a").into()));
}

#[test]
fn a_title_names_both_sessions_and_is_the_name_of_one_folder() {
    assert_eq!(title("SEG-Critique", "Pri-Lico-Critique"), "SEG-Critique_to_Pri-Lico-Critique");
    assert_eq!(title("한글 이름", "a/../b"), "한글_이름_to_a_b");
    assert_eq!(title("same", "same"), "same");
    assert_eq!(title("...", " "), "session_to_session");
    let long = title(&"가".repeat(200), &"나".repeat(200));
    assert!(6 + long.len() <= 255 && long.starts_with(&"가".repeat(36)) && !long.contains(&"가".repeat(37)), "{}", long.len());
}

#[test]
fn a_file_that_was_not_delivered_goes_with_its_folder_and_nothing_else_does() {
    let (_dir, work) = project("project-back");
    let kept = keep(&work, "20261228", "a", "message", b"x").unwrap();
    let gone = keep(&work, "20261228", "b", "message", b"x").unwrap();
    take_back(&gone);
    assert!(!gone.parent().unwrap().exists() && kept.exists());
    std::fs::write(kept.with_file_name("mine.txt"), "x").unwrap();
    take_back(&kept);
    assert!(!kept.exists() && kept.with_file_name("mine.txt").exists(), "a folder that holds something else stays");
    let elsewhere = work.join("alone");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("f"), "x").unwrap();
    take_back(&elsewhere.join("f"));
    assert!(elsewhere.is_dir(), "a folder that is not one of a number stays");
}

#[test]
fn a_kept_file_says_its_project() {
    let (_dir, work) = project("project-in");
    let kept = keep(&work, "20261228", "a", "message", b"x").unwrap();
    assert_eq!(project_in(&kept), Some(work.as_path()));
    assert_eq!(project_in(kept.parent().unwrap()), None);
    assert_eq!(project_in(Path::new("/a/b/c/d/e/f/g/h/i.md")), None);
}

#[test]
fn the_receiver_has_a_list_of_what_it_was_given_that_only_its_owner_reads() {
    let dir = Scratch::new("project-given");
    assert!(given(&dir.0).is_empty());
    give(&dir.0, Path::new("/work/한글/one.md")).unwrap();
    give(&dir.0, Path::new("/work/two.md")).unwrap();
    assert_eq!(given(&dir.0), ["/work/한글/one.md", "/work/two.md"]);
    assert_eq!(mode_of(&dir.0.join(GIVEN)), 0o600);
    assert!(give(&dir.0, Path::new("/work/a\n/etc/passwd")).is_err());
    assert_eq!(given(&dir.0).len(), 2);
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1, "no temporary file stays");
    std::fs::write(dir.0.join(GIVEN), (0..MOST_GIVEN).map(|n| format!("/f{n}\n")).collect::<String>()).unwrap();
    give(&dir.0, Path::new("/newest")).unwrap();
    let all = given(&dir.0);
    assert_eq!((all.len(), all[0].as_str(), all[MOST_GIVEN - 1].as_str()), (MOST_GIVEN, "/f1", "/newest"));
    let linked = Scratch::new("project-given-link");
    symlink(dir.0.join(GIVEN), linked.0.join(GIVEN)).unwrap();
    assert!(given(&linked.0).is_empty(), "a list that is a link is none");
    let taken = Scratch::new("project-given-taken");
    std::fs::create_dir_all(taken.0.join(GIVEN).join("x")).unwrap();
    assert!(give(&taken.0, Path::new("/work/one.md")).is_err());
    assert_eq!(std::fs::read_dir(&taken.0).unwrap().count(), 1, "what could not take the place of the list goes again");
}
