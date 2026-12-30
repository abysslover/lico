//! Peer-process isolation guard for Unix socket IPC (`SO_PEERCRED` + `/proc/<pid>/stat`).
//!
//! Blocks processes spawned inside a running Lico agent session from invoking host-wide or
//! GUI-hijacking operations (`host.renew`, `session.focus`) even if they connect directly to
//! the raw Unix socket, while allowing `lico gui`, human owner terminals, and test harnesses.

use lico_os::unix::net::UnixStream;

use crate::core::Shared;
use crate::session::State;

/// Operations an agent session (or any descendant process it spawns) may never invoke over IPC.
pub(super) const AGENT_DENIED_OPS: &[&str] = &["host.renew", "session.focus"];

/// Maximum parent-PID hops walked when checking whether a socket peer belongs to a session tree.
const MAX_HOPS: usize = 24;

#[cfg(not(windows))]
#[repr(C)]
struct Ucred {
    pid: i32,
    uid: u32,
    gid: u32,
}

#[cfg(not(windows))]
extern "C" {
    fn getsockopt(fd: i32, level: i32, name: i32, value: *mut Ucred, len: *mut u32) -> i32;
}

/// Returns the connecting peer's PID via `SO_PEERCRED` on Unix, or `None` when unavailable.
pub(super) fn peer_pid(stream: &UnixStream) -> Option<u32> {
    #[cfg(windows)]
    {
        let _ = stream;
        None
    }
    #[cfg(not(windows))]
    {
        use lico_os::fd::AsRawFd;
        let mut cred = Ucred { pid: 0, uid: u32::MAX, gid: 0 };
        let mut len = std::mem::size_of::<Ucred>() as u32;
        // SOL_SOCKET = 1, SO_PEERCRED = 17 on Linux
        let rc = unsafe { getsockopt(stream.as_raw_fd(), 1, 17, &mut cred, &mut len) };
        (rc == 0 && cred.pid > 0).then_some(cred.pid as u32)
    }
}

/// Parses `(ppid, pgrp, sid)` from a Linux `/proc/<pid>/stat` line, safely skipping arbitrary comm names.
fn parse_stat_ids(stat: &str) -> Option<(u32, u32, u32)> {
    let close = stat.rfind(')')?;
    let mut fields = stat[close + 1..].split_whitespace();
    let _state = fields.next()?;
    let ppid: u32 = fields.next()?.parse().ok()?;
    let pgrp: u32 = fields.next()?.parse().ok()?;
    let sid: u32 = fields.next()?.parse().ok()?;
    Some((ppid, pgrp, sid))
}

fn read_proc_ids(pid: u32) -> Option<(u32, u32, u32)> {
    #[cfg(target_os = "linux")]
    {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        parse_stat_ids(&stat)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

/// Walks parent PIDs (bounded by `MAX_HOPS`) and process-group/session IDs to find which running
/// agent session in `agents` (`(session_id, agent_pid)`) owns `pid`.
pub(super) fn owning_agent_session<'a>(
    mut pid: u32,
    agents: &'a [(String, u32)],
    mut read_ids: impl FnMut(u32) -> Option<(u32, u32, u32)>,
) -> Option<&'a str> {
    if pid == 0 || agents.is_empty() {
        return None;
    }
    let find = |target: u32| agents.iter().find(|(_, apid)| *apid == target).map(|(id, _)| id.as_str());
    for _ in 0..=MAX_HOPS {
        if let Some(id) = find(pid) {
            return Some(id);
        }
        let Some((ppid, pgrp, sid)) = read_ids(pid) else {
            return None;
        };
        if let Some(id) = find(pgrp).or_else(|| find(sid)) {
            return Some(id);
        }
        if ppid <= 1 || ppid == pid {
            return None;
        }
        pid = ppid;
    }
    None
}

/// Walks parent PIDs (bounded by `MAX_HOPS`) and process-group/session IDs to test whether `pid`
/// belongs to any running agent session process tree in `agent_pids`.
#[cfg(test)]
pub(super) fn is_agent_descendant(pid: u32, agent_pids: &[u32], read_ids: impl FnMut(u32) -> Option<(u32, u32, u32)>) -> bool {
    let agents: Vec<(String, u32)> = agent_pids.iter().map(|&p| (p.to_string(), p)).collect();
    owning_agent_session(pid, &agents, read_ids).is_some()
}

/// Returns the owning session id when `peer` is a running session's provider process or any descendant of one.
pub fn agent_session_id(shared: &Shared, peer: Option<u32>) -> Option<String> {
    let pid = peer?;
    let agents: Vec<(String, u32)> = shared
        .sessions
        .read()
        .unwrap()
        .iter()
        .filter_map(|s| {
            let g = s.lock().unwrap();
            (!g.purged && g.state == State::Running && g.agent_pid != 0).then(|| (g.id.clone(), g.agent_pid))
        })
        .collect();
    owning_agent_session(pid, &agents, read_proc_ids).map(str::to_string)
}

/// Returns `true` when `peer` is a running session's provider process or any descendant of one.
pub(super) fn from_agent_session(shared: &Shared, peer: Option<u32>) -> bool {
    agent_session_id(shared, peer).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handoff::Scratch;
    use crate::session::Session;
    use serde_json::{json, Value};
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::{Arc, Mutex};

    #[test]
    fn parse_stat_ids_handles_spaces_and_nested_parens_in_comm() {
        let line = "4200 (claude (sub) worker) S 1000 1000 1000 0 -1 4194304";
        assert_eq!(parse_stat_ids(line), Some((1000, 1000, 1000)));
        assert_eq!(parse_stat_ids("broken line"), None);
    }

    #[test]
    fn is_agent_descendant_detects_direct_nested_and_reparented_pgrp_and_bounds_hops() {
        let tree: HashMap<u32, (u32, u32, u32)> = HashMap::from([
            (500, (100, 500, 500)),  // running agent provider
            (501, (500, 500, 500)),  // bash child
            (502, (501, 500, 500)),  // grandchild running python/cli
            (503, (1, 500, 500)),    // reparented to init, still in agent's pgrp/sid
            (700, (100, 700, 700)),  // unrelated gui process
            (701, (700, 700, 700)),  // child of gui
            (800, (800, 800, 800)),  // self-cycle safety
        ]);
        let lookup = |p: u32| tree.get(&p).copied();
        assert!(is_agent_descendant(500, &[500], lookup));
        assert!(is_agent_descendant(501, &[500], lookup));
        assert!(is_agent_descendant(502, &[500], lookup));
        assert!(is_agent_descendant(503, &[500], lookup));
        assert!(!is_agent_descendant(700, &[500], lookup));
        assert!(!is_agent_descendant(701, &[500], lookup));
        assert!(!is_agent_descendant(800, &[500], lookup));
        assert!(!is_agent_descendant(502, &[], lookup));

        // Exceeding MAX_HOPS stops cleanly without infinite looping
        assert!(!is_agent_descendant(2000, &[1000], |p| Some((p - 1, p, p))));
    }

    #[test]
    fn socket_connection_blocks_host_renew_and_session_focus_from_agent_session_peer() {
        let scratch = Scratch::new("peer_guard_socket");
        let shared = crate::test_shared::shared(&scratch.0);
        let mut sess = Session::new("s1111111111111111".into(), false, &shared.cfg.log_dir, 200, 20);
        sess.provider = "agy";
        sess.state = State::Running;
        sess.agent_pid = std::process::id();
        shared.sessions.write().unwrap().push(Arc::new(Mutex::new(sess)));

        let (server, mut client) = UnixStream::pair().unwrap();
        assert_eq!(peer_pid(&server), Some(std::process::id()));
        assert!(from_agent_session(&shared, peer_pid(&server)));
        assert_eq!(agent_session_id(&shared, peer_pid(&server)).as_deref(), Some("s1111111111111111"));

        let shared_bg = Arc::clone(&shared);
        let handle = std::thread::spawn(move || crate::ipc::connection(server, shared_bg));

        let mut reader = BufReader::new(client.try_clone().unwrap());
        let mut send = |req: Value| -> Value {
            writeln!(client, "{req}").unwrap();
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            serde_json::from_str(&line).unwrap()
        };

        let focus_rep = send(json!({"op": "session.focus", "session": "s1111111111111111", "id": "f1"}));
        assert_eq!(focus_rep, json!({"v": 1, "ok": 0, "error": "option_unavailable", "id": "f1"}));

        let renew_rep = send(json!({"op": "host.renew", "build": "old", "exe": "/bin/true", "to": "new", "id": "r1"}));
        assert_eq!(renew_rep, json!({"v": 1, "ok": 0, "error": "option_unavailable", "id": "r1"}));

        // Read-only operations like status still work from inside an agent session
        let status_rep = send(json!({"op": "status", "id": "s1"}));
        assert_eq!(status_rep["ok"], json!(1));

        drop(reader);
        drop(client);
        handle.join().unwrap();
    }
}
