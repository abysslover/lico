//! Unit tests for `image_store`: local path expansion, transcript cleanliness, SSH mirror batch upload + caching, and `local` vision vs text-only handling.

use super::*;
use crate::kept::Settings;
use crate::session::Origin;
use crate::test_shared::shared;
use lico_driver::{Api, Driver, InputImage, Link, Opaque, Target};
use lico_host_guard::project_images::save_image_bytes;
use std::sync::{Arc, Mutex};

fn valid_1x1_png() -> Vec<u8> {
    let mut enc = lico_png::PngEncoder::new(Vec::new(), 1, 1).unwrap();
    enc.push_row(&[0x10, 0x80, 0xF0]).unwrap();
    enc.finish().unwrap()
}

#[derive(Default)]
struct CaptureLog {
    texts: Vec<String>,
    image_counts: Vec<usize>,
}

struct CaptureDriver {
    kind: &'static str,
    takes_images: bool,
    log: Arc<Mutex<CaptureLog>>,
}

struct CaptureLink {
    takes_images: bool,
    log: Arc<Mutex<CaptureLog>>,
}

impl Link for CaptureLink {
    fn send_input(&mut self, _request_id: &str, text: &str) -> Result<(), &'static str> {
        let mut g = self.log.lock().unwrap();
        g.texts.push(text.to_string());
        g.image_counts.push(0);
        Ok(())
    }
    fn takes_images(&self) -> bool {
        self.takes_images
    }
    fn send_input_with_images(&mut self, _request_id: &str, text: &str, images: Vec<InputImage>) -> Result<(), &'static str> {
        let mut g = self.log.lock().unwrap();
        g.texts.push(text.to_string());
        g.image_counts.push(images.len());
        Ok(())
    }
    fn stop(&mut self) {}
    fn purge(&mut self) {}
}

impl Driver for CaptureDriver {
    fn kind(&self) -> &'static str {
        self.kind
    }
    fn accepts(&self, _target: Option<&Target>) -> Result<(), &'static str> {
        Ok(())
    }
    fn accepts_cwd(&self) -> bool {
        true
    }
    fn start(&self, _shared: &Opaque, _session: &Opaque) -> Result<Box<dyn Link>, &'static str> {
        Ok(Box::new(CaptureLink { takes_images: self.takes_images, log: self.log.clone() }))
    }
}

fn temp_world(tag: &str) -> (Arc<Shared>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("lico_img_store_{tag}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    (shared(&dir), dir)
}

#[test]
fn local_project_token_expands_on_wire_while_transcript_stays_clean() {
    let (shared, dir) = temp_world("wire_clean");
    let project = dir.join("proj");
    std::fs::create_dir_all(&project).unwrap();
    let img_dir = project.join(".lico/images");
    let saved1 = save_image_bytes(&valid_1x1_png(), &img_dir).unwrap();
    let saved2 = save_image_bytes(&valid_1x1_png(), &img_dir).unwrap();

    let kind: &'static str = Box::leak(format!("img-cap-{}", lico_util::random::random_hex(4)).into_boxed_str());
    let log = Arc::new(Mutex::new(CaptureLog::default()));
    lico_driver::register(Arc::new(CaptureDriver { kind, takes_images: true, log: log.clone() }));

    let settings = Settings {
        cwd: Some(project.to_string_lossy().into_owned()),
        model: Some("m1".into()),
        target: Some(Target::simple("127.0.0.1:11434".parse().unwrap(), Api::OpenAi, "m1")),
        ..Settings::default()
    };
    let created = crate::new_session::session_create(&shared, kind, 0, 0, 4096, None, "auto", settings).unwrap();
    let sid = created["session"].as_str().unwrap().to_string();
    let gen = created["generation"].as_i64().unwrap();

    let prompt = format!("Compare {} then {}", saved2.token, saved1.token);
    crate::input::send(&shared, &sid, Some(gen), "req-1", &prompt, Origin::Person, None).unwrap();

    // Wire text sent to provider has exact inline paths in user order, with zero base64 attachments.
    let captured = log.lock().unwrap();
    assert_eq!(captured.texts.len(), 1);
    assert_eq!(
        captured.texts[0],
        format!("Compare [image_00000002: {}] then [image_00000001: {}]", saved2.path.display(), saved1.path.display())
    );
    assert_eq!(captured.image_counts, vec![0], "non-local providers use path passing only");

    // Transcript keeps the clean token text without path clutter.
    let found = crate::core::find(&shared, &sid).unwrap();
    let s = found.lock().unwrap();
    let lines: Vec<String> = s.window_after(-1).into_iter().map(|(_, b)| String::from_utf8_lossy(&b).into_owned()).collect();
    assert!(lines.iter().any(|l| l == &format!(">> {prompt}")), "transcript must stay clean: {lines:?}");
}

#[test]
fn ssh_mirror_batches_uploads_and_caches_remote_paths_across_turns() {
    let (shared, _dir) = temp_world("ssh_upload");
    let kind: &'static str = Box::leak(format!("img-ssh-{}", lico_util::random::random_hex(4)).into_boxed_str());
    let log = Arc::new(Mutex::new(CaptureLog::default()));
    lico_driver::register(Arc::new(CaptureDriver { kind, takes_images: false, log }));

    let mut target = Target::simple("127.0.0.1:11434".parse().unwrap(), Api::OpenAi, "m1");
    target.ssh_host = Some("remote-box".into());
    let mut s = crate::session::Session::new("s-ssh-1".into(), false, &shared.cfg.log_dir, 100, 100);
    s.provider = kind;
    s.settings.cwd = Some("/remote/work/app".into());
    s.settings.target = Some(target);
    shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s)));
    let sid = "s-ssh-1".to_string();

    let mirror = session_dir(&shared, &sid).unwrap();
    assert!(mirror.ends_with(format!("images/ssh/remote-box/{sid}")));
    let s1 = save_image_bytes(&valid_1x1_png(), &mirror).unwrap();
    let s2 = save_image_bytes(&valid_1x1_png(), &mirror).unwrap();

    let mut upload_calls = 0usize;
    let first = resolve_for_input_with(&shared, &sid, "check [image_00000001] and [image_00000002]", |host, files| {
        upload_calls += 1;
        assert_eq!(host, "remote-box");
        assert_eq!(files.len(), 2);
        Ok(files.into_iter().map(|f| format!("/remote/work/app/.lico/images/{}", f.name)).collect())
    });
    assert_eq!(upload_calls, 1, "both images uploaded in one SSH batch");
    assert_eq!(
        first.wire_text.as_deref(),
        Some(&format!(
            "check [image_00000001: /remote/work/app/.lico/images/{}] and [image_00000002: /remote/work/app/.lico/images/{}]",
            s1.path.file_name().unwrap().to_string_lossy(),
            s2.path.file_name().unwrap().to_string_lossy(),
        )[..])
    );

    // Second turn mentioning [image_00000001] uses cached remote path with zero SSH calls.
    let second = resolve_for_input_with(&shared, &sid, "again [image_00000001]", |_host, _files| {
        upload_calls += 1;
        Err("should_not_be_called")
    });
    assert_eq!(upload_calls, 1, "cached remote path must not re-upload");
    assert_eq!(
        second.wire_text.as_deref(),
        Some("/remote/work/app/.lico/images/image_00000001.png")
            .map(|p| format!("again [image_00000001: {p}]"))
            .as_deref()
    );
}

#[test]
fn local_vision_loads_inline_images_capped_and_text_only_local_keeps_paths_only() {
    let (shared, dir) = temp_world("local_vision");
    let project = dir.join("proj");
    std::fs::create_dir_all(&project).unwrap();
    let img_dir = project.join(".lico/images");
    let mut tokens = Vec::new();
    for _ in 0..5 {
        tokens.push(save_image_bytes(&valid_1x1_png(), &img_dir).unwrap().token);
    }
    let prompt = format!("all: {} {} {} {} {} and repeat {}", tokens[0], tokens[1], tokens[2], tokens[3], tokens[4], tokens[0]);

    // Build two sessions directly with provider == "local" (vision=true vs vision=false).
    let make_local = |sid: &str, vision: Option<bool>| {
        let mut target = Target::simple("127.0.0.1:11434".parse().unwrap(), Api::OpenAi, "qwen-vl");
        target.vision = vision;
        let mut s = crate::session::Session::new(sid.into(), false, &shared.cfg.log_dir, 100, 100);
        s.provider = "local";
        s.settings.cwd = Some(project.to_string_lossy().into_owned());
        s.settings.target = Some(target);
        shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s)));
    };
    make_local("s-vis-on", Some(true));
    make_local("s-vis-off", Some(false));

    let on = resolve_for_input(&shared, "s-vis-on", &prompt);
    assert!(on.wire_text.as_deref().unwrap().contains("[image_00000005: "));
    assert_eq!(on.local_images.len(), LOCAL_MAX_IMAGES, "vision=true loads up to LOCAL_MAX_IMAGES (4) unique images");
    assert_eq!(on.local_images[0].mime, "image/png");

    let off = resolve_for_input(&shared, "s-vis-off", &prompt);
    assert!(off.wire_text.as_deref().unwrap().contains("[image_00000001: "));
    assert!(off.local_images.is_empty(), "vision=false must pass expanded paths without inline images");

    // Verify full `input::send` dispatch for both local vision=true and vision=false sessions:
    // vision=false must NOT fail with `attachment_unsupported`, and both keep `[image_NNNNNNNN]` clean in transcript.
    let log_on = Arc::new(Mutex::new(CaptureLog::default()));
    let log_off = Arc::new(Mutex::new(CaptureLog::default()));
    {
        let f_on = crate::core::find(&shared, "s-vis-on").unwrap();
        let mut s = f_on.lock().unwrap();
        s.state = crate::session::State::Running;
        s.driver = Some(Box::new(CaptureLink { takes_images: true, log: log_on.clone() }));
    }
    {
        let f_off = crate::core::find(&shared, "s-vis-off").unwrap();
        let mut s = f_off.lock().unwrap();
        s.state = crate::session::State::Running;
        s.driver = Some(Box::new(CaptureLink { takes_images: false, log: log_off.clone() }));
    }
    crate::input::send(&shared, "s-vis-on", Some(1), "r-on", "Inspect [image_00000001]", Origin::Person, None).unwrap();
    crate::input::send(&shared, "s-vis-off", Some(1), "r-off", "Inspect [image_00000001]", Origin::Person, None).unwrap();
    assert_eq!(log_on.lock().unwrap().image_counts, vec![1]);
    assert_eq!(log_off.lock().unwrap().image_counts, vec![0]);
    assert!(log_off.lock().unwrap().texts[0].contains("[image_00000001: "));
}
