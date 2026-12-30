use super::*;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener};

fn dual_server() -> (u16, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        for _ in 0..4 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 512];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let body = if req.contains("GET /v1/models ") {
                r#"{"object":"list","data":[{"id":"qwen-openai"}]}"#
            } else if req.contains("GET /api/tags ") {
                r#"{"models":[{"name":"qwen-ollama"}]}"#
            } else {
                "{}"
            };
            let reply = format!(
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    (port, handle)
}

#[test]
fn dual_api_prefers_openai_unless_owner_is_ollama() {
    let (port, handle) = dual_server();
    let l = net::Listener { ip: IpAddr::V4(Ipv4Addr::LOCALHOST), port, inode: 1, bind: net::Bind::Loopback };
    let dl1 = Instant::now() + Duration::from_secs(2);
    let s1 = http::connect(l.target(), dl1).unwrap();
    let f_tensor = probe(&l, s1, Some("tensorfold-nati"), dl1);
    assert_eq!(f_tensor.kind, "openai");
    assert_eq!(f_tensor.apis, vec!["openai", "ollama"]);
    assert_eq!(f_tensor.models.ids, vec!["qwen-openai"]);

    let dl2 = Instant::now() + Duration::from_secs(2);
    let s2 = http::connect(l.target(), dl2).unwrap();
    let f_ollama = probe(&l, s2, Some("ollama"), dl2);
    assert_eq!(f_ollama.kind, "ollama");
    assert_eq!(f_ollama.apis, vec!["openai", "ollama"]);
    assert_eq!(f_ollama.models.ids, vec!["qwen-ollama"]);
    handle.join().unwrap();
}
