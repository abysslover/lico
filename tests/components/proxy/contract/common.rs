//! The fakes and the builders the contract tests of `lico-proxy` share.

use lico_proxy::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;


pub const SEC: Duration = Duration::from_secs(2);
pub const PUBLIC_A: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34));
pub const LOOP: IpAddr = IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1));

// ---- fakes -----------------------------------------------------------------------------------------------------------------------------------------

pub struct Origin {
    pub addr: SocketAddr,
    pub conns: Arc<AtomicUsize>,
    pub requests: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Origin {
    /// The connections the origin has taken, read once it has taken `want` of them (or after five seconds). A tunnel is answered when the proxy's own connect returns, and that is before the
    /// origin's thread has taken the connection from the kernel: read at once, the count could be one short of a connection that was made (M28-P09: 1 for 2, once, in a commit hook).
    pub fn reached(&self, want: usize) -> usize {
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while self.conns.load(Ordering::SeqCst) < want && std::time::Instant::now() < until {
            thread::sleep(Duration::from_millis(1));
        }
        self.conns.load(Ordering::SeqCst)
    }
}

/// `reply`: what the origin answers after it has read a request (head and, by Content-Length, body); `None`: an echo server for tunnels.
pub fn origin(reply: Option<Vec<u8>>) -> Origin {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (conns, requests) = (Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(Vec::new())));
    let (c2, r2) = (conns.clone(), requests.clone());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { break };
            c2.fetch_add(1, Ordering::SeqCst);
            let (reply, r3) = (reply.clone(), r2.clone());
            thread::spawn(move || {
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                match reply {
                    None => {
                        let mut buf = [0u8; 4096];
                        while let Ok(n) = s.read(&mut buf) {
                            if n == 0 || s.write_all(&buf[..n]).is_err() {
                                break;
                            }
                        }
                    }
                    Some(reply) => {
                        let mut data = Vec::new();
                        let mut buf = [0u8; 4096];
                        loop {
                            if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                                let head = String::from_utf8_lossy(&data[..at]).to_lowercase();
                                let cl = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                                if data.len() >= at + 4 + cl {
                                    break;
                                }
                            }
                            match s.read(&mut buf) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => data.extend_from_slice(&buf[..n]),
                            }
                        }
                        r3.lock().unwrap().push(data);
                        let _ = s.write_all(&reply);
                    }
                }
            });
        }
    });
    Origin { addr, conns, requests }
}

pub fn ok_reply() -> Vec<u8> {
    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: keep-alive\r\nKeep-Alive: timeout=5\r\nProxy-Connection: keep-alive\r\n\r\nhello".to_vec()
}

#[derive(Default)]
pub struct FakeResolver {
    pub answers: Mutex<HashMap<String, Vec<Vec<IpAddr>>>>,
    pub calls: Mutex<Vec<String>>,
    pub delay: Mutex<Duration>,
}

impl FakeResolver {
    pub fn with(self, host: &str, per_call: Vec<Vec<IpAddr>>) -> FakeResolver {
        self.answers.lock().unwrap().insert(host.to_string(), per_call);
        self
    }
    pub fn count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl Resolver for FakeResolver {
    fn resolve(&self, host: &str, _timeout: Duration) -> std::io::Result<Vec<IpAddr>> {
        let delay = *self.delay.lock().unwrap();
        thread::sleep(delay);
        let n = self.calls.lock().unwrap().iter().filter(|h| *h == host).count();
        self.calls.lock().unwrap().push(host.to_string());
        let map = self.answers.lock().unwrap();
        let list = map.get(host).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no such name"))?;
        Ok(list[n.min(list.len() - 1)].clone())
    }
}

pub struct FakeConnector {
    pub to: SocketAddr,
    pub seen: Mutex<Vec<(IpAddr, u16)>>,
    pub fail: bool,
}

impl Connector for FakeConnector {
    fn connect(&self, ip: IpAddr, port: u16, _timeout: Duration) -> std::io::Result<TcpStream> {
        self.seen.lock().unwrap().push((ip, port));
        if self.fail {
            return Err(std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "refused"));
        }
        TcpStream::connect(self.to)
    }
}

pub struct Rig {
    pub proxy: Proxy,
    pub resolver: Arc<FakeResolver>,
    pub connector: Arc<FakeConnector>,
    pub origin: Origin,
}

pub fn config() -> Config {
    Config { limits: Limits { connect: SEC, resolve: SEC, idle: Duration::from_secs(5), total: Duration::from_secs(10), max_bytes: 1 << 20, max_body: 1 << 16 }, ..Config::default() }
}

pub fn rig(cfg: Config, reply: Option<Vec<u8>>) -> Rig {
    let o = origin(reply);
    let resolver = Arc::new(
        FakeResolver::default()
            .with("public.test", vec![vec![PUBLIC_A]])
            .with("local.test", vec![vec![LOOP]])
            .with("private.test", vec![vec![IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5))]])
            .with("metadata.test", vec![vec![IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254))]])
            .with("mixed.test", vec![vec![PUBLIC_A, IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1))]])
            .with("mapped.test", vec![vec!["::ffff:127.0.0.1".parse().unwrap()]])
            .with("mapped10.test", vec![vec!["::ffff:10.0.0.1".parse().unwrap()]])
            .with("rebind.test", vec![vec![PUBLIC_A], vec![LOOP]]),
    );
    let connector = Arc::new(FakeConnector { to: o.addr, seen: Mutex::new(Vec::new()), fail: false });
    let proxy = Proxy::start(cfg, resolver.clone(), connector.clone()).unwrap();
    Rig { proxy, resolver, connector, origin: o }
}

pub fn talk(addr: SocketAddr, bytes: &[u8]) -> Vec<u8> {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    let _ = s.write_all(bytes);
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    out
}

pub fn status(resp: &[u8]) -> u16 {
    String::from_utf8_lossy(resp).split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0)
}

pub fn get(host: &str, extra: &str) -> Vec<u8> {
    format!("GET http://{host}/path?x=1 HTTP/1.1\r\nHost: {host}\r\nAccept: */*\r\n{extra}\r\n").into_bytes()
}

pub fn basic(token: &str) -> String {
    basic_as("lico", token)
}

pub fn basic_as(user: &str, token: &str) -> String {
    let data = format!("{user}:{token}");
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.as_bytes().chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(alphabet[(n >> 18) as usize & 63] as char);
        out.push(alphabet[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { alphabet[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { alphabet[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn loopback_ok() -> Config {
    Config { policy: Policy { allow_loopback: true, only_loopback: false }, ..config() }
}
