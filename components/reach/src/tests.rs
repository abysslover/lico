use super::*;

const MOUNTS: &str = "22 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw\n\
    98 22 0:55 / /far rw,nosuid,nodev shared:60 - fuse.sshfs someone@there:/ rw,user_id=1000\n\
    99 22 0:56 / /with\\040space rw - nfs4 there:/x rw\n\
    100 22 8:1 / /disk rw - ext4 /dev/sda1 rw\n\
    101 22 0:57 / /covered rw - cifs //there/x rw\n\
    102 101 8:2 / /covered rw - ext4 /dev/sdb1 rw\n\
    a line of another shape\n";

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

#[test]
fn only_the_mounts_that_wait_for_others_are_listed_and_the_later_of_two_on_one_folder_counts() {
    let mut found = mounts_of(MOUNTS);
    found.sort();
    assert_eq!(found, paths(&["/far", "/with space"]));
    assert!(mounts_of("1 0 0:1 / / rw - nfs4 server:/ rw\n").is_empty(), "the root itself is not asked");
    assert_eq!(unescaped("/a\\134b\\0"), PathBuf::from("/a\\b\\0"), "a backslash that starts no code stays");
}

#[test]
fn a_path_is_followed_to_the_mount_it_enters_and_nothing_on_the_mount_is_touched() {
    let mounts = paths(&["/far"]);
    let link = |at: &Path| {
        assert!(!at.starts_with("/far"), "{at:?} is on the mount");
        match at.to_str().unwrap() {
            "/base/me/there" => Some(PathBuf::from("/far/work")),
            "/base/me/up" => Some(PathBuf::from("../../far")),
            "/ring" => Some(PathBuf::from("ring")),
            _ => None,
        }
    };
    let entered = |path: &str| entered(Path::new(path), &mounts, &link);
    for path in ["/far", "/far/", "/far/work/deep", "/base/me/there", "/base/me/there/deep", "/base/me/up/x", "/base/../far/x"] {
        assert_eq!(entered(path), Some(PathBuf::from("/far")), "{path}");
    }
    for path in ["/", "/base/me", "/farther", "/base/me/far", "/ring/x", "far", ""] {
        assert_eq!(entered(path), None, "{path}");
    }
}

fn program(script: &'static str) -> impl Fn() -> Command {
    move || {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }
}

#[test]
fn a_mount_that_does_not_answer_is_waited_for_once_and_answers_again_when_its_program_is_back() {
    let mount = Path::new("/a mount of a test/silent");
    let started = Instant::now();
    assert!(!asked(mount, Duration::from_millis(100), &program("sleep 1")));
    assert!(started.elapsed() >= Duration::from_millis(100));
    let again = Instant::now();
    assert!(!asked(mount, Duration::from_millis(100), &|| panic!("a second program for a mount whose first is still out")));
    assert!(again.elapsed() < Duration::from_millis(50), "it is known to be silent: nobody waits again");
    assert!(asked(mount, Duration::from_secs(20), &|| panic!("the first is waited for")), "the one that waits longer hears it come back");
    assert!(asked(mount, Duration::ZERO, &|| panic!("the answer is fresh")));
}

#[test]
fn a_mount_that_answers_is_not_asked_again_at_once_and_a_failed_look_is_an_answer() {
    let mount = Path::new("/a mount of a test/quick");
    assert!(asked(mount, Duration::from_secs(20), &program("exit 1")), "a folder that is not there answers too");
    assert!(asked(mount, Duration::ZERO, &|| panic!("the answer is fresh")));
    let lost = Path::new("/a mount of a test/no program");
    assert!(!asked(lost, Duration::from_secs(20), &|| Command::new("/no/such/program")), "nothing was heard");
    assert!(asked(lost, Duration::from_secs(20), &program("exit 0")), "and the next one asks again");
}

#[test]
fn the_program_that_looks_gets_the_path_as_an_argument_and_holds_nothing_of_this_process() {
    let command = looker(Path::new("/x/$(touch y)/-n"));
    let args: Vec<_> = command.get_args().map(|a| a.to_str().unwrap()).collect();
    assert_eq!((args.last().copied(), args.len()), (Some("/x/$(touch y)/-n"), 4));
    assert!(!args[1].contains("touch"));
    assert_eq!(command.get_current_dir(), Some(Path::new("/")));
}
