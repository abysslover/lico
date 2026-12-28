//! The stand-in for `ssh` of the tests of `local`: a small script, whose tunnel is this test program once more.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// What the process of the tunnel is told: the computer (or `STRANGER`), the two ports, and the folder of the stand-in.
const TOLD: &str = "LICO_TEST_FAR_TUNNEL";
const STRANGER: &str = "a stranger";

const THE_TUNNEL: [&str; 3] = ["--exact", "local::tests::far_ssh::the_tunnel_in_a_process_of_its_own", "--test-threads=1"];

fn this_program() -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(THE_TUNNEL);
    command
}

/// A stand-in for `ssh` in `dir`: the tunnel (`-L`) is a forwarder on loopback whose process number is added to the file that is returned with it, anything else is run
/// here in a home of its own (`far_home`), the computer `offline-box` does not answer, and the port of the first tunnel to
/// `taken-box` is taken by another program.
pub(super) fn far_ssh(dir: &Path) -> (PathBuf, PathBuf) {
    std::fs::create_dir_all(dir.join("far_home")).unwrap();
    let (ssh, pid_log) = (dir.join("ssh"), dir.join("pids.log"));
    let script = format!(
        r#"#!/bin/sh
tunnel=
while [ $# -gt 0 ] && [ "$1" != -- ]; do
    [ "$1" = -L ] && tunnel=$2
    shift
done
[ $# -ge 2 ] || exit 64
host=$2
[ "$host" = offline-box ] && exit 255
for last; do :; done
if [ -z "$tunnel" ]; then
    unset XDG_STATE_HOME
    HOME='{home}' exec sh -c "$last"
fi
{TOLD}="$host|$tunnel|{dir}" exec '{program}' {the_tunnel}
"#,
        home = dir.join("far_home").display(),
        dir = dir.display(),
        program = std::env::current_exe().unwrap().display(),
        the_tunnel = THE_TUNNEL.join(" "),
    );
    lico_testkit::stand_in(&ssh, &script);
    (ssh, pid_log)
}

/// No test of its own: `far_ssh` runs it as the tunnel.
#[test]
fn the_tunnel_in_a_process_of_its_own() {
    let Ok(told) = std::env::var(TOLD) else { return };
    let [host, ports, dir] = told.split('|').collect::<Vec<_>>()[..] else { panic!("{told}") };
    let [_, port, _, to] = ports.split(':').collect::<Vec<_>>()[..] else { panic!("{ports}") };
    let (port, to, taken) = (port.parse::<u16>().unwrap(), to.parse::<u16>().unwrap(), Path::new(dir).join("taken"));
    if host == STRANGER {
        let _held = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while taken.exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        std::process::exit(0);
    }
    if host == "taken-box" && !taken.exists() {
        // another program has the port the first time: it answers there, and this `ssh` ends a moment later
        std::fs::write(&taken, "").unwrap();
        this_program().env(TOLD, format!("{STRANGER}|{ports}|{dir}")).spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while TcpStream::connect(("127.0.0.1", port)).is_err() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(200));
        std::process::exit(255);
    }
    let parent = lico_os::unix::process::parent_id();
    std::thread::spawn(move || {
        while lico_os::unix::process::parent_id() == parent {
            std::thread::sleep(Duration::from_millis(500));
        }
        std::process::exit(0); // the test ended without closing it
    });
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let mut log = std::fs::File::options().create(true).append(true).open(Path::new(dir).join("pids.log")).unwrap();
    writeln!(log, "{}", std::process::id()).unwrap();
    for near in listener.incoming().flatten() {
        let Ok(far) = TcpStream::connect_timeout(&([127, 0, 0, 1], to).into(), Duration::from_secs(2)) else { continue };
        for (from, into) in [(near.try_clone().unwrap(), far.try_clone().unwrap()), (far, near)] {
            std::thread::spawn(move || passes(from, into));
        }
    }
}

fn passes(mut from: TcpStream, mut into: TcpStream) {
    let mut chunk = [0u8; 65536];
    while let Ok(n) = from.read(&mut chunk) {
        if n == 0 || into.write_all(&chunk[..n]).is_err() {
            break;
        }
    }
    let _ = (from.shutdown(Shutdown::Both), into.shutdown(Shutdown::Both));
}
