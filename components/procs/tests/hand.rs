//! The contract of the hand-over (M31-P12), in one test because the gate of the pipes is the process's and is shut once: a reader stops between two lines and leaves the next one in the pipe, one
//! that is inside a line reads to its end, a writer stops after the last line it was given, a program that ended is not taken for one at rest, and a child is waited for by its number.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lico_procs::{adopt, carried, carry, children, end_unnamed, note_provider, pipes, reap, Gate, DOORS, LAST, PIPES};

fn soon() -> Instant {
    Instant::now() + Duration::from_secs(10)
}

#[test]
fn the_two_ends_of_a_program_come_to_rest_between_lines_and_nothing_is_lost() {
    let (from_program, mut program) = std::io::pipe().unwrap();
    let (mut program_reads, to_program) = std::io::pipe().unwrap();
    let left = from_program.try_clone().unwrap();
    let (ends, mut input, output) = pipes(OwnedFd::from(to_program), OwnedFd::from(from_program));
    let (ended_read, ended_write) = std::io::pipe().unwrap();
    let (_unused, ended_input) = std::io::pipe().unwrap();
    let (ended, _ended_writer, ended_output) = pipes(OwnedFd::from(ended_input), OwnedFd::from(ended_read));
    drop(ended_write);
    assert_eq!(BufReader::new(ended_output).lines().count(), 0);
    assert!(!ended.read_out(soon()), "a program that ended is not at rest");

    let (heard, hears) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            heard.send(line.unwrap()).unwrap();
        }
    });
    let (give, given) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in given {
            input.line(&line).unwrap();
        }
    });

    program.write_all(b"one\ntw").unwrap();
    assert_eq!(hears.recv_timeout(Duration::from_secs(10)).unwrap(), "one");
    assert!(PIPES.shut() && PIPES.is_shut());
    assert!(!ends.read_out(Instant::now() + Duration::from_millis(200)), "it is inside a line");
    program.write_all(b"o\nthree\n").unwrap();
    assert!(ends.read_out(soon()));
    assert_eq!(hears.recv_timeout(Duration::from_secs(10)).unwrap(), "two", "the line it was in is whole");
    assert!(hears.try_recv().is_err(), "the next line is not taken any more");
    let mut next = [0u8; 6];
    let mut left = left;
    left.read_exact(&mut next).unwrap();
    assert_eq!(&next, b"three\n", "it is in the pipe, whole, for the build that comes");

    for line in ["a", "b", LAST] {
        give.send(line.to_string()).unwrap();
    }
    assert!(ends.written_out(soon()));
    let mut wrote = [0u8; 4];
    program_reads.read_exact(&mut wrote).unwrap();
    assert_eq!(&wrote, b"a\nb\n", "all of it, and not the word that ended it");

    let gate = Gate::new();
    let (quiet, _keep) = std::io::pipe().unwrap();
    let fd = quiet.as_raw_fd();
    std::thread::scope(|s| {
        let waits = s.spawn(|| gate.wait(fd));
        std::thread::sleep(Duration::from_millis(50));
        assert!(gate.shut());
        assert!(!waits.join().unwrap(), "a wait at a gate ends when it is shut");
    });

    let (asks, mut asked) = std::io::pipe().unwrap();
    asked.write_all(b"x").unwrap();
    let work = DOORS.next(asks.as_raw_fd()).expect("the door is open");
    assert_eq!(DOORS.inside(), 1);
    assert!(DOORS.shut());
    assert!(DOORS.next(asks.as_raw_fd()).is_none(), "what comes after the door was shut stays where it is");
    assert_eq!(DOORS.inside(), 1, "and only the work that began before is waited for");
    drop(work);
    assert_eq!(DOORS.inside(), 0);

    let mut child = Command::new("sh").args(["-c", "read x; exit 7"]).stdin(Stdio::piped()).spawn().unwrap();
    let pid = child.id();
    assert!(children().contains(&pid));
    drop(child.stdin.take());
    drop(child); // the number alone is known, as after a change of the build
    assert_eq!(reap(pid), Some(7));
    assert_eq!(reap(pid), None, "it is no child any more");
    let killed = Command::new("sleep").arg("30").spawn().unwrap();
    let pid = killed.id();
    drop(Command::new("sh").args(["-c", &format!("kill -9 {pid}")]).status());
    assert_eq!(reap(pid), Some(137));

    let (mut named, unnamed) = (Command::new("sleep").arg("30").spawn().unwrap(), Command::new("sleep").arg("30").spawn().unwrap().id());
    note_provider(named.id());
    end_unnamed(&[named.id(), unnamed]);
    let until = soon();
    while children().contains(&unnamed) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!children().contains(&unnamed), "a child that nobody took over is ended and waited for");
    assert!(named.try_wait().unwrap().is_none(), "one that was taken over goes on");
    named.kill().unwrap();
    named.wait().unwrap();

    let fd = carry(b"words").unwrap();
    assert_eq!(carried(fd).unwrap(), b"words");
    assert!(adopt(fd).is_none(), "a number that is not open is taken for nothing");
}
