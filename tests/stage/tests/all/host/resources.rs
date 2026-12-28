//! What the host says of its own memory, its programs and its counts, held against what the system says of the same processes and files.

use lico_stage::proc::tree;
use lico_stage::{host, protocol, wait_for, wait_until, Folder, Proc, Start};
use serde_json::json;
use std::collections::BTreeSet;
use std::process::Command;
use std::time::Duration;

/// A line of a file of `/proc` in kB.
fn kilobytes(file: &str, name: &str) -> i64 {
    let text = std::fs::read_to_string(file).unwrap_or_else(|cause| panic!("{file}: {cause}"));
    text.lines().find_map(|line| line.strip_prefix(name)).unwrap().split_whitespace().next().unwrap().parse().unwrap()
}

fn resident(pid: i32) -> i64 {
    kilobytes(&format!("/proc/{pid}/smaps_rollup"), "Rss:")
}

/// Its share of the memory: what several processes use is divided among them.
fn share(pid: i32) -> i64 {
    kilobytes(&format!("/proc/{pid}/smaps_rollup"), "Pss:")
}

#[test]
fn the_host_says_of_its_memory_its_programs_and_its_record_what_the_system_says() {
    let folder = Folder::new();
    // nothing is produced, so the size of the record stands still
    let host = host(&folder, Start { sessions: 3, history: 300, retain: 100, ..Start::default() });
    let (mut conn, mut watcher) = (host.conn(), host.conn());
    watcher.ok(json!({"op": "subscribe", "session": host.sessions[0], "after": -1, "snapshot": true}));
    let attached = conn.ok(json!({"op": "view.attach", "session": host.sessions[1], "kind": "cli"}));
    assert_eq!(protocol::reply("view.attach", &attached), [""; 0], "{attached}");
    wait_until(|| conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().filter(|s| s["seq"].as_i64() >= Some(299)).count() == 3);
    // the memory of a page counts by how many share it: a test beside this one that ends changes the share between the two looks
    let (said, rss, pss) = wait_for(|| {
        let before = share(host.pid);
        let said = conn.ok(json!({"op": "resources"}));
        let (rss, pss) = (resident(host.pid), share(host.pid));
        ((before - pss).abs() <= 512).then_some((said, rss, pss))
    });
    assert_eq!(protocol::reply("resources", &said), [""; 0], "{said}");
    let near = |name: &str, measured: i64, by: i64| {
        let value = said[name].as_i64().unwrap();
        assert!((value - measured).abs() <= by, "{name}: the host says {value}, the system {measured}");
    };
    near("rss_kb", rss, 2048);
    near("pss_kb", pss, 2048);
    near("threads", std::fs::read_dir(format!("/proc/{}/task", host.pid)).unwrap().count() as i64, 3);

    let agents = said["agents"].as_array().unwrap();
    let named: BTreeSet<i64> = agents.iter().map(|a| a["pid"].as_i64().unwrap()).collect();
    assert_eq!(named, tree(host.pid).into_iter().filter(|pid| *pid != host.pid).map(i64::from).collect(), "the programs are all that came from the host");
    assert_eq!(agents.len(), 3, "each session has a program of its own: {said}");
    for agent in agents {
        let measured = resident(agent["pid"].as_i64().unwrap() as i32);
        assert!((agent["rss_kb"].as_i64().unwrap() - measured).abs() <= 2048, "{agent}: {measured}");
    }

    let status = conn.ok(json!({"op": "status"}));
    let sessions = status["sessions"].as_array().unwrap();
    let watched: i64 = sessions.iter().map(|s| s["subscribers"].as_i64().unwrap()).sum();
    let at_work = sessions.iter().filter(|s| s["state"] != "exited").count();
    assert_eq!((&said["sessions"], sessions.len(), &said["running_sessions"]), (&json!(3), 3, &json!(at_work)), "{said}");
    assert_eq!((&said["subscribers"], watched, &said["views"]), (&json!(2), 2, &json!(1)), "{said}");
    let on_disk: u64 = std::fs::read_dir(&host.log).unwrap().map(|entry| entry.unwrap().metadata().unwrap().len()).sum();
    assert_eq!(said["log_bytes"], on_disk);
}

/// The other tests look for what is left of a program with it.
#[test]
fn the_tree_of_a_process_holds_what_it_started_each_once_and_no_other() {
    let shell = |line: &str| {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", line]);
        Proc::start(command)
    };
    // the name of a process may hold a blank and a bracket
    let folder = Folder::new();
    std::os::unix::fs::symlink("/bin/sh", folder.join("a) S 1")).unwrap();
    let mut first = shell(&format!("'{}' -c 'sleep 30 & wait' & sleep 30 & wait", folder.join("a) S 1").display()));
    let other = shell("sleep 30 & wait");
    let all = lico_stage::wait_upto(Duration::from_secs(10), || Some(tree(first.pid())).filter(|all| all.len() == 4 && tree(other.pid()).len() == 2));
    assert_eq!((all[0], all.iter().collect::<BTreeSet<_>>().len()), (first.pid(), 4), "{all:?}");
    assert!(tree(other.pid()).iter().all(|pid| !all.contains(pid)));
    let helpers = [&all[1..], &tree(other.pid())[1..]].concat();
    first.kill();
    drop(other);
    helpers.into_iter().for_each(|pid| lico_stage::proc::signal(pid, libc::SIGKILL));
}
