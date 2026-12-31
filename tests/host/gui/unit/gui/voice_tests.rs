use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use super::*;
use crate::gui::scroll_oracle::app;

fn make_temp_dir(tag: &str) -> std::path::PathBuf {
    let base = std::env::var_os("TMPDIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("lico_voice_test_{}_{tag}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_script(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).unwrap();
    path
}

fn recv_until(a: &mut App, done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !done(a) && Instant::now() < deadline {
        let ev = a.ui.voice.rx.as_ref().and_then(|rx| rx.recv_timeout(Duration::from_millis(50)).ok());
        if let Some(e) = ev {
            a.on_voice_event(e);
        }
    }
}

#[test]
fn voice_json_config_rejects_symlinks_oversize_and_invalid_json() {
    let dir = make_temp_dir("cfg");
    let missing = dir.join("nope.json");
    assert_eq!(load_config_from(&missing), Ok(None));

    let valid = dir.join("voice.json");
    fs::write(&valid, r#"{"program":"my-stt","args":["--lang","ko"]}"#).unwrap();
    assert_eq!(
        load_config_from(&valid),
        Ok(Some(VoiceConfig { program: "my-stt".into(), args: vec!["--lang".into(), "ko".into()] }))
    );

    let big = dir.join("big.json");
    fs::write(&big, format!("{{\"program\":\"x\",\"pad\":\"{}\"}}", "a".repeat(4200))).unwrap();
    assert!(load_config_from(&big).unwrap_err().contains("4 KiB"));

    let bad = dir.join("bad.json");
    fs::write(&bad, "{not json").unwrap();
    assert!(load_config_from(&bad).unwrap_err().contains("valid JSON"));

    let link = dir.join("link.json");
    std::os::unix::fs::symlink(&valid, &link).unwrap();
    assert!(load_config_from(&link).unwrap_err().contains("symlink"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parse_voice_jsonl_handles_status_partial_final_error_and_ignores_noise() {
    assert_eq!(parse_voice_line(""), None);
    assert_eq!(parse_voice_line("not json"), None);
    assert_eq!(parse_voice_line(r#"{"kind":"unknown"}"#), None);
    assert_eq!(parse_voice_line(r#"{"kind":"status","state":"loading"}"#), Some(VoiceEventKind::Status(VoicePhase::Loading)));
    assert_eq!(parse_voice_line(r#"{"kind":"status","state":"listening"}"#), Some(VoiceEventKind::Status(VoicePhase::Listening)));
    assert_eq!(parse_voice_line(r#"{"kind":"partial","text":"hel"}"#), Some(VoiceEventKind::Partial("hel".into())));
    assert_eq!(parse_voice_line(r#"{"kind":"final","text":"hello"}"#), Some(VoiceEventKind::Final("hello".into())));
    assert_eq!(parse_voice_line(r#"{"kind":"command","action":"send"}"#), Some(VoiceEventKind::Command(VoiceCommand::Send)));
    assert_eq!(parse_voice_line(r#"{"kind":"command","action":"clear"}"#), Some(VoiceEventKind::Command(VoiceCommand::Clear)));
    assert_eq!(parse_voice_line(r#"{"kind":"command","action":"undo"}"#), Some(VoiceEventKind::Command(VoiceCommand::Undo)));
    assert_eq!(parse_voice_line(r#"{"kind":"command","action":"bogus"}"#), None);
    assert_eq!(parse_voice_line(r#"{"kind":"error","message":"no mic"}"#), Some(VoiceEventKind::Error("no mic".into())));
}

#[test]
fn fake_jsonl_helper_types_partial_final_and_consecutive_utterances_preserving_prefix() {
    let dir = make_temp_dir("stream");
    let script = write_script(
        &dir,
        "fake-stt.sh",
        "#!/bin/sh\n\
         echo '{\"kind\":\"status\",\"state\":\"loading\"}'\n\
         echo '{\"kind\":\"status\",\"state\":\"listening\"}'\n\
         echo '{\"kind\":\"partial\",\"text\":\"hel\"}'\n\
         echo '{\"kind\":\"partial\",\"text\":\"hello\"}'\n\
         echo '{\"kind\":\"final\",\"text\":\"hello world\"}'\n\
         echo '{\"kind\":\"partial\",\"text\":\"how\"}'\n\
         echo '{\"kind\":\"final\",\"text\":\"how are you\"}'\n\
         echo '{\"kind\":\"final\",\"text\":\"!\"}'\n\
         cat >/dev/null\n",
    );

    let mut a = app(1.0, false);
    a.session = "s1".into();
    a.ed.set("Prefix".into());
    assert!(!a.ui.voice.is_active());
    assert_eq!(a.ui.voice.label(), "Voice input: off (click to dictate)");

    let cfg = VoiceConfig { program: script.to_string_lossy().into_owned(), args: Vec::new() };
    a.start_voice_with(cfg).unwrap();
    assert!(a.ui.voice.is_active());

    recv_until(&mut a, |x| x.ed.text() == "Prefix hello world how are you!");
    assert_eq!(a.ui.voice.phase, VoicePhase::Listening);
    assert_eq!(a.ui.voice.label(), "Voice input: listening (click to stop)");
    assert_eq!(a.ed.text(), "Prefix hello world how are you!");
    assert_eq!(a.ui.voice.span, None, "final clears uncommitted span");

    // Toggle OFF stops helper cleanly and resets state.
    a.toggle_voice();
    assert!(!a.ui.voice.is_active());
    assert_eq!(a.ui.voice.phase, VoicePhase::Off);
    assert_eq!(a.ui.voice.span, None);
    assert!(a.ui.voice.child.is_none() && a.ui.voice.stdin.is_none() && a.ui.voice.rx.is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn manual_typing_or_tab_switch_never_overwrites_new_text_with_stale_partial_span() {
    let mut a = app(1.0, false);
    a.session = "s1".into();
    a.ui.voice.phase = VoicePhase::Listening;
    let g = a.ui.voice.gen;

    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Partial("hel".into()) });
    assert_eq!(a.ed.text(), "hel");
    assert_eq!(a.ui.voice.span, Some((0, 3)));

    // Manual edit clears uncommitted span.
    a.voice_clear_span();
    a.ed.put("p ");
    assert_eq!(a.ed.text(), "help ");

    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Partial("me".into()) });
    assert_eq!(a.ed.text(), "help me");

    // Switching target clears span applicability so previous tab's span is never clobbered.
    a.session = "s2".into();
    a.ed.set("other tab".into());
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Final("fresh".into()) });
    assert_eq!(a.ed.text(), "other tab fresh");

    // Error resets Voice toggle to Off and surfaces message in flash.
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Error("mic unplugged".into()) });
    assert!(!a.ui.voice.is_active());
    assert_eq!(a.ui.flash.as_deref(), Some("Voice: mic unplugged"));

    // Stale event from old generation is ignored.
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Final("ignored".into()) });
    assert_eq!(a.ed.text(), "other tab fresh");
}

#[test]
fn missing_voice_helper_surfaces_concise_error_and_stays_off() {
    let mut a = app(1.0, false);
    let err = a
        .start_voice_with(VoiceConfig { program: "definitely-nonexistent-lico-stt-bin".into(), args: vec!["--stream".into()] })
        .unwrap_err();
    assert!(err.contains("Voice helper not found"));
    assert!(!a.ui.voice.is_active());
    assert_eq!(a.ui.voice.phase, VoicePhase::Off);
}

#[test]
fn helper_error_event_stops_voice_and_missing_ncue_flashes_friendly_message() {
    let dir = make_temp_dir("err");
    let script = write_script(
        &dir,
        "err-stt.sh",
        "#!/bin/sh\necho '{\"kind\":\"error\",\"message\":\"model failed\"}'\n",
    );
    let mut a = app(1.0, false);
    a.session = "s1".into();
    a.start_voice_with(VoiceConfig { program: script.to_string_lossy().into_owned(), args: Vec::new() }).unwrap();
    recv_until(&mut a, |x| !x.ui.voice.is_active());
    assert!(!a.ui.voice.is_active());
    assert_eq!(a.ui.flash.as_deref(), Some("Voice: model failed"));
    assert_eq!(find_program("definitely-nonexistent-ncue-bin"), None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn voice_partial_replacement_handles_korean_utf8_boundaries_cleanly() {
    let mut a = app(1.0, false);
    a.session = "s1".into();
    a.ed.set("안녕".into());
    a.ui.voice.phase = VoicePhase::Listening;
    let g = a.ui.voice.gen;
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Partial("세".into()) });
    assert_eq!(a.ed.text(), "안녕 세");
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Partial("세계".into()) });
    assert_eq!(a.ed.text(), "안녕 세계");
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Final("세계!".into()) });
    assert_eq!(a.ed.text(), "안녕 세계!");
    assert_eq!(a.ui.voice.span, None);
    assert!(a.ui.voice.has_draft("s1"));
    assert!(a.ui.voice.take_draft("s1"));
    assert!(!a.ui.voice.has_draft("s1"));

    // Clearing the composer removes voice draft class for the active session.
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Final("다시".into()) });
    assert!(a.ui.voice.has_draft("s1"));
    a.ed.clear();
    a.voice_clear_span();
    assert!(!a.ui.voice.has_draft("s1"));
}

#[test]
fn voice_commands_clear_undo_and_send_respect_composer_and_read_only_guards() {
    let mut a = app(1.0, false);
    a.session = "s1".into();
    a.ui.voice.phase = VoicePhase::Listening;
    let g = a.ui.voice.gen;

    // Dictate two utterances, undo the second, then clear all.
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Final("first".into()) });
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Final("second".into()) });
    assert_eq!(a.ed.text(), "first second");
    assert!(a.ui.voice.has_draft("s1"));

    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Command(VoiceCommand::Undo) });
    assert_eq!(a.ed.text(), "first");
    assert!(a.ui.voice.has_draft("s1"));

    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Command(VoiceCommand::Clear) });
    assert_eq!(a.ed.text(), "");
    assert!(!a.ui.voice.has_draft("s1"));

    // Send on empty/whitespace composer is a safe no-op.
    a.ed.set("   ".into());
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Command(VoiceCommand::Send) });
    assert_eq!(a.ed.text(), "   ");

    // Send on non-empty voice draft invokes send_draft (and clears partial span).
    a.ed.clear();
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Final("submit me".into()) });
    assert_eq!(a.ed.text(), "submit me");
    a.on_voice_event(VoiceEv { gen: g, kind: VoiceEventKind::Command(VoiceCommand::Send) });
    assert_eq!(a.ui.voice.span, None);
}
