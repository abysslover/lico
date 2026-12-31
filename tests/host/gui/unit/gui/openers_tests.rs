use super::*;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("lico_openers_test_{tag}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn default_route_classifies_markdown_preview_and_fallbacks() {
    assert_eq!(default_route("README.md", false), OpenRoute::MarkdownHere);
    assert_eq!(default_route("NOTES.MARKDOWN", true), OpenRoute::MarkdownHere);
    for name in [
        "doc.pdf", "a.png", "b.jpg", "c.jpeg", "d.webp", "e.gif", "f.svg", "g.avif", "h.bmp", "i.ico", "v.mp4", "v.webm", "v.mkv", "v.mov", "s.mp3", "s.wav", "s.ogg", "s.flac", "s.m4a", "t.csv", "t.tsv", "j.json", "j.jsonl", "m.glb", "m.gltf", "m.obj", "m.stl",
    ] {
        assert_eq!(default_route(name, false), OpenRoute::Preview, "local {name}");
        assert_eq!(default_route(name, true), OpenRoute::Preview, "remote {name}");
    }
    assert_eq!(default_route("notes.txt", true), OpenRoute::TextHere);
    assert_eq!(default_route("archive.zip", false), OpenRoute::System);
    assert_eq!(default_route("Makefile", false), OpenRoute::System);
    assert_eq!(default_route(".env", false), OpenRoute::System);
}

#[test]
fn parse_supports_comments_sections_quoted_cmds_and_overrides() {
    let raw = r#"
# user opener rules
[openers]
pdf = "system" # open pdfs externally
.STL = 'preview'
txt = "text"
glb = "cmd \"/opt/My Viewer/view\" --file %f --dark"
obj = 'cmd viewer --once'
"#;
    let openers = parse(raw).unwrap();
    assert_eq!(openers.resolve("report.pdf", false), OpenRoute::System);
    assert_eq!(openers.resolve("part.stl", false), OpenRoute::Preview);
    assert_eq!(openers.resolve("notes.txt", false), OpenRoute::TextHere);
    assert_eq!(openers.resolve("image.png", false), OpenRoute::Preview);
    let OpenRoute::Custom(glb_argv) = openers.resolve("scene.glb", false) else {
        panic!("expected custom route for glb");
    };
    assert_eq!(glb_argv, vec!["/opt/My Viewer/view", "--file", "%f", "--dark"]);
    let (prog, args) = build_command(&glb_argv, "/var/samples/a;rm -rf /;.glb").unwrap();
    assert_eq!(prog, "/opt/My Viewer/view");
    assert_eq!(args, vec!["--file", "/var/samples/a;rm -rf /;.glb", "--dark"]);

    let OpenRoute::Custom(obj_argv) = openers.resolve("mesh.obj", false) else {
        panic!("expected custom route for obj");
    };
    let (prog2, args2) = build_command(&obj_argv, "/var/samples/my mesh.obj").unwrap();
    assert_eq!(prog2, "viewer");
    assert_eq!(args2, vec!["--once", "/var/samples/my mesh.obj"]);
}

#[test]
fn parse_rejects_bad_sections_keys_and_unterminated_quotes() {
    assert!(parse("[other]\npdf = \"preview\"").is_err());
    assert!(parse("bad/ext = \"preview\"").is_err());
    assert!(parse("pdf = \"unknown\"").is_err());
    assert!(parse("pdf = \"cmd \"").is_err());
    assert!(parse("pdf = 'cmd \"unterminated'").is_err());
    assert!(parse("pdf = unquoted").is_err());
    assert!(parse("pdf = \"preview").is_err());
}

#[test]
fn load_from_handles_missing_valid_oversized_and_symlink_files() {
    let dir = temp_dir("io");
    let missing = dir.join("missing.toml");
    assert_eq!(load_from(&missing).unwrap(), None);

    let valid = dir.join("openers.toml");
    fs::write(&valid, "csv = \"system\"\n").unwrap();
    let loaded = load_from(&valid).unwrap().unwrap();
    assert_eq!(loaded.resolve("data.csv", false), OpenRoute::System);

    let huge = dir.join("huge.toml");
    fs::write(&huge, "x".repeat((MAX_OPENERS_BYTES + 1) as usize)).unwrap();
    assert!(load_from(&huge).is_err());

    #[cfg(unix)]
    {
        let link = dir.join("link.toml");
        std::os::unix::fs::symlink(&valid, &link).unwrap();
        assert!(load_from(&link).is_err());
    }

    let _ = fs::remove_dir_all(&dir);
}
