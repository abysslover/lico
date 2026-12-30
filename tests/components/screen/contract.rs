use lico_screen::{capture, clipboard, pasted, vdisplay, xjob};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "lico-screen-contract-{tag}-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn capture_and_clipboard_write_contract() {
    let req = capture::parse_args(&["--region".into(), "0,0,10,10".into(), "--out".into(), "/tmp/out.png".into()]).unwrap();
    assert_eq!(req.kind, capture::Kind::Region { x: 0, y: 0, w: 10, h: 10 });
    assert_eq!(capture::agent_path_of(&req.out), PathBuf::from("/tmp/out.agent.png"));

    let wp = clipboard::write::parse_args(&["--text".into(), "hello".into()]).unwrap();
    let (body, kind) = clipboard::write::build_request(&wp).unwrap();
    assert_eq!(kind, "text");
    assert_eq!(body["op"], json!("clipboard.write"));

    let fake = clipboard::x_support::fake_png(16, 12, 128);
    assert_eq!(fake.len(), 128);
}

#[test]
fn pasted_vdisplay_and_xjob_contract() {
    let dir = Scratch::new("pasted");
    let handoff = dir.0.join("handoff");
    pasted::prepare(&handoff).unwrap();
    let slot = pasted::slot(&handoff).unwrap();
    let name = slot["name"].as_str().unwrap().to_string();
    let path = PathBuf::from(slot["path"].as_str().unwrap());

    let mut enc = lico_png::PngEncoder::new(Vec::new(), 4, 4).unwrap();
    for _ in 0..4 {
        enc.push_row(&[0u8; 12]).unwrap();
    }
    let png = enc.finish().unwrap();
    lico_host_fs::safe_open::write_slot(&path, &png).unwrap();

    let pic = pasted::take(&handoff, Some(&name), true).unwrap().unwrap();
    assert!(pasted::echo("hi", Some(&pic)).starts_with("[picture 1 KiB] hi"));

    pasted::with_cleanup(&handoff, Some(&name), |_| Ok::<(), &'static str>(())).unwrap();
    assert!(!path.exists());

    assert_eq!(vdisplay::GEOMETRY, "1280x800x24");
    assert!(xjob::lookup("capture").is_some());
    assert!(xjob::lookup("clipboard_read").is_some());

    fn dummy(_: &[String]) -> ! {
        std::process::exit(0)
    }
    assert!(xjob::lookup_with("computer", &[("computer", dummy)]).is_some());
}
