//! The listening TCP sockets of this machine, read from the process table (`/proc/net/tcp` and `tcp6`), and which of them belong to processes of the same user (the socket
//! inodes under `/proc/<pid>/fd`). The root of the table is a parameter, so that a test can give a table it wrote and never the real one.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use lico_os::unix::fs::MetadataExt;
use std::path::Path;

extern "C" {
    fn geteuid() -> u32;
}

/// How many process folders and how many descriptors of one process are looked at at the most.
const MAX_PROCESSES: usize = 32_768;
const MAX_FDS: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bind {
    Loopback,
    All,
    Address,
}

impl Bind {
    pub fn word(self) -> &'static str {
        match self {
            Bind::Loopback => "loopback",
            Bind::All => "all",
            Bind::Address => "address",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listener {
    pub ip: IpAddr,
    pub port: u16,
    pub inode: u64,
    pub bind: Bind,
}

impl Listener {
    /// The address the probe connects to: this machine's own, never another. A bind to everything is reached through loopback; a bind to one interface is reached there.
    pub fn target(&self) -> SocketAddr {
        let ip = match (self.bind, self.ip) {
            (Bind::Address, ip) => ip,
            (_, IpAddr::V4(_)) => IpAddr::V4(Ipv4Addr::LOCALHOST),
            (_, IpAddr::V6(_)) => IpAddr::V6(Ipv6Addr::LOCALHOST),
        };
        SocketAddr::new(ip, self.port)
    }
}

fn v4(hex: &str) -> Option<Ipv4Addr> {
    // the kernel prints the address as the number that its four bytes make on a little-endian machine: 127.0.0.1 is 0100007F
    (hex.len() == 8).then(|| u32::from_str_radix(hex, 16).ok()).flatten().map(|n| Ipv4Addr::from(n.swap_bytes()))
}

fn v6(hex: &str) -> Option<Ipv6Addr> {
    if hex.len() != 32 {
        return None;
    }
    let mut bytes = [0u8; 16];
    for word in 0..4 {
        let n = u32::from_str_radix(&hex[word * 8..word * 8 + 8], 16).ok()?;
        bytes[word * 4..word * 4 + 4].copy_from_slice(&n.swap_bytes().to_be_bytes());
    }
    Some(Ipv6Addr::from(bytes))
}

fn bind_of(ip: IpAddr) -> Bind {
    let (loopback, unspecified) = match ip {
        IpAddr::V4(a) => (a.is_loopback(), a.is_unspecified()),
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(m) => (m.is_loopback(), m.is_unspecified()),
            None => (a.is_loopback(), a.is_unspecified()),
        },
    };
    if loopback {
        Bind::Loopback
    } else if unspecified {
        Bind::All
    } else {
        Bind::Address
    }
}

/// The sockets in the LISTEN state (`0A`) of one table (`ipv6`: `tcp6`).
pub fn parse_table(text: &str, ipv6: bool) -> Vec<Listener> {
    let mut found = Vec::new();
    for line in text.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 || fields[3] != "0A" {
            continue;
        }
        let Some((address, port)) = fields[1].rsplit_once(':') else { continue };
        let ip = if ipv6 { v6(address).map(IpAddr::V6) } else { v4(address).map(IpAddr::V4) };
        let (Some(ip), Ok(port), Ok(inode)) = (ip, u16::from_str_radix(port, 16), fields[9].parse::<u64>()) else { continue };
        found.push(Listener { ip, port, inode, bind: bind_of(ip) });
    }
    found
}

/// The listening sockets of the machine under `root`; `None` when neither table can be read (the answer then says it does not know).
pub fn listeners(root: &Path) -> Option<Vec<Listener>> {
    let (a, b) = (std::fs::read_to_string(root.join("net/tcp")), std::fs::read_to_string(root.join("net/tcp6")));
    if a.is_err() && b.is_err() {
        return None;
    }
    let mut all = parse_table(&a.unwrap_or_default(), false);
    all.extend(parse_table(&b.unwrap_or_default(), true));
    Some(all)
}

fn clean_name(raw: &str) -> String {
    raw.trim().chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(32).collect()
}

/// The socket inodes held by processes of this user, with the name of the process (`comm`, nothing else of it): a process of another user has an fd folder that cannot be read,
/// and is skipped, which is how the default scope stays the user's own.
pub fn owners(root: &Path) -> HashMap<u64, String> {
    let me = unsafe { geteuid() };
    let mut found = HashMap::new();
    let Ok(dir) = std::fs::read_dir(root) else { return found };
    for entry in dir.flatten().take(MAX_PROCESSES) {
        if entry.file_name().to_str().map_or(true, |n| n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        if entry.metadata().map_or(true, |m| m.uid() != me) {
            continue;
        }
        let Ok(fds) = std::fs::read_dir(entry.path().join("fd")) else { continue };
        let name = std::fs::read_to_string(entry.path().join("comm")).map(|c| clean_name(&c)).unwrap_or_default();
        for fd in fds.flatten().take(MAX_FDS) {
            let Ok(link) = std::fs::read_link(fd.path()) else { continue };
            if let Some(inode) = link.to_string_lossy().strip_prefix("socket:[").and_then(|r| r.strip_suffix(']')).and_then(|n| n.parse::<u64>().ok()) {
                found.entry(inode).or_insert_with(|| name.clone());
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "../../../../tests/components/far/unit/llm/net__tests.rs"]
mod tests;
