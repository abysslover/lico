//! How the program gets to another computer, with the stand-in for `ssh` of `ssh_record`'s tests: the other computer is a home of its own here.

use super::*;
use crate::ssh_record::tests::Far;
use crate::testing::{NO_PROGRAMS, OTHER_SYSTEM};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Writes down what each connection was for.
const WATCHED: &str = "case \"$last\" in *LICO_SENT*) echo sent ;; *) echo asked ;; esac >> \"${HOME%/*}/calls\"";

fn hello(far: &Far) -> Result<(bool, String), &'static str> {
    ask(&far.shared, "far", &["hello"], None, 4096, 10)
}

fn calls(far: &Far) -> Vec<String> {
    std::fs::read_to_string(far.dir.join("calls")).unwrap_or_default().lines().map(str::to_string).collect()
}

fn folder(far: &Far) -> PathBuf {
    far.dir.join("home/.local/state/lico/far")
}

/// The names in the folder of the program there.
fn there(far: &Far) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder(far)).map(|all| all.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()).unwrap_or_default();
    names.sort();
    names
}

fn program() -> String {
    format!("{}-{}", name(), std::env::consts::ARCH)
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn it_is_sent_once_open_to_its_owner_only_and_every_question_after_that_is_one_connection() {
    let far = Far::new(&format!("echo 'a word of a login script'\n{WATCHED}"));
    let (ok, said) = hello(&far).unwrap();
    assert!(ok && said.lines().any(|l| l.starts_with("LICO_FAR ")), "{said}");
    assert_eq!((calls(&far), there(&far)), (vec!["asked".to_string(), "sent".into(), "asked".into()], vec![program()]));
    let path = folder(&far).join(program());
    let bytes = PROGRAMS.iter().find(|(kind, _)| *kind == std::env::consts::ARCH).unwrap().1;
    assert!(std::fs::read(&path).unwrap() == bytes);
    assert_eq!((mode(&folder(&far)), mode(&path)), (0o700, 0o700));
    hello(&far).unwrap();
    assert_eq!(calls(&far).len(), 4, "the second question is one connection");
    std::fs::remove_file(&path).unwrap();
    hello(&far).unwrap();
    assert_eq!((calls(&far)[4..].to_vec(), there(&far)), (vec!["asked".to_string(), "sent".into(), "asked".into()], vec![program()]), "one that was taken away is sent again");
}

#[test]
fn the_programs_are_for_the_processors_they_are_named_after_and_need_no_library_there() {
    for (kind, bytes) in PROGRAMS {
        let machine = u16::from_le_bytes([bytes[18], bytes[19]]);
        assert_eq!((&bytes[..4], machine), (&b"\x7fELF"[..], if kind == "x86_64" { 62 } else { 183 }), "{kind}");
        assert!(!bytes.windows(9).any(|w| w == b"/ld-linux" || w == b"/ld-musl-"), "{kind}: no loader is named");
        assert!(bytes.len() < 1_000_000, "{kind}: {} bytes", bytes.len());
        for of_here in [Some(env!("CARGO_MANIFEST_DIR")), option_env!("HOME"), option_env!("CARGO_HOME")].into_iter().flatten().filter(|path| path.len() > 1) {
            assert!(!bytes.windows(of_here.len()).any(|w| w == of_here.as_bytes()), "{kind}: a path of the computer it was made on: {of_here}");
        }
    }
}

#[test]
fn what_is_asked_arrives_as_it_is_whatever_a_shell_would_make_of_it() {
    let far = Far::new("");
    let odd = far.dir.join("it's $(touch made) `x` \"q\" \\ *; exit 3 #");
    std::fs::create_dir_all(odd.join("in it")).unwrap();
    let (_, said) = ask(&far.shared, "far", &["list", odd.to_str().unwrap(), "0"], None, 4096, 10).unwrap();
    let answer: serde_json::Value = serde_json::from_str(said.trim().strip_prefix("LICO_JSON=").unwrap()).unwrap();
    assert_eq!((answer["cwd"].as_str(), answer["items"][0][0].as_str()), (odd.canonicalize().unwrap().to_str(), Some("in it")));
}

#[test]
fn many_questions_at_once_on_a_computer_without_it_are_all_answered_and_it_is_sent_once() {
    let far = Far::new(WATCHED);
    std::thread::scope(|all| {
        let asked: Vec<_> = (0..8).map(|_| all.spawn(|| hello(&far))).collect();
        asked.into_iter().for_each(|one| assert!(one.join().unwrap().unwrap().0));
    });
    assert_eq!((calls(&far).iter().filter(|c| *c == "sent").count(), there(&far)), (1, vec![program()]));
}

#[test]
fn a_transfer_that_is_cut_off_leaves_nothing_and_the_next_question_sends_it_whole() {
    let far = Far::new("case \"$last\" in *LICO_SENT*) [ -e \"$HOME/../cut\" ] || { touch \"$HOME/../cut\"; head -c 1000 | sh -c \"$last\"; exit; } ;; esac");
    assert_eq!(hello(&far), Err("remote_failed"));
    assert_eq!(there(&far), [""; 0]);
    assert!(hello(&far).unwrap().0);
    assert_eq!(there(&far), [program()]);
}

#[test]
fn a_disk_without_room_is_said_so_and_nothing_stays_there() {
    let far = Far::new("mkdir -p \"$HOME/bin\"; printf '#!/bin/sh\\nexit 1\\n' > \"$HOME/bin/cat\"; /bin/chmod 755 \"$HOME/bin/cat\"; export PATH=\"$HOME/bin:$PATH\"");
    assert_eq!(hello(&far), Err("remote_full"));
    assert_eq!(there(&far), [""; 0]);
}

#[test]
fn another_system_gets_nothing_and_a_home_where_no_program_runs_is_not_sent_it_with_every_question() {
    let other = Far::new(&format!("{WATCHED}\n{OTHER_SYSTEM}"));
    assert_eq!((hello(&other), hello(&other)), (Err(UNSUPPORTED), Err(UNSUPPORTED)));
    assert_eq!((calls(&other), other.dir.join("home/.local").exists()), (vec!["asked".to_string(), "asked".into()], false), "nothing was made there");
    let closed = Far::new(&format!("{WATCHED}\n{NO_PROGRAMS}"));
    assert_eq!((hello(&closed), hello(&closed)), (Err(UNSUPPORTED), Err(UNSUPPORTED)));
    assert_eq!((calls(&closed), there(&closed)), (vec!["asked".to_string(), "sent".into(), "asked".into()], vec![]), "it was tried once and taken away");
}

#[test]
fn a_computer_that_is_not_reached_or_silent_is_not_taken_for_one_without_the_program() {
    assert_eq!(hello(&Far::new("exit 255")), Err("ssh_unreachable"));
    let slow = Far::new("sleep 20");
    let began = Instant::now();
    assert_eq!(ask(&slow.shared, "far", &["hello"], None, 4096, 1), Err("ssh_unreachable"));
    assert!(began.elapsed().as_secs() < 8, "{:?}", began.elapsed());
    assert_eq!(ask(&slow.shared, "-oProxyCommand=id", &["hello"], None, 4096, 1), Err("bad_request"));
    let far = Far::new("");
    hello(&far).unwrap();
    assert_eq!(ask(&far.shared, "far", &["no such question"], None, 4096, 5).map(|(ok, _)| ok), Ok(false), "the program is there and does not know it");
}

#[test]
fn a_program_of_another_version_is_taken_away_when_it_is_a_month_old_and_nothing_else_is() {
    let far = Far::new("");
    std::fs::create_dir_all(folder(&far)).unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(32 * 86400);
    for (file, aged) in [("aaaa-x86_64", true), ("bbbb-x86_64", false), (&*format!("{}-riscv64", name()), true)] {
        std::fs::write(folder(&far).join(file), b"x").unwrap();
        if aged {
            std::fs::File::open(folder(&far).join(file)).unwrap().set_modified(old).unwrap();
        }
    }
    let beside = far.dir.join("home/.local/state/lico/kept");
    std::fs::write(&beside, b"x").unwrap();
    std::fs::File::open(&beside).unwrap().set_modified(old).unwrap();
    hello(&far).unwrap();
    let mut left = vec!["bbbb-x86_64".to_string(), format!("{}-riscv64", name()), program()];
    left.sort();
    assert_eq!((there(&far), beside.exists()), (left, true));
}

#[test]
fn a_home_that_is_not_there_is_said_and_never_made() {
    let far = Far::new(WATCHED);
    let home = far.dir.join("home");
    std::fs::remove_dir_all(&home).unwrap();
    assert_eq!(hello(&far), Err("folder_missing"));
    assert_eq!((home.exists(), calls(&far)), (false, vec!["asked".to_string()]), "an empty home would say that nothing was ever kept there");
}
