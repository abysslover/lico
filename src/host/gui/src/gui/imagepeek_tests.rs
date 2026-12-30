//! Slice 5 unit tests for `imagepeek`: Tier-2 LRU cache (8 entries / 4 MiB RGB cap),
//! `.thumbs/` lazy generation, 0-decode metadata fallback (WebP/GIF), dual positioning (above editor & beside transcript),
//! and live editor `[image_NNNNNNNN]` hover preview.

use super::*;
use crate::gui::scroll_oracle::app;
use crate::gui::ui::Row;

const W: usize = 1200;
const H: usize = 800;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_imagepeek_{tag}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// Minimal valid 24-bit RGB PNG (stored zlib blocks) so `lico_frame` decodes it cleanly without extra test deps.
fn make_png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc32(&out[start..]).to_be_bytes());
    }
    let mut raw = Vec::with_capacity((h as usize) * (1 + (w as usize) * 3));
    for _ in 0..h {
        raw.push(0); // filter None
        for _ in 0..w {
            raw.extend_from_slice(&rgb);
        }
    }
    // Uncompressed zlib stream (single or chunked stored blocks <= 65535 bytes).
    let mut zlib = vec![0x78, 0x01];
    let mut pos = 0;
    while pos < raw.len() {
        let take = (raw.len() - pos).min(65535);
        let last = u8::from(pos + take == raw.len());
        zlib.push(last);
        let len = take as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + take]);
        pos += take;
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in &raw {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());

    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Valid WebP VP8X container header with arbitrary dimensions (triggers 0-decode metadata fallback).
fn make_webp(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(30);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(b"VP8X");
    out.extend_from_slice(&10u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    let (wm, hm) = (w - 1, h - 1);
    out.extend_from_slice(&[wm as u8, (wm >> 8) as u8, (wm >> 16) as u8]);
    out.extend_from_slice(&[hm as u8, (hm >> 8) as u8, (hm >> 16) as u8]);
    out
}

fn fake_key(name: &str) -> CacheKey {
    CacheKey { path: PathBuf::from(name), mtime: (1, 0), len: 100, room: (200, 200) }
}

fn fake_view(rgb_bytes: usize) -> PeekContent {
    PeekContent::Image(View { rgb: vec![42u8; rgb_bytes], width: 10, height: 10, whole: (100, 100), bytes: 1000 })
}

#[test]
fn lru_cache_evicts_past_entry_cap_and_refreshes_recency_on_get() {
    let mut cache = PeekCache::default();
    for i in 0..CACHE_MAX_ENTRIES {
        cache.insert(fake_key(&format!("img_{i}.png")), fake_view(1024));
    }
    assert_eq!(cache.len(), CACHE_MAX_ENTRIES);
    assert_eq!(cache.total_bytes(), CACHE_MAX_ENTRIES * 1024);

    // Touch img_0 so img_1 becomes the LRU victim.
    assert!(cache.get(&fake_key("img_0.png")).is_some());
    cache.insert(fake_key("img_8.png"), fake_view(1024));
    assert_eq!(cache.len(), CACHE_MAX_ENTRIES);
    assert!(cache.get(&fake_key("img_0.png")).is_some(), "touched entry survives");
    assert!(cache.get(&fake_key("img_1.png")).is_none(), "least-recently-used entry was evicted");
    assert!(cache.get(&fake_key("img_8.png")).is_some(), "newest entry is present");
}

#[test]
fn lru_cache_enforces_four_mib_rgb_byte_cap() {
    let mut cache = PeekCache::default();
    let one_point_five_mib = 1536 * 1024;
    cache.insert(fake_key("a.png"), fake_view(one_point_five_mib));
    cache.insert(fake_key("b.png"), fake_view(one_point_five_mib));
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.total_bytes(), 3 * 1024 * 1024);

    // Inserting another 1.5 MiB pushes over 4 MiB -> evicts `a.png`.
    cache.insert(fake_key("c.png"), fake_view(one_point_five_mib));
    assert_eq!(cache.len(), 2);
    assert!(cache.total_bytes() <= CACHE_MAX_BYTES);
    assert!(cache.get(&fake_key("a.png")).is_none());
    assert!(cache.get(&fake_key("b.png")).is_some());
    assert!(cache.get(&fake_key("c.png")).is_some());

    // A single entry exceeding CACHE_MAX_BYTES is never cached.
    cache.insert(fake_key("huge.png"), fake_view(CACHE_MAX_BYTES + 1));
    assert!(cache.get(&fake_key("huge.png")).is_none());
    assert!(cache.total_bytes() <= CACHE_MAX_BYTES);
}

#[test]
fn load_peek_decodes_png_creates_thumb_sidecar_and_falls_back_to_meta_for_webp() {
    let dir = temp_dir("load");
    let images_dir = dir.join(".lico/images");
    project_images::ensure_images_dir(&images_dir).unwrap();

    // Real PNG -> decoded image + lazy .thumbs/ sidecar created.
    let png = make_png(64, 48, [0x20, 0x80, 0xE0]);
    let saved_png = project_images::save_image_bytes(&png, &images_dir).unwrap();
    let thumb = project_images::thumb_path_for(&saved_png.path).unwrap();
    assert!(!thumb.exists());
    match load_peek(&saved_png.path, (200, 200)).expect("png peek") {
        PeekContent::Image(v) => {
            assert_eq!(v.whole, (64, 48));
            assert_eq!((v.width, v.height), (64, 48));
        }
        other => panic!("expected decoded image, got {other:?}"),
    }
    assert!(thumb.exists(), "lazy .thumbs/ sidecar generated on first hover");

    // WebP -> 0-decode metadata fallback card with probed dimensions & Click to open.
    let webp = make_webp(4096, 2160);
    let saved_webp = project_images::save_image_bytes(&webp, &images_dir).unwrap();
    match load_peek(&saved_webp.path, (200, 200)).expect("webp meta fallback") {
        PeekContent::Meta { name, dims, bytes } => {
            assert_eq!(name, "image_00000002.webp");
            assert_eq!(dims, Some((4096, 2160)));
            assert_eq!(bytes, webp.len() as u64);
            let line = meta_caption(&name, dims, bytes);
            assert!(line.contains("4096x2160") && line.contains("Click to open"), "{line}");
        }
        other => panic!("expected metadata fallback for WebP, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn positioning_places_editor_peek_above_anchor_and_transcript_peek_beside_name() {
    let bounds = [100.0, 50.0, 1100.0, 750.0];
    let anchor = [200.0, 700.0, 340.0, 720.0];
    let (x, y) = above_editor(anchor, (300.0, 200.0), 4.0, bounds);
    assert_eq!(x, 200.0);
    assert!(y + 200.0 <= anchor[1] - 4.0 + 0.1, "popup sits cleanly above the input box: y={y}");

    // Transcript link near top pops below; near bottom pops above.
    let top_link = [200.0, 80.0, 340.0, 100.0];
    let (_, below_y) = beside(top_link, (300.0, 200.0), 4.0, bounds);
    assert_eq!(below_y, 104.0);
    let (_, above_y) = beside(anchor, (300.0, 200.0), 4.0, bounds);
    assert!(above_y + 200.0 <= anchor[1], "flipped above when no room below");
}

#[test]
fn editor_token_hover_resolves_renders_above_input_box_and_caches_for_repeat_hover() {
    let dir = temp_dir("editor_hover");
    let images_dir = dir.join(".lico/images");
    let saved = project_images::save_image_bytes(&make_png(40, 30, [0xE0, 0x40, 0x40]), &images_dir).unwrap();

    let mut a = app(1.0, false);
    a.ui.rows = vec![Row {
        session: "session-s0".into(),
        provider: "claude".into(),
        account: "work".into(),
        state: "running".into(),
        cwd: dir.to_string_lossy().into(),
        ..Default::default()
    }];
    a.session = "session-s0".into();
    a.ed.set(format!("see {} now", saved.token));

    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    assert_eq!(a.ed.token_rects.len(), 1, "one editor token rect recorded");
    let tok_rect = a.ed.token_rects[0];
    assert!(tok_rect[2] > tok_rect[0] && tok_rect[3] > tok_rect[1]);

    // Move mouse over the editor token -> resolves path, activates hand cursor.
    a.ui.mouse = (((tok_rect[0] + tok_rect[2]) / 2.0) as f64, ((tok_rect[1] + tok_rect[3]) / 2.0) as f64);
    assert!(a.editor_token_moved(), "hovering editor token triggers repaint");
    assert!(a.ui.links.hand, "hand cursor shown over editor token");
    assert_eq!(a.ui.peek.editor_hover.as_ref().map(|(t, p, _)| (t.as_str(), p.as_path())), Some((saved.token.as_str(), saved.path.as_path())));

    // First compose computes room & sets peek.key; deliver loaded preview -> populates LRU cache & renders above input box.
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    let key = a.ui.peek.key.clone().expect("peek key computed");
    let answer = load_peek(&saved.path, key.room);
    a.on_image_peek(Peeked { path: saved.path.clone(), key, answer });
    assert_eq!(a.ui.peek.cache.len(), 1);
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    let peek_rect = a.ui.peek.rect.expect("popup drawn");
    assert!(peek_rect[3] <= tok_rect[1], "editor popup drawn above the input token: peek={peek_rect:?} tok={tok_rect:?}");
    let dump = a.image_peek_json();
    assert_eq!(dump["editor_token"], saved.token);
    assert_eq!(dump["cache_entries"], 1);
    assert!(dump["cache_bytes"].as_u64().unwrap_or(0) > 0);

    // Leaving clears hover & hand cursor; hovering again hits LRU cache immediately without spawning work.
    assert!(a.editor_token_left());
    assert!(!a.ui.links.hand && a.ui.peek.editor_hover.is_none());
    a.ui.mouse = (((tok_rect[0] + tok_rect[2]) / 2.0) as f64, ((tok_rect[1] + tok_rect[3]) / 2.0) as f64);
    assert!(a.editor_token_moved());
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    assert!(a.ui.peek.rect.is_some(), "repeat hover serves immediately from Tier-2 LRU cache");

    let _ = std::fs::remove_dir_all(dir);
}
