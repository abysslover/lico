//! The record kept on another computer, with a stand-in for `ssh` that runs the far end here, in a home of its own.

use super::*;
use crate::ssh_remote::tests::test_shared;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

const TOP: u64 = 4096;
const QUICK: Timing = Timing { start_secs: 5, answer_secs: 5, word_secs: 20, quiet_secs: 75 };

pub(crate) struct Far {
    pub(crate) dir: PathBuf,
    pub(crate) shared: Arc<Shared>,
}

impl Far {
    /// `first`: what the other computer does before it runs the command.
    pub(crate) fn new(first: &str) -> Far {
        let dir = std::env::temp_dir().join(format!("lico_ssh_record_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let ssh = dir.join("ssh.sh");
        crate::testing::stand_in(&ssh, &format!("#!/bin/sh\nfor last; do :; done\nexport HOME={}\nunset XDG_STATE_HOME\n{first}\nexec sh -c \"$last\"\n", dir.join("home").display()));
        let shared = test_shared(&dir.join("state"), ssh);
        Far { dir, shared }
    }

    pub(crate) fn folder(&self) -> PathBuf {
        self.dir.join("home/.local/state/lico/kept/local")
    }

    pub(crate) fn record(&self, name: &str) -> PathBuf {
        self.folder().join(format!("{name}.jsonl"))
    }

    pub(crate) fn hold(&self, name: &str) -> Result<Found, &'static str> {
        hold_within(&self.shared, "far", "local", name, TOP, QUICK)
    }

    /// The folder as an earlier session left it, with a record of the given mode.
    pub(crate) fn with_record(&self, name: &str, bytes: &[u8], mode: u32) {
        std::fs::create_dir_all(self.folder()).unwrap();
        for dir in [self.folder(), self.folder().parent().unwrap().to_path_buf()] {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        std::fs::write(self.record(name), bytes).unwrap();
        std::fs::set_permissions(self.record(name), std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

impl Drop for Far {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn refused(found: Result<Found, &'static str>) -> &'static str {
    found.map(|_| ()).unwrap_err()
}

fn sha256_here(path: &std::path::Path) -> String {
    let said = Command::new("python3").args(["-I", "-c", "import hashlib,sys;print(hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())"]).arg(path).output().unwrap();
    String::from_utf8(said.stdout).unwrap().trim().to_string()
}

#[test]
fn a_record_is_made_in_a_folder_of_its_owner_only_and_what_is_added_is_there_when_it_is_opened_again() {
    let far = Far::new("");
    let Found { mut held, bytes, created } = far.hold("s0123456789abcdef").unwrap();
    assert!(created && bytes.is_empty());
    let mode = |p: PathBuf| std::fs::metadata(p).unwrap().mode() & 0o777;
    assert_eq!((mode(far.folder()), mode(far.record("s0123456789abcdef"))), (0o700, 0o600));
    let first = "{\"v\":1,\"t\":\"user\",\"text\":\"\u{c548}\u{b155} $(id) 'x'\"}\n";
    held.add(first.as_bytes()).unwrap();
    assert_eq!(std::fs::read(far.record("s0123456789abcdef")).unwrap(), first.as_bytes(), "on the disk there when the answer came");
    held.add(b"half a li").unwrap();
    assert_eq!(held.sha256().unwrap(), sha256_here(&far.record("s0123456789abcdef")));
    held.cut(first.len() as u64).unwrap();
    assert_eq!(held.cut(first.len() as u64 + 1).unwrap_err(), "ssh_unreachable", "a length past the end is no request the far end knows: it leaves");
    drop(held);
    let Found { mut held, bytes, created } = far.hold("s0123456789abcdef").unwrap();
    assert!(!created && bytes == first.as_bytes());
    let all: Vec<u8> = (0..TOP as usize - first.len()).map(|n| b'a' + (n % 26) as u8).collect();
    held.add(&all).unwrap();
    assert_eq!(held.add(b"x").unwrap_err(), "record_full");
    held.add(b"").unwrap();
    assert_eq!(std::fs::metadata(far.record("s0123456789abcdef")).unwrap().len(), TOP, "a refused byte is not written, and the record is still held");
}

#[test]
fn a_second_holder_is_refused_until_the_first_lets_go_and_a_removal_waits_for_it() {
    let far = Far::new("");
    let first = far.hold("one").unwrap();
    assert_eq!(refused(far.hold("one")), "record_held");
    assert_eq!(remove(&far.shared, "far", "local", "one", 0).unwrap_err(), "record_held");
    let began = Instant::now();
    assert_eq!(remove(&far.shared, "far", "local", "one", 1).unwrap_err(), "record_held");
    assert!(began.elapsed().as_millis() >= 900 && far.record("one").exists(), "the removal waited its second and removed nothing: {:?}", began.elapsed());
    let other = far.hold("two").unwrap();
    drop(first);
    let again = far.hold("one").unwrap();
    assert!(!again.created);
    // a removal that began while the record was held goes on the moment the holder lets go, long before its wait is over
    let (shared, began) = (far.shared.clone(), Instant::now());
    let removal = std::thread::spawn(move || remove(&shared, "far", "local", "one", 60));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(far.record("one").exists(), "it is not removed under its holder");
    drop((again, other));
    removal.join().unwrap().unwrap();
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
    assert!(!far.record("one").exists() && far.record("two").exists());
    remove(&far.shared, "far", "local", "one", 0).unwrap();
    remove(&Far::new("").shared, "far", "local", "never", 0).unwrap();
    assert!(far.hold("one").unwrap().created, "a record that was removed is a new one the next time");
}

#[test]
fn a_link_a_record_open_to_others_a_shared_folder_and_a_record_over_the_limit_are_refused_as_they_are() {
    let far = Far::new("");
    far.with_record("loose", b"x\n", 0o644);
    far.with_record("fine", b"x\n", 0o600);
    far.with_record("big", &vec![b'x'; TOP as usize + 1], 0o600);
    std::os::unix::fs::symlink(far.record("fine"), far.record("link")).unwrap();
    std::fs::hard_link(far.record("fine"), far.record("twin")).unwrap();
    for (name, word) in [("loose", "record_refused"), ("link", "record_refused"), ("twin", "record_refused"), ("fine", "record_refused"), ("big", "record_full")] {
        assert_eq!(refused(far.hold(name)), word, "{name}");
    }
    assert_eq!(remove(&far.shared, "far", "local", "link", 0).unwrap_err(), "record_refused");
    std::fs::remove_file(far.record("twin")).unwrap();
    assert_eq!(far.hold("fine").unwrap().bytes, b"x\n");
    std::fs::set_permissions(far.folder(), std::fs::Permissions::from_mode(0o750)).unwrap();
    assert_eq!(refused(far.hold("fine")), "record_refused");
    assert_eq!(std::fs::metadata(far.folder()).unwrap().mode() & 0o777, 0o750, "nothing is repaired without a word");
    assert_eq!(std::fs::read(far.record("loose")).unwrap(), b"x\n");
}

#[test]
fn a_name_that_is_a_path_is_refused_before_anything_is_asked() {
    let far = Far::new("touch \"$HOME/asked\"");
    for name in ["", ".", "..", "../x", "a/b", "a b", "-x", "S0", "a\nb", &"n".repeat(65)] {
        assert_eq!(refused(hold(&far.shared, "far", "local", name, TOP)), "bad_request", "{name:?}");
        assert_eq!(refused(hold(&far.shared, "far", name, "s0", TOP)), "bad_request", "{name:?}");
        assert_eq!(remove(&far.shared, "far", "local", name, 0).unwrap_err(), "bad_request", "{name:?}");
    }
    assert!(valid_record_name("s0123456789abcdef") && valid_record_name("local"));
    assert!(!far.dir.join("home/asked").exists());
}

#[test]
fn a_computer_that_does_not_answer_has_no_python_or_goes_silent_is_said_so_within_the_time_given() {
    assert_eq!(refused(Far::new("exit 255").hold("a")), "ssh_unreachable");
    assert_eq!(refused(Far::new("exit 3").hold("a")), "remote_failed");
    let bare = Far::new("mkdir -p \"$HOME/bin\"; ln -sf /bin/sh \"$HOME/bin/sh\"; PATH=\"$HOME/bin\"");
    assert_eq!(refused(bare.hold("a")), "remote_python_missing");
    assert_eq!(remove(&bare.shared, "far", "local", "a", 0).unwrap_err(), "remote_python_missing");
    let slow = Far::new("sleep 20");
    let began = Instant::now();
    assert_eq!(refused(hold_within(&slow.shared, "far", "local", "a", TOP, Timing { start_secs: 1, ..QUICK })), "ssh_unreachable");
    assert!(began.elapsed().as_secs() < 8, "{:?}", began.elapsed());
    let far = Far::new("echo 'a word of a login script'; echo another");
    let mut held = hold_within(&far.shared, "far", "local", "a", TOP, Timing { answer_secs: 1, ..QUICK }).unwrap().held;
    // (this add failed twice in some 300 runs of all the tests of the crate, and never alone: the time tells an answer that did not come from a far end that ended)
    let began = Instant::now();
    held.add(b"kept\n").unwrap_or_else(|code| panic!("the first add: {code} after {:?}", began.elapsed()));
    unsafe {
        kill(-(held.child.id() as i32), 19); // the far end stops in its tracks, as behind a network that went away
    }
    let began = Instant::now();
    assert_eq!(held.add(b"lost\n").unwrap_err(), "ssh_unreachable");
    assert_eq!(held.add(b"after\n").unwrap_err(), "ssh_unreachable", "the connection is over");
    assert!(began.elapsed().as_secs() < 6, "{:?}", began.elapsed());
    drop(held);
    assert_eq!(far.hold("a").unwrap().bytes, b"kept\n", "and the lock is free again");
}

#[test]
fn a_far_end_that_hears_nothing_lets_go_of_the_lock_and_one_that_hears_the_word_keeps_it() {
    let far = Far::new("");
    let quiet = Timing { word_secs: 100, quiet_secs: 1, ..QUICK };
    let mut silent = hold_within(&far.shared, "far", "local", "a", TOP, quiet).unwrap().held;
    let began = Instant::now();
    while refused_or_free(&far, "a") && began.elapsed().as_secs() < 10 {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(began.elapsed().as_secs() < 10, "the far end never let go");
    assert_eq!(silent.add(b"x").unwrap_err(), "ssh_unreachable");
    let spoken = Timing { word_secs: 1, quiet_secs: 3, ..QUICK };
    let mut kept = hold_within(&far.shared, "far", "local", "b", TOP, spoken).unwrap().held;
    std::thread::sleep(Duration::from_millis(4500));
    assert_eq!(refused(far.hold("b")), "record_held");
    kept.add(b"still here\n").unwrap();
}

/// True while the record is held by somebody.
fn refused_or_free(far: &Far, name: &str) -> bool {
    matches!(far.hold(name).map(|_| ()), Err("record_held"))
}

#[test]
fn a_record_asked_for_by_its_name_is_held_only_when_it_is_there_and_nothing_is_made_for_one_that_is_not() {
    let far = Far::new("");
    assert_eq!(refused(hold_existing(&far.shared, "far", "local", "gone", TOP)), "record_not_found");
    assert!(!far.folder().exists(), "not even the folder is made for a record that is not there");
    far.with_record("kept", b"x\n", 0o600);
    assert_eq!(refused(hold_existing(&far.shared, "far", "local", "gone", TOP)), "record_not_found");
    assert_eq!(std::fs::read_dir(far.folder()).unwrap().count(), 1, "nothing was made beside the record that is there");
    let Found { mut held, bytes, created } = hold_existing(&far.shared, "far", "local", "kept", TOP).unwrap();
    assert_eq!((bytes.as_slice(), created), (&b"x\n"[..], false));
    held.add(b"y\n").unwrap();
    assert_eq!(refused(hold_existing(&far.shared, "far", "local", "kept", TOP)), "record_held", "held as any other holder holds it");
    drop(held);
    assert_eq!(std::fs::read(far.record("kept")).unwrap(), b"x\ny\n");
    far.with_record("open", b"x\n", 0o644);
    assert_eq!(refused(hold_existing(&far.shared, "far", "local", "open", TOP)), "record_refused");
}

#[test]
fn a_look_reads_the_record_while_another_holds_it_holds_nothing_itself_and_makes_nothing() {
    let far = Far::new("");
    let look = |name: &str| look(&far.shared, "far", "local", name, TOP);
    // nothing is there: no folder is made for a look
    assert_eq!(look("s0123456789abcdef"), Err("record_not_found"));
    assert!(!far.dir.join("home/.local/state/lico").exists(), "a look makes nothing there");
    let Found { mut held, .. } = far.hold("s0123456789abcdef").unwrap();
    let first = "{\"v\":1,\"t\":\"user\",\"text\":\"what was said\"}\n";
    held.add(first.as_bytes()).unwrap();
    // while its holder has it: the look reads it, the holder writes on, and a second holder is still refused by the first, not by the look
    assert_eq!(look("s0123456789abcdef").as_deref(), Ok(first.as_bytes()));
    held.add(b"{\"v\":1,\"t\":\"assistant\",\"text\":\"an answer\"}\n").unwrap();
    assert_eq!(look("s0123456789abcdef").map(|bytes| bytes.len()), Ok(first.len() + 43));
    assert_eq!(refused(far.hold("s0123456789abcdef")), "record_held");
    let before = std::fs::read(far.record("s0123456789abcdef")).unwrap();
    drop(held);
    // nobody holds it: a look right before does not keep the next holder out, not for a moment
    let end = Instant::now() + Duration::from_secs(10);
    while refused_or_free(&far, "s0123456789abcdef") {
        assert!(Instant::now() < end, "the holder that let go still holds the record");
        std::thread::sleep(Duration::from_millis(20));
    }
    for _ in 0..5 {
        assert_eq!(look("s0123456789abcdef").as_deref(), Ok(before.as_slice()));
        far.hold("s0123456789abcdef").map(|_| ()).expect("a look left the record held");
        while refused_or_free(&far, "s0123456789abcdef") {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    assert_eq!(std::fs::read(far.record("s0123456789abcdef")).unwrap(), before, "and it changed nothing");
    // what a holder is refused, a look is refused too: a record open to others, one over the limit, a name that is a path
    far.with_record("sopen", b"{}\n", 0o644);
    far.with_record("sbig", &vec![b'x'; TOP as usize + 1], 0o600);
    assert_eq!((look("sopen"), look("sbig"), look("../sopen")), (Err("record_refused"), Err("record_full"), Err("bad_request")));
    std::os::unix::fs::symlink(far.record("s0123456789abcdef"), far.record("slink")).unwrap();
    assert_eq!(look("slink"), Err("record_refused"));
}

#[test]
fn a_record_is_said_to_be_held_only_while_another_holds_it_and_asking_changes_nothing_and_keeps_nobody_out() {
    const NAME: &str = "s0123456789abcdef";
    let far = Far::new("");
    let asked = |name: &str| held(&far.shared, "far", "local", name, 0, 5);
    // nothing is there: no folder is made for the question
    assert_eq!(asked(NAME), Err("record_not_found"));
    assert!(!far.dir.join("home/.local/state/lico").exists(), "the question makes nothing there");
    let Found { held: mut holder, .. } = far.hold(NAME).unwrap();
    holder.add(b"{\"v\":1,\"t\":\"user\",\"text\":\"what was said\"}\n").unwrap();
    assert_eq!(asked(NAME), Ok(true), "a session of another computer has it open");
    let began = Instant::now();
    assert_eq!(held(&far.shared, "far", "local", NAME, 1, 5), Ok(true));
    assert!(began.elapsed().as_millis() >= 900, "a holder is waited for, for the second that was given: {:?}", began.elapsed());
    holder.add(b"{\"v\":1,\"t\":\"assistant\",\"text\":\"an answer\"}\n").unwrap(); // the holder writes on: the question took nothing from it
    let before = std::fs::read(far.record(NAME)).unwrap();
    assert_eq!(before.iter().filter(|b| **b == b'\n').count(), 2);
    let (shared, began) = (far.shared.clone(), Instant::now());
    let waiting = std::thread::spawn(move || held(&shared, "far", "local", NAME, 60, 70));
    std::thread::sleep(Duration::from_millis(300));
    drop(holder);
    assert_eq!(waiting.join().unwrap(), Ok(false), "the wait ends the moment the holder lets go");
    assert!(began.elapsed().as_secs() < 30, "{:?}", began.elapsed());
    let end = Instant::now() + Duration::from_secs(10);
    let wait_until_free = || {
        while asked(NAME) == Ok(true) {
            assert!(Instant::now() < end, "the holder that let go still holds the record");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait_until_free();
    // nobody holds it: the question right before does not keep the next holder out, not for a moment (it let go before its answer came)
    for _ in 0..5 {
        assert_eq!(asked(NAME), Ok(false));
        far.hold(NAME).map(|_| ()).expect("the question left the record held");
        wait_until_free();
    }
    assert_eq!(std::fs::read(far.record(NAME)).unwrap(), before, "and it changed nothing");
    // what a holder is refused, the question is refused too; a name that is a path is refused before anything is asked
    far.with_record("sopen", b"{}\n", 0o644);
    std::os::unix::fs::symlink(far.record(NAME), far.record("slink")).unwrap();
    assert_eq!((asked("sopen"), asked("slink"), asked("../sopen")), (Err("record_refused"), Err("record_refused"), Err("bad_request")));
    // a computer that does not answer is said so within the time given, and one without python3 by its own word
    assert_eq!(held(&Far::new("exit 255").shared, "far", "local", NAME, 0, 5), Err("ssh_unreachable"));
    let bare = Far::new("mkdir -p \"$HOME/bin\"; ln -sf /bin/sh \"$HOME/bin/sh\"; PATH=\"$HOME/bin\"");
    assert_eq!(held(&bare.shared, "far", "local", NAME, 0, 5), Err("remote_python_missing"));
    let slow = Far::new("sleep 20");
    let began = Instant::now();
    assert_eq!(held(&slow.shared, "far", "local", NAME, 0, 1), Err("ssh_unreachable"));
    assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
}
