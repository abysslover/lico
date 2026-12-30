//! Unit tests for `project_images`: `.lico/images/` layout, permissions, `.gitignore`, symlink refusal, monotonic IDs, verbatim stream copy, and token parsing/expansion.

use super::*;
use crate::handoff::{mode_of, usual_umask, Scratch};

fn minimal_png() -> Vec<u8> {
    // Valid PNG magic + IHDR header bytes (enough for magic-header storage without decoding).
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    out
}

fn minimal_jpeg() -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0xFF, 0xD9]
}

fn minimal_webp() -> Vec<u8> {
    b"RIFF\x10\x00\x00\x00WEBPVP8 \x00\x00\x00\x00".to_vec()
}

fn minimal_gif() -> Vec<u8> {
    b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".to_vec()
}

#[test]
fn project_layout_permissions_gitignore_and_monotonic_ids() {
    let _u = usual_umask();
    let s = Scratch::new("proj-img-layout");
    let project = s.0.join("repo");
    std::fs::create_dir_all(&project).unwrap();
    let dir = project_images_dir(Some(project.to_str().unwrap()), None).unwrap();
    assert_eq!(dir, project.join(".lico/images"));

    let first = save_image_bytes(&minimal_png(), &dir).unwrap();
    let second = save_image_bytes(&minimal_jpeg(), &dir).unwrap();
    let third = save_image_bytes(&minimal_webp(), &dir).unwrap();
    let fourth = save_image_bytes(&minimal_gif(), &dir).unwrap();

    assert_eq!((first.id, first.token.as_str(), first.ext), (1, "[image_00000001]", "png"));
    assert_eq!((second.id, second.token.as_str(), second.ext), (2, "[image_00000002]", "jpg"));
    assert_eq!((third.id, third.token.as_str(), third.ext), (3, "[image_00000003]", "webp"));
    assert_eq!((fourth.id, fourth.token.as_str(), fourth.ext), (4, "[image_00000004]", "gif"));

    assert_eq!(mode_of(&project.join(".lico")), 0o755);
    assert_eq!(mode_of(&dir), 0o700);
    assert_eq!(mode_of(&first.path), 0o600);
    assert_eq!(mode_of(&dir.join(".gitignore")), 0o600);
    let ignore = std::fs::read_to_string(dir.join(".gitignore")).unwrap();
    assert!(ignore.lines().any(|l| l == "*"), "gitignore must ignore all files: {ignore:?}");

    let thumbs = ensure_thumbs_dir(&dir).unwrap();
    assert_eq!(mode_of(&thumbs), 0o700);
    assert_eq!(thumb_path_for(&second.path), Some(thumbs.join("image_00000002.png")));
}

#[test]
fn verbatim_stream_copy_preserves_exact_bytes_and_skips_existing_ids() {
    let s = Scratch::new("proj-img-copy");
    let dir = s.0.join("proj/.lico/images");
    std::fs::create_dir_all(s.0.join("proj")).unwrap();

    // Create a large synthetic payload (> 256 KiB across multiple 64 KiB copy buffers) with PNG header.
    let mut big = minimal_png();
    big.resize(300 * 1024, 0x5A);
    let src = s.0.join("original_huge.png");
    std::fs::write(&src, &big).unwrap();

    // Pre-populate image_00000001.jpg directly on disk to simulate another window beating us.
    ensure_images_dir(&dir).unwrap();
    std::fs::write(dir.join("image_00000001.jpg"), minimal_jpeg()).unwrap();

    let saved = copy_image_file(&src, &dir).unwrap();
    assert_eq!(saved.id, 2, "must skip id 1 taken by another extension/window");
    assert_eq!(saved.ext, "png");
    assert_eq!(saved.size, big.len() as u64);
    assert_eq!(std::fs::read(&saved.path).unwrap(), big, "bytes must be copied verbatim with zero downscale");

    // Non-image files are rejected and leave no temp files behind.
    let bogus = s.0.join("notes.txt");
    std::fs::write(&bogus, b"hello world not an image").unwrap();
    assert!(copy_image_file(&bogus, &dir).is_err());
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "no temp files left behind: {leftovers:?}");
}

#[test]
fn symlink_in_store_or_resolved_token_is_refused() {
    let s = Scratch::new("proj-img-symlink");
    let project = s.0.join("proj");
    let real_target = s.0.join("elsewhere");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&real_target).unwrap();
    std::os::unix::fs::symlink(&real_target, project.join(".lico")).unwrap();

    let dir = project.join(".lico/images");
    assert!(ensure_images_dir(&dir).is_err(), "symlink at .lico must be refused");

    // Symlink placed as image_00000005.png inside a real store must not resolve.
    let store = s.0.join("real/.lico/images");
    std::fs::create_dir_all(s.0.join("real")).unwrap();
    ensure_images_dir(&store).unwrap();
    let outside = s.0.join("secret.png");
    std::fs::write(&outside, minimal_png()).unwrap();
    std::os::unix::fs::symlink(&outside, store.join("image_00000005.png")).unwrap();
    assert_eq!(resolve_token(&store, 5), None, "symlinked image token must not resolve");
}

#[test]
fn fallbacks_and_ssh_remote_helpers_match_spec() {
    let state = Path::new("/work/state");
    // Worktree shares parent repo root.
    assert_eq!(
        session_images_dir(state, "s1234", Some("/work/repo/wt1"), Some("/work/repo"), None),
        PathBuf::from("/work/repo/.lico/images")
    );
    // Scratch session without cwd falls back to <state>/images/<session>.
    assert_eq!(
        session_images_dir(state, "s1234", None, None, None),
        PathBuf::from("/work/state/images/s1234")
    );
    // SSH session uses local mirror under <state>/images/ssh/<host>/<session>.
    assert_eq!(
        session_images_dir(state, "s1234", Some("/remote/proj"), None, Some("build-box")),
        PathBuf::from("/work/state/images/ssh/build-box/s1234")
    );
    // Remote path helpers.
    assert_eq!(
        remote_images_dir(Some("/remote/proj/"), None).as_deref(),
        Some("/remote/proj/.lico/images")
    );
    assert_eq!(
        remote_image_path("/remote/proj", 7, "png").as_deref(),
        Some("/remote/proj/.lico/images/image_00000007.png")
    );
    assert_eq!(remote_image_path("relative/proj", 7, "png"), None);
    assert_eq!(remote_image_path("/remote/proj", 0, "png"), None);

    // Remote cache roundtrip.
    let s = Scratch::new("proj-img-remote-cache");
    let mirror = s.0.join("ssh/box/s1");
    write_remote_path(&mirror, 3, "/remote/proj/.lico/images/image_00000003.png").unwrap();
    assert_eq!(
        read_remote_path(&mirror, 3).as_deref(),
        Some("/remote/proj/.lico/images/image_00000003.png")
    );
}

#[test]
fn token_parsing_and_inline_expansion_handle_utf8_and_preserve_order() {
    assert_eq!(parse_token_id("[image_00000001]"), Some(1));
    assert_eq!(parse_token_id("[image_99999999]"), Some(99_999_999));
    assert_eq!(parse_token_id("[image_00000000]"), None);
    assert_eq!(parse_token_id("[image_0000001]"), None);
    assert_eq!(parse_token_id("[image_00000001: /a.png]"), None);
    assert_eq!(parse_token_id("[image_0000000a]"), None);

    let input = "비교 [image_00000002] 와 [image_00000001] 그리고 없는 [image_00000099] 및 [image_123]";
    let spans = parse_tokens(input);
    assert_eq!(spans.iter().map(|s| s.id).collect::<Vec<_>>(), vec![2, 1, 99]);

    let (expanded, resolved) = expand_tokens_with(input, |id| match id {
        1 => Some("/work/p/.lico/images/image_00000001.png".into()),
        2 => Some("/work/p/.lico/images/image_00000002.jpg".into()),
        _ => None,
    });
    assert_eq!(
        expanded,
        "비교 [image_00000002: /work/p/.lico/images/image_00000002.jpg] 와 [image_00000001: /work/p/.lico/images/image_00000001.png] 그리고 없는 [image_00000099] 및 [image_123]"
    );
    assert_eq!(
        resolved,
        vec![
            (2, "/work/p/.lico/images/image_00000002.jpg".to_string()),
            (1, "/work/p/.lico/images/image_00000001.png".to_string()),
        ]
    );
    // Running expand a second time is idempotent on already-expanded tokens (`1` and `2` do not re-match).
    let (again, second_resolved) = expand_tokens_with(&expanded, |id| match id {
        1 | 2 => Some("/should/not/match".into()),
        _ => None,
    });
    assert_eq!(again, expanded);
    assert!(second_resolved.is_empty());
}
