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

#[test]
fn md_fmt_all_ids_labels_and_file_spot_variant_are_unique_and_ordered() {
    use std::collections::HashSet;
    let expected = [
        (MdFmt::H1, "h1", "H1"),
        (MdFmt::H2, "h2", "H2"),
        (MdFmt::H3, "h3", "H3"),
        (MdFmt::Bold, "bold", "B"),
        (MdFmt::Italic, "italic", "I"),
        (MdFmt::Strike, "strike", "S"),
        (MdFmt::Code, "code", "</>"),
        (MdFmt::Quote, "quote", ">"),
        (MdFmt::Bullet, "bullet", "-"),
        (MdFmt::Ordered, "ordered", "1."),
        (MdFmt::Check, "check", "[x]"),
        (MdFmt::Link, "link", "Link"),
        (MdFmt::Rule, "rule", "---"),
        (MdFmt::Undo, "undo", "Undo"),
        (MdFmt::Redo, "redo", "Redo"),
    ];
    let mut ids = HashSet::new();
    let mut labels = HashSet::new();
    assert_eq!(MdFmt::ALL.len(), expected.len());
    for (got, (want, id, label)) in MdFmt::ALL.iter().copied().zip(expected) {
        assert_eq!(got, want);
        assert_eq!(got.id(), id);
        assert_eq!(got.label(), label);
        assert!(ids.insert(id), "duplicate id {id}");
        assert!(labels.insert(label), "duplicate label {label}");
        assert_eq!(FileSpot::Fmt(got), FileSpot::Fmt(want));
    }
    assert_ne!(FileSpot::Fmt(MdFmt::Bold), FileSpot::Fmt(MdFmt::Italic));
    assert_ne!(FileSpot::Fmt(MdFmt::Undo), FileSpot::Edit);
}

#[test]
fn switch_place_positions_knob_and_draw_switch_paints_track_and_knob() {
    let off = switch_place(60.0, 10.0, 30.0, 1.0, false);
    let on = switch_place(60.0, 10.0, 30.0, 1.0, true);
    assert_eq!(off.track, on.track);
    assert_eq!(off.hit, on.hit);
    assert!(off.hit[0] <= off.track[0] && off.hit[2] >= off.track[2]);
    assert!(off.hit[1] <= off.track[1] && off.hit[3] >= off.track[3]);
    assert!(off.knob[0] > off.track[0] && off.knob[2] < off.track[2]);
    assert!(on.knob[0] > off.knob[0] && on.knob[2] > off.knob[2]);
    assert!(on.knob[2] < on.track[2]);

    let (w, h) = (80, 40);
    let bg = 0xFF10_1418;
    let track = 0xFF3F_BF9F;
    let knob = 0xFFEC_F1F8;
    let mut buf = vec![bg; w * h];
    draw_switch(&mut buf, w, h, on, track, knob);
    let on_kc = ((on.knob[0] + on.knob[2]) * 0.5) as usize;
    let on_tc = (on.track[0] + 6.0) as usize;
    let cy = ((on.track[1] + on.track[3]) * 0.5) as usize;
    assert_eq!(buf[cy * w + on_kc], crate::theme::tone(knob));
    assert_eq!(buf[cy * w + on_tc], crate::theme::tone(track));
    assert_eq!(buf[0], bg);

    // Degenerate empty pill must be a no-op.
    let before = buf.clone();
    draw_pill(&mut buf, w, h, [10.0, 10.0, 10.0, 20.0], track);
    draw_pill(&mut buf, w, h, [10.0, 10.0, 20.0, 10.0], track);
    assert_eq!(buf, before);
}

#[test]
fn dressed_glyph_spans_handles_ascii_korean_and_heading_scale() {
    let mut fs = FontSystem::new();
    let mut controls = Controls::default();
    controls.begin(1.0, FONT_PX);

    let plain = Dress { bold: false, italic: false, large: 100 };
    let heading = Dress { bold: true, italic: false, large: 130 };
    let text = "Hi 안녕하세요 세계";

    let (plain_spans, plain_w) = controls.dressed_glyph_spans(&mut fs, text, plain);
    let shapes_after_plain = controls.shapes;
    let cached_w = controls.dressed_width(&mut fs, text, plain);
    assert_eq!(controls.shapes, shapes_after_plain, "dressed_glyph_spans shares the dressed cache");
    assert!((plain_w - cached_w).abs() < 0.01);
    assert!(!plain_spans.is_empty());
    assert_eq!(plain_spans.first().unwrap().0, 0);
    assert_eq!(plain_spans.last().unwrap().1, text.len());
    for pair in plain_spans.windows(2) {
        assert!(pair[0].0 <= pair[1].0, "byte starts must be monotonic");
        assert!(pair[0].2 <= pair[1].2 + 0.01, "glyph x positions must be monotonic");
    }
    let last_x1 = plain_spans.last().unwrap().3;
    assert!((last_x1 - plain_w).abs() < 1.0, "last span end {last_x1} should track line_w {plain_w}");

    // Pure Korean glyph width must reflect real shaped font metrics (not fake 2 * 8.5 = 17.0).
    let (ko_spans, ko_w) = controls.dressed_glyph_spans(&mut fs, "안녕하세요 세계", plain);
    assert!(ko_w > 0.0);
    let fake_w = "안녕하세요 세계".chars().map(|c| if c == ' ' { 8.5 } else { 17.0 }).sum::<f32>();
    let hangul_w = ko_spans[0].3 - ko_spans[0].2;
    assert!((hangul_w - 17.0).abs() > 0.1 || (ko_w - fake_w).abs() > 0.1, "expected shaped Hangul width ({hangul_w}, total {ko_w}) to differ from naive 17px/cell ({fake_w})");

    // Heading (bold + large: 130) must be wider than plain (100).
    let (head_spans, head_w) = controls.dressed_glyph_spans(&mut fs, text, heading);
    assert!(!head_spans.is_empty());
    assert!(head_w > plain_w, "heading width {head_w} must exceed plain width {plain_w}");

    // Action variants are distinct.
    assert_ne!(Action::FileTab, Action::CloseFileTab);
    assert_ne!(Action::FileTab, Action::DashboardTab);
}
