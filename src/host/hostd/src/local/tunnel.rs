//! Per-session SSH loopback forward (`ssh -N -L`) for remote `local` model sessions (M29-P01).

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use crate::core::Shared;

const DEFAULT_WAIT_MS: u64 = 6_000;
const MIN_WAIT_MS: u64 = 100;
const MAX_WAIT_MS: u64 = 30_000;
const CONNECT_TIMEOUT_MS: u64 = 50;
const POLL_INTERVAL_MS: u64 = 25;

pub(super) struct Tunnel {
    child: Child,
    local_addr: SocketAddr,
}

fn wait_budget() -> Duration {
    let ms = std::env::var("LICO_TUNNEL_WAIT_MS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map(|n| n.clamp(MIN_WAIT_MS, MAX_WAIT_MS))
        .unwrap_or(DEFAULT_WAIT_MS);
    Duration::from_millis(ms)
}

fn reserve_port() -> Result<u16, &'static str> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| "ssh_unreachable")?;
    Ok(listener.local_addr().map_err(|_| "ssh_unreachable")?.port())
}

/// Whether the process `pid` itself listens on `port`. The port was free a moment ago and any program may have taken it since: then something answers there, `ssh` ends, and the session
/// would be started on a port of a stranger and end without a word. When the table of the sockets cannot be read the answer on the port is all there is to go by.
fn held_by(pid: u32, port: u16) -> bool {
    let Some(all) = lico_ssh::llm::net::listeners(Path::new("/proc")) else { return true };
    let Ok(open) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return false };
    let open: Vec<PathBuf> = open.flatten().filter_map(|fd| std::fs::read_link(fd.path()).ok()).collect();
    all.iter().filter(|l| l.port == port).any(|l| open.contains(&PathBuf::from(format!("socket:[{}]", l.inode))))
}

impl Tunnel {
    /// Opens `ssh -N -L 127.0.0.1:<local>:127.0.0.1:<remote>` and waits until the local port accepts TCP and is the one of this `ssh`.
    pub(super) fn open(shared: &Shared, ssh_host: &str, remote_addr: SocketAddr, tmp_dir: Option<&Path>) -> Result<Tunnel, &'static str> {
        if !crate::ssh::valid_ssh_host(ssh_host) {
            return Err("bad_request");
        }
        let budget = wait_budget();
        for attempt in 0..2 {
            let local_port = reserve_port()?;
            let local_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), local_port);
            let mut cmd = crate::ssh::ssh_tunnel_command(shared, ssh_host, local_port, remote_addr, 5)?;
            if let Some(dir) = tmp_dir {
                crate::session_tmp::apply_env(&mut cmd, dir);
            }
            cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            let mut child = cmd.spawn().map_err(|_| "ssh_unreachable")?;
            let deadline = Instant::now() + budget;
            let mut retry_bind = false;
            while Instant::now() < deadline {
                if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                    retry_bind = attempt == 0;
                    break;
                }
                if let Ok(stream) = TcpStream::connect_timeout(&local_addr, Duration::from_millis(CONNECT_TIMEOUT_MS)) {
                    drop(stream);
                    if held_by(child.id(), local_port) {
                        return Ok(Tunnel { child, local_addr });
                    }
                }
                std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
            }
            let _ = child.kill();
            let _ = child.wait();
            if !retry_bind {
                return Err("ssh_unreachable");
            }
        }
        Err("ssh_unreachable")
    }

    pub(super) fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub(super) fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub(super) fn close(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.close();
    }
}
