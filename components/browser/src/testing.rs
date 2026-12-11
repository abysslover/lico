//! What the host's system tests need of the adapter (a fake release server on loopback, the hash of a file, the CA bundles the engine is told about); only with the feature `testing`,
//! never in the production build.

use std::io::Write;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

pub use crate::profile::CA_BUNDLES;

/// The SHA-256 of what a file holds, as lower case hexadecimal.
pub fn sha256_hex(file: std::fs::File) -> std::io::Result<String> {
    crate::sha256::hex_of(file)
}

pub enum Reply {
    Body(Vec<u8>),
    /// Says it is `claimed` bytes long, sends the body and closes.
    Short(Vec<u8>, usize),
    /// Answers only after the test has sent on the channel (the install is seen "installing" until then).
    Held(Vec<u8>, std::sync::mpsc::Receiver<()>),
}

pub struct Server {
    pub url: String,
    pub hits: Arc<AtomicUsize>,
}

pub fn serve(reply: Reply) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/moli-x86_64-unknown-linux-gnu.tar.gz", listener.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { break };
            counter.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 2048];
            let _ = std::io::Read::read(&mut s, &mut buf);
            let (body, claimed) = match &reply {
                Reply::Body(b) => (b.clone(), b.len()),
                Reply::Short(b, c) => (b.clone(), *c),
                Reply::Held(b, gate) => {
                    let _ = gate.recv();
                    (b.clone(), b.len())
                }
            };
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {claimed}\r\nConnection: close\r\n\r\n");
            let _ = s.write_all(&body);
        }
    });
    Server { url, hits }
}
