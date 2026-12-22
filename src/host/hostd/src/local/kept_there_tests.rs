//! The record kept on another computer, as the host holds it: a stand-in for `ssh` runs the far end here, in a home of its own, so nothing leaves this machine.

use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

struct Far {
    dir: PathBuf,
    shared: Arc<Shared>,
}

impl Far {
    /// `first`: what the other computer does before it runs what it is asked.
    fn new(first: &str) -> Far {
        let dir = std::env::temp_dir().join(format!("lico_kept_there_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let ssh = dir.join("ssh.sh");
        let script = format!("#!/bin/sh\nfor last; do :; done\nexport HOME={}\nunset XDG_STATE_HOME\necho $$ >> {}\n{first}\nexec sh -c \"$last\"\n", dir.join("home").display(), dir.join("pids").display());
        std::fs::write(&ssh, script).unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut cfg = crate::test_shared::config(&dir.join("state"));
        cfg.ssh_bin = ssh;
        std::fs::create_dir_all(cfg.registry_dir.join(KIND)).unwrap();
        Far { dir, shared: Arc::new(crate::test_shared::shared_with(cfg)) }
    }

    /// The record on the other computer.
    fn there(&self, id: &str) -> PathBuf {
        self.dir.join("home/.local/state/lico/kept/local").join(format!("{id}.jsonl"))
    }

    /// The record an earlier Lico kept on this computer.
    fn here(&self, id: &str) -> PathBuf {
        self.shared.cfg.registry_dir.join(KIND).join(format!("{id}.jsonl"))
    }

    fn open(&self, id: &str) -> Result<Opened, &'static str> {
        open(&self.shared, "far", id)
    }

    /// The first process of the last connection: the far end is in its process group.
    fn last_pid(&self) -> i32 {
        std::fs::read_to_string(self.dir.join("pids")).unwrap().lines().last().unwrap().parse().unwrap()
    }
}

impl Drop for Far {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn read(path: PathBuf) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

fn append(path: PathBuf, bytes: &[u8]) {
    use std::io::Write;
    std::fs::OpenOptions::new().append(true).open(path).unwrap().write_all(bytes).unwrap();
}

fn failed(found: Result<Opened, &'static str>) -> &'static str {
    found.map(|_| ()).unwrap_err()
}

/// Waits until `gone` holds, at most 10 seconds.
fn wait(what: &str, gone: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !gone() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_earlier_record_of_this_computer_is_moved_there_compared_and_only_then_removed_here() {
    let far = Far::new("");
    let old = b"{\"t\":\"user\",\"text\":\"one\",\"v\":1}\n{\"t\":\"assistant\",\"text\":\"two\",\"v\":1}\n".repeat(9000); // more than one piece
    assert!(old.len() > 2 * PIECE);
    std::fs::write(far.here("moved"), &old).unwrap();
    let Opened { mut kept, fresh, notes } = far.open("moved").unwrap();
    assert!(!fresh && notes == ["[the record of this conversation was moved to far, where its work is done]"], "{notes:?}");
    assert!(read(far.there("moved")) == old && !far.here("moved").exists());
    let (bytes, created) = kept.load().unwrap();
    assert!(bytes == old && !created, "the conversation goes on with what was moved");
    assert_eq!(std::fs::metadata(far.there("moved")).unwrap().permissions().mode() & 0o777, 0o600);
    drop(kept);

    // a new conversation makes its record there and nothing here
    let Opened { kept, fresh, notes } = far.open("new").unwrap();
    assert!(fresh && notes.is_empty() && far.there("new").exists() && !far.here("new").exists());
    drop(kept);

    // a move that was stopped: a part is there (it is finished), or all of it is there and more (only the removal here was left)
    for (id, there) in [("part", &old[..PIECE + 7]), ("whole", &old[..])] {
        std::fs::write(far.there(id), there).unwrap();
        std::fs::set_permissions(far.there(id), std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::write(far.here(id), &old).unwrap();
        let Opened { kept, fresh, notes } = far.open(id).unwrap();
        assert!(!fresh && read(far.there(id)) == old && !far.here(id).exists(), "{id}");
        assert_eq!(notes.len(), usize::from(id == "part"), "{id}: {notes:?}");
        drop(kept);
    }

    // two records that are not one another's beginning: both stay as they are, and the person is told
    let another = b"{\"t\":\"user\",\"text\":\"another\",\"v\":1}\n";
    std::fs::write(far.here("part"), another).unwrap();
    let Opened { kept, notes, .. } = far.open("part").unwrap();
    assert_eq!(notes, ["[an earlier record of this conversation on this computer is not the one kept on far, and was left as it is]"]);
    assert!(read(far.there("part")) == old && read(far.here("part")) == another);
    drop(kept);

    // something that is not a record file here is left alone
    std::fs::create_dir(far.here("folder")).unwrap();
    let Opened { kept, fresh, notes } = far.open("folder").unwrap();
    assert!(fresh && far.here("folder").is_dir() && notes.len() == 1 && notes[0].contains("cannot be read"), "{notes:?}");
    drop(kept);
}

#[test]
fn a_copy_that_the_other_computer_cannot_write_whole_changes_nothing_here_and_leaves_nothing_there() {
    let far = Far::new("ulimit -f 16"); // a file of 8 KiB at the most
    let old = vec![b'x'; 20_000];
    std::fs::write(far.here("big"), &old).unwrap();
    assert_eq!(failed(far.open("big")), "remote_failed");
    assert!(read(far.here("big")) == old, "the record here is as it was");
    wait("the record that the start made there is not left behind", || !far.there("big").exists());
    // a record that was there before is cut back to what it held, and stays
    let part = &old[..1000];
    std::fs::write(far.there("big"), part).unwrap();
    std::fs::set_permissions(far.there("big"), std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(failed(far.open("big")), "remote_failed");
    assert!(read(far.here("big")) == old && read(far.there("big")) == part);
}

#[test]
fn a_connection_that_ended_is_made_again_and_the_record_is_as_the_conversation_left_it_or_nothing_more_is_written() {
    let far = Far::new("");
    let Opened { mut kept, .. } = far.open("s1").unwrap();
    kept.add(b"one\n").unwrap();
    // the far end dies (a computer that restarted): the next line is written over a new connection, once
    let first = far.last_pid();
    unsafe { kill(-first, 9) }; // the connection is a process group of its own
    kept.add(b"two\n").unwrap();
    assert!(read(far.there("s1")) == b"one\ntwo\n" && far.last_pid() != first);

    // a line whose answer never came is there: it is cut off again before the next one, so it is not written twice
    kept.held = None;
    kept.doubt = Some(b"lost?\n".to_vec());
    append(far.there("s1"), b"lost?\n");
    kept.add(b"three\n").unwrap();
    assert_eq!(read(far.there("s1")), b"one\ntwo\nthree\n");
    // and when it is not there, nothing is cut
    kept.held = None;
    kept.doubt = Some(b"lost?\n".to_vec());
    kept.add(b"four\n").unwrap();
    assert_eq!(read(far.there("s1")), b"one\ntwo\nthree\nfour\n");
    assert!(kept.doubt.is_none());

    // another Lico wrote it while the connection was away: nothing more is written, and its lines are not touched
    kept.held = None;
    append(far.there("s1"), b"theirs\n");
    assert_eq!(kept.add(b"five\n").unwrap_err(), Error::Changed);
    assert_eq!(kept.cut(4).unwrap_err(), Error::Changed);
    assert_eq!(read(far.there("s1")), b"one\ntwo\nthree\nfour\ntheirs\n");

    // the record was removed there meanwhile: the empty one this look made is not left behind
    std::fs::remove_file(far.there("s1")).unwrap();
    assert_eq!(kept.add(b"five\n").unwrap_err(), Error::Changed);
    wait("no new record in its place", || !far.there("s1").exists());
}

#[test]
fn a_record_another_holds_is_said_in_plain_words_and_every_refusal_has_a_word_of_the_protocol() {
    let far = Far::new("");
    let first = far.open("s1").unwrap();
    assert_eq!(failed(far.open("s1")), "record_held");
    drop(first);
    assert!(far.open("s1").is_ok());
    let line = |code| refusal("far", code);
    assert_eq!(line("record_held"), (Some("[the conversation record on far cannot be opened: another Lico has this conversation open, or the connection to it was just lost (try again in a minute)]".into()), "record_held"));
    assert_eq!(line("remote_python_missing"), (Some("[far has no python3, which Lico needs to keep the conversation there]".into()), "remote_python_missing"));
    assert_eq!(line("record_refused").1, "record_unreadable");
    assert_eq!(line("record_full"), (Some("[the conversation record on far cannot be opened: it is full]".into()), "too_large"));
    assert_eq!(line("remote_full").1, "remote_full");
    assert_eq!(line("remote_failed").1, "remote_failed");
    assert_eq!(line("ssh_unreachable"), (None, "ssh_unreachable"));
    for (code, error) in [("record_full", Error::Full), ("record_held", Error::Held), ("record_refused", Error::NotOwnerOnly), ("remote_full", Error::NoRoom), ("ssh_unreachable", Error::Away), ("remote_failed", Error::Away)] {
        assert_eq!(error_of(code), error);
    }
}
