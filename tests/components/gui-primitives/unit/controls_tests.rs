use super::*;

#[test]
fn file_spot_edit_and_save_are_distinct_variants() {
    assert_ne!(FileSpot::Edit, FileSpot::Save);
    assert_ne!(FileSpot::Edit, FileSpot::Shape);
    assert_ne!(FileSpot::Save, FileSpot::Back);
    assert_eq!(FileSpot::Edit, FileSpot::Edit);
    assert_eq!(FileSpot::Save, FileSpot::Save);
}

#[test]
fn dressed_cache_holds_over_600_entries_without_evicting_labels() {
    let mut fs = FontSystem::new();
    let mut controls = Controls::default();
    controls.begin(1.0, FONT_PX);
    let _ = controls.width(&mut fs, "keep-label");
    let dress = Dress { bold: true, italic: false, large: 100 };
    for i in 0..700 {
        let piece = format!("piece-{i}");
        let _ = controls.dressed_width(&mut fs, &piece, dress);
    }
    let shapes_after_fill = controls.shapes;
    controls.begin(1.0, FONT_PX);
    assert_eq!(controls.labels.len(), 1);
    assert_eq!(controls.dressed_count, 700);
    let _ = controls.width(&mut fs, "keep-label");
    let _ = controls.dressed_width(&mut fs, "piece-42", dress);
    assert_eq!(controls.shapes, shapes_after_fill, "cache hit must not re-shape");
}

#[test]
fn dressed_and_labels_evict_independently_and_clear_on_scale_change() {
    let mut fs = FontSystem::new();
    let mut controls = Controls::default();
    controls.begin(1.0, FONT_PX);
    let dress = Dress { bold: false, italic: true, large: 100 };
    let _ = controls.dressed_width(&mut fs, "keep-dressed", dress);
    for i in 0..=LABELS_CAP {
        let _ = controls.written(&mut fs, &format!("lbl-{i}"));
    }
    controls.begin(1.0, FONT_PX);
    assert!(controls.labels.is_empty(), "labels over cap should clear");
    assert_eq!(controls.dressed_count, 1, "dressed cache must survive labels eviction");
    controls.begin(2.0, FONT_PX);
    assert_eq!(controls.dressed_count, 0, "scale change must clear dressed cache");
}

#[test]
fn draw_dressed_matches_dressed_width_and_pixels() {
    let mut fs = FontSystem::new();
    let mut swash = SwashCache::new();
    let mut c1 = Controls::default();
    let mut c2 = Controls::default();
    c1.begin(1.0, FONT_PX);
    c2.begin(1.0, FONT_PX);
    let (w, h) = (160, 40);
    let mut buf1 = vec![0xFF10_141A; w * h];
    let mut buf2 = vec![0xFF10_141A; w * h];
    let dress = Dress { bold: true, italic: false, large: 115 };
    let ink = Color::rgb(0xE8, 0xEC, 0xF2);
    let expected_w = c1.dressed_width(&mut fs, "Heading", dress);
    c1.dressed(&mut fs, &mut swash, &mut buf1, w, h, 4.0, 4.0, 150, "Heading", dress, ink);
    let got_w = c2.draw_dressed(&mut fs, &mut swash, &mut buf2, w, h, 4.0, 4.0, 150, "Heading", dress, ink);
    assert!((got_w - expected_w).abs() < 0.01);
    assert_eq!(buf1, buf2);
    assert_eq!(c2.shapes, 1, "draw_dressed should shape once");
}
