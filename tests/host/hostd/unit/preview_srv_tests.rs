use super::*;
use crate::handoff::Scratch;
use crate::ipc::valid_request;
use std::io::{Read, Write};
use std::net::TcpStream;

fn send_http(port: u16, raw: &str) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).expect("connect preview");
    stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    stream.write_all(raw.as_bytes()).unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let sep = buf.windows(4).position(|w| w == b"\r\n\r\n").expect("http header separator");
    let head = String::from_utf8_lossy(&buf[..sep]).to_string();
    let status: u16 = head.lines().next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, head, buf[sep + 4..].to_vec())
}

fn token_from_url(url: &str) -> String {
    let rest = url.split_once("/raw/").or_else(|| url.split_once("/view/")).unwrap().1;
    rest.split('/').next().unwrap().to_string()
}

#[test]
fn parse_range_covers_exact_open_suffix_and_invalid_ranges() {
    assert_eq!(parse_range("bytes=0-9", 100), Ok((0, 9)));
    assert_eq!(parse_range("bytes=10-", 100), Ok((10, 99)));
    assert_eq!(parse_range("bytes=-10", 100), Ok((90, 99)));
    assert_eq!(parse_range("bytes=-500", 100), Ok((0, 99)));
    assert_eq!(parse_range("bytes=50-500", 100), Ok((50, 99)));
    assert!(parse_range("bytes=100-110", 100).is_err());
    assert!(parse_range("bytes=20-10", 100).is_err());
    assert!(parse_range("bytes=-0", 100).is_err());
    assert!(parse_range("bytes=0-0", 0).is_err());
    assert!(parse_range("items=0-5", 100).is_err());
    assert!(parse_range("bytes=0-1,2-3", 100).is_err());
}

#[test]
fn preview_html_wrappers_are_fully_offline_and_free_of_middle_dots() {
    let pages = [
        preview_html::image_page("pic<1>.png", "/raw/tok/pic.png"),
        preview_html::csv_page("data.csv", "/raw/tok/data.csv", ','),
        preview_html::csv_page("data.tsv", "/raw/tok/data.tsv", '\t'),
        preview_html::json_page("items.jsonl", "/raw/tok/items.jsonl"),
        preview_html::model3d_page("mesh.glb", "/raw/tok/mesh.glb", "glb"),
        preview_html::media_page("clip.mp4", "/raw/tok/clip.mp4", true),
        preview_html::media_page("song.wav", "/raw/tok/song.wav", false),
    ];
    for page in &pages {
        assert!(!page.contains("http://"), "unexpected http:// in wrapper");
        assert!(!page.contains("https://"), "unexpected https:// in wrapper");
        assert!(!page.chars().any(|c| c as u32 == 0xB7), "unexpected middle dot in wrapper");
    }
    assert!(pages[0].contains("&lt;1&gt;"), "title must be HTML-escaped");
    assert!(!pages[0].contains("<1>"), "raw angle brackets must not appear");
}

#[test]
fn preview_server_enforces_host_method_token_traversal_ranges_and_csp() {
    let scratch = Scratch::new("preview_srv_http");
    let data_file = scratch.0.join("sample.bin");
    fs_write(&data_file, b"0123456789abcdef");
    let html_file = scratch.0.join("page.html");
    fs_write(&html_file, b"<html><body>hi</body></html>");
    let img_file = scratch.0.join("pic.svg");
    fs_write(&img_file, b"<svg xmlns=\"urn:x\"></svg>");

    let srv = PreviewServer::start_with_idle(Duration::from_secs(60), None).unwrap();
    let port = srv.port();
    let (_, raw_url, mime, kind, sz) = srv.register_local_file(data_file, "sample.bin".into(), 16);
    assert_eq!((mime, kind, sz), ("application/octet-stream", "other", 16));
    let tok = token_from_url(&raw_url);
    let (_, html_raw, _, _, _) = srv.register_local_file(html_file, "page.html".into(), 28);
    let html_tok = token_from_url(&html_raw);
    let (img_view, img_raw, _, _, _) = srv.register_local_file(img_file, "pic.svg".into(), 25);
    let img_tok = token_from_url(&img_raw);

    // Wrong Host -> 403
    let (st, _, _) = send_http(port, &format!("GET /raw/{tok}/sample.bin HTTP/1.1\r\nHost: evil.example:{port}\r\n\r\n"));
    assert_eq!(st, 403);
    // Non-GET/HEAD -> 405
    let (st, _, _) = send_http(port, &format!("POST /raw/{tok}/sample.bin HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
    assert_eq!(st, 405);
    // Wrong token -> 404
    let bad_tok = "0".repeat(32);
    let (st, _, _) = send_http(port, &format!("GET /raw/{bad_tok}/sample.bin HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
    assert_eq!(st, 404);
    // Traversal -> 404
    let (st, _, _) = send_http(port, &format!("GET /raw/{tok}/../etc/passwd HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
    assert_eq!(st, 404);
    let (st, _, _) = send_http(port, &format!("GET /raw/{tok}/%2e%2e/secret HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
    assert_eq!(st, 404);
    // Full GET -> 200
    let (st, head, body) = send_http(port, &format!("GET /raw/{tok}/sample.bin HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
    assert_eq!(st, 200);
    assert_eq!(body, b"0123456789abcdef");
    assert!(head.contains("Accept-Ranges: bytes"));
    assert!(head.contains("X-Content-Type-Options: nosniff"));
    // HEAD -> 200 with zero body
    let (st, head, body) = send_http(port, &format!("HEAD /raw/{tok}/sample.bin HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
    assert_eq!(st, 200);
    assert!(head.contains("Content-Length: 16"));
    assert!(body.is_empty());
    // 206 Partial Content exact slice
    let (st, head, body) = send_http(port, &format!("GET /raw/{tok}/sample.bin HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=4-7\r\n\r\n"));
    assert_eq!(st, 206);
    assert_eq!(body, b"4567");
    assert!(head.contains("Content-Range: bytes 4-7/16"));
    // 416 Range Not Satisfiable
    let (st, head, _) = send_http(port, &format!("GET /raw/{tok}/sample.bin HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=99-120\r\n\r\n"));
    assert_eq!(st, 416);
    assert!(head.contains("Content-Range: bytes */16"));
    // Raw HTML gets strict connect-src 'none' CSP
    let (st, head, _) = send_http(port, &format!("GET /raw/{html_tok}/page.html HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
    assert_eq!(st, 200);
    assert!(head.contains("connect-src 'none'"));
    // SVG view serves sandboxed <img> HTML wrapper
    assert!(img_view.contains("/view/"));
    let (st, head, body) = send_http(port, &format!("GET /view/{img_tok}/pic.svg HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
    assert_eq!(st, 200);
    assert!(head.contains("Content-Security-Policy:"));
    assert!(String::from_utf8_lossy(&body).contains("<img id=\"img\""));

    srv.shutdown();
}

#[test]
fn preview_server_idle_shutdown_closes_socket_and_removes_temp_files() {
    let scratch = Scratch::new("preview_srv_idle");
    let cache = scratch.0.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let temp_file = cache.join("ssh_temp.bin");
    fs_write(&temp_file, b"remote bytes");

    let srv = PreviewServer::start_with_idle(Duration::from_millis(120), Some(cache.clone())).unwrap();
    let port = srv.port();
    let (_, raw_url, _, _, _) = srv.register_entry(temp_file.clone(), "ssh_temp.bin".into(), 12, true, "auto");
    let raw_path = raw_url.split(&format!("127.0.0.1:{port}")).nth(1).unwrap().to_string();
    assert!(temp_file.exists());

    let deadline = Instant::now() + Duration::from_secs(3);
    while !srv.is_stopped() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    assert!(srv.is_stopped(), "server should stop after idle timeout");
    assert!(!temp_file.exists(), "temp file must be deleted on idle shutdown");
    if let Ok(mut s) = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(150)) {
        // Under parallel tests, another test may reuse the freed ephemeral port or hold a brief fork->exec FD.
        // In every case the stopped preview server must not serve the registered token anymore.
        let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
        let _ = s.set_write_timeout(Some(Duration::from_millis(200)));
        let req = format!("GET {raw_path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        let mut resp = Vec::new();
        if s.write_all(req.as_bytes()).is_ok() {
            let _ = s.read_to_end(&mut resp);
        }
        assert!(
            !resp.windows(b"remote bytes".len()).any(|w| w == b"remote bytes"),
            "stopped preview server must not serve token after idle shutdown"
        );
    }
    srv.shutdown();
}

#[test]
fn preview_open_validates_protected_paths_symlinks_and_guards() {
    let scratch = Scratch::new("preview_srv_guards");
    let shared = crate::test_shared::shared(&scratch.0);
    assert!(crate::core::OPS.contains(&"preview.open"));
    assert!(crate::admin::SOCKET_ONLY_OPS.contains(&"preview.open"));

    let ok_req = json!({"op": "preview.open", "path": "/tmp/a.pdf", "mode": "auto"});
    assert!(valid_request("preview.open", ok_req.as_object().unwrap()));
    let bad_mode = json!({"op": "preview.open", "path": "/tmp/a.pdf", "mode": "exec"});
    assert!(!valid_request("preview.open", bad_mode.as_object().unwrap()));

    // Protected host state directory must be refused
    let secret = shared.cfg.accounts_dir.join("secret.json");
    std::fs::create_dir_all(&shared.cfg.accounts_dir).unwrap();
    fs_write(&secret, b"{}");
    let req = json!({"op": "preview.open", "path": secret.to_str().unwrap()});
    assert_eq!(open_op(&shared, req.as_object().unwrap()).unwrap_err(), "folder_protected");

    // Symlink must be refused
    let dir = scratch.0.join("files");
    std::fs::create_dir_all(&dir).unwrap();
    let real = dir.join("real.txt");
    fs_write(&real, b"hello");
    #[cfg(unix)]
    {
        let link = dir.join("link.txt");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let req = json!({"op": "preview.open", "path": link.to_str().unwrap()});
        assert_eq!(open_op(&shared, req.as_object().unwrap()).unwrap_err(), "file_not_regular");
    }

    // Valid regular file succeeds and returns loopback URLs (ipc::reply_fields adds canonical "ok": 1)
    let req = json!({"op": "preview.open", "path": real.to_str().unwrap(), "mode": "raw"});
    let rep = open_op(&shared, req.as_object().unwrap()).unwrap();
    assert!(!rep.contains_key("ok"), "must not overwrite ipc reply_fields ok: 1");
    assert_eq!(rep["url"], rep["raw_url"]);
    assert_eq!(rep["size"], json!(5));
    shutdown_global();
}

fn fs_write(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap();
}
