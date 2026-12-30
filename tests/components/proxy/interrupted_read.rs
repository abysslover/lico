//! A read of the guard that a signal interrupts says nothing of the other end (0.4.3, M30-P07). The guard reads with a time limit, and the system does not go on with
//! such a read by itself: a process that was stopped and went on (or a computer that slept and woke) gets "interrupted". Before the repair each of the guard's reads
//! took that for the end of the connection: the request of a page was dropped, its answer cut, a tunnel ended.
//!
//! This file is a test program of its own: it is stopped and continued while the guard reads, and no other test shares the process.

use lico_proxy::{Config, Connector, Proxy, Resolver};
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Longer than three rounds of `pulses`: a read that waits this long is interrupted.
const WAIT: Duration = Duration::from_millis(250);

/// Stops this process and lets it go on, `rounds` times (70 ms a round): every read that waits in that time is interrupted. Whatever ends the helper, the process goes on.
fn pulses(rounds: u32) -> Child {
    let script = "trap 'kill -CONT $1' EXIT; i=0; while [ $i -lt $2 ]; do sleep 0.05; kill -STOP $1; sleep 0.02; kill -CONT $1; i=$((i+1)); done";
    Command::new("sh").arg("-c").arg(script).arg("sh").arg(std::process::id().to_string()).arg(rounds.to_string()).stdin(Stdio::null()).spawn().expect("sh is there")
}

/// What an end of this test reads until `done` says so or the other end closes; its own reads go on after an interruption.
fn read_until(stream: &mut TcpStream, done: impl Fn(&[u8]) -> bool) -> Vec<u8> {
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    while !done(&got) {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => panic!("an end of the test could not read: {e} (after {:?})", String::from_utf8_lossy(&got)),
        }
    }
    got
}

/// Writes the parts with a wait before each one but the first, so that whoever reads them waits, and is interrupted while it waits.
fn write_slowly(stream: &mut TcpStream, parts: &[&[u8]]) {
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            thread::sleep(WAIT);
        }
        stream.write_all(part).expect("the part is written");
    }
}

/// Every name is one public address.
struct Public;

impl Resolver for Public {
    fn resolve(&self, _host: &str, _timeout: Duration) -> std::io::Result<Vec<IpAddr>> {
        Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
    }
}

/// Every destination is the origin of the test.
struct To(SocketAddr);

impl Connector for To {
    fn connect(&self, _ip: IpAddr, _port: u16, _timeout: Duration) -> std::io::Result<TcpStream> {
        TcpStream::connect(self.0)
    }
}

fn guard_before(origin: &TcpListener) -> Proxy {
    Proxy::start(Config::default(), Arc::new(Public), Arc::new(To(origin.local_addr().unwrap()))).unwrap()
}

fn client_of(proxy: &Proxy) -> TcpStream {
    let client = TcpStream::connect(proxy.addr()).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
    client
}

#[test]
fn a_guard_that_is_stopped_and_goes_on_carries_a_request_its_answer_and_a_tunnel_whole() {
    // a request with a body, and its answer: each comes in parts with a wait between them, so the guard waits in each of its reads
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = guard_before(&listener);
    let origin = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        let asked = read_until(&mut stream, |got| got.ends_with(b"abcdefgh"));
        thread::sleep(WAIT);
        write_slowly(&mut stream, &[b"HTTP/1.1 200 OK\r\nContent-Le", b"ngth: 10\r\n\r\nfirst", b"-last"]);
        asked
    });
    let mut helper = pulses(34);
    thread::sleep(Duration::from_millis(100)); // the pulses have begun
    let mut client = client_of(&proxy);
    write_slowly(&mut client, &[b"POST http://public.test/form HTTP/1.1\r\nHost: publ", b"ic.test\r\nContent-Length: 8\r\n\r\nab", b"cdef", b"gh"]);
    let answer = read_until(&mut client, |_| false);
    let answer = String::from_utf8_lossy(&answer);
    assert!(answer.starts_with("HTTP/1.1 200") && answer.ends_with("\r\n\r\nfirst-last"), "the whole answer, across the interruptions: {answer:?}");
    let asked = origin.join().unwrap();
    assert!(asked.starts_with(b"POST /form HTTP/1.1\r\n") && asked.ends_with(b"\r\n\r\nabcdefgh"), "the whole request reached the origin: {:?}", String::from_utf8_lossy(&asked));
    assert!(helper.wait().expect("the helper ended").success(), "the helper stopped this process and let it go on to its end");
    proxy.stop();

    // a tunnel: each side is silent for a while before it says something, so the guard waits in the reads of both directions
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = guard_before(&listener);
    let origin = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        let heard = read_until(&mut stream, |got| got.len() >= 4);
        thread::sleep(WAIT);
        stream.write_all(b"pong").expect("the origin answers");
        heard
    });
    let mut helper = pulses(14);
    thread::sleep(Duration::from_millis(100));
    let mut client = client_of(&proxy);
    client.write_all(b"CONNECT public.test:443 HTTP/1.1\r\n\r\n").unwrap();
    let opened = read_until(&mut client, |got| got.ends_with(b"\r\n\r\n"));
    assert!(opened.starts_with(b"HTTP/1.1 200"), "the tunnel is open: {:?}", String::from_utf8_lossy(&opened));
    thread::sleep(WAIT);
    client.write_all(b"ping").unwrap();
    let back = read_until(&mut client, |got| got.len() >= 4);
    assert_eq!((origin.join().unwrap().as_slice(), back.as_slice()), (&b"ping"[..], &b"pong"[..]), "both directions of the tunnel, across the interruptions");
    assert!(helper.wait().expect("the helper ended").success(), "the helper stopped this process and let it go on to its end");
    proxy.stop();
}
