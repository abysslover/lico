use super::super::super::scroll_oracle::app;
use super::*;

#[test]
fn search_bar_keeps_session_draft_untouched_and_releases_buffers_on_close() {
    let mut a = app(1.0, false);
    a.ed.put("important draft");
    a.open_search(false);
    a.search_put("needle");
    a.ui.search.matches = vec![
        Hit { session: "session-s0".into(), name: "api".into(), seq: 10, text: "first needle".into() },
        Hit { session: "session-s0".into(), name: "api".into(), seq: 42, text: "second needle".into() },
    ];
    a.ui.search.total = 2;
    a.ui.search.index = 0;
    assert_eq!(a.ed.text(), "important draft");
    assert_eq!(a.search_line_kind(10), Some(true));
    assert_eq!(a.search_line_kind(42), Some(false));
    assert_eq!(a.search_line_kind(99), None);

    a.search_step(1);
    assert_eq!(a.ui.search.index, 1);
    assert_eq!(a.search_line_kind(42), Some(true));

    a.search_close();
    assert!(!a.ui.search.open);
    assert_eq!(a.ui.search.query.capacity(), 0);
    assert_eq!(a.ui.search.matches.capacity(), 0);
    assert_eq!(a.ed.text(), "important draft");
}

#[test]
fn match_ranges_handles_ascii_case_korean_utf8_and_overlapping_terms() {
    assert!(match_ranges("hello", &[]).is_empty());
    assert!(match_ranges("", &["a".into()]).is_empty());

    // Case-insensitive ASCII substring matching.
    let r = match_ranges("Voice input VOICE voice!", &["voice".into()]);
    assert_eq!(r, vec![0..5, 12..17, 18..23]);

    // Overlapping multi-word terms merge cleanly without duplicate spans.
    let r = match_ranges("barista bar", &["bar".into(), "barista".into()]);
    assert_eq!(r, vec![0..7, 8..11]);

    // Korean and mixed UTF-8 byte ranges land strictly on valid char boundaries.
    let line = "검색 키워드 Highlight 테스트: 검색 완료";
    let r = match_ranges(line, &highlight_terms("검색 highlight", true));
    let matched: Vec<&str> = r.iter().map(|span| &line[span.clone()]).collect();
    assert_eq!(matched, vec!["검색", "Highlight", "검색"]);
}

#[test]
fn span_x_boxes_maps_glyph_spans_and_merges_adjacent_ranges() {
    let glyphs = vec![
        (0, 1, 0.0, 8.0),
        (1, 2, 8.0, 16.0),
        (2, 3, 16.0, 24.0),
        (3, 4, 24.0, 32.0),
        (4, 5, 32.0, 40.0),
        (5, 6, 40.0, 48.0),
    ];
    let boxes = span_x_boxes(glyphs, &[1..3, 4..6]);
    assert_eq!(boxes, vec![(8.0, 24.0), (32.0, 48.0)]);
}

#[test]
fn compose_paints_keyword_highlight_pixels_for_find_and_search_words() {
    let mut a = app(1.0, false);
    a.ui.enabled = true;
    a.session = "s1".into();
    a.view = Some(crate::gui::View {
        lines: vec![(1, "hello needle world".into())].into_iter().collect(),
        surface: None,
        buffer: cosmic_text::Buffer::new(a.font_system.as_mut().unwrap(), cosmic_text::Metrics::new(14.0, 18.0)),
        swash: cosmic_text::SwashCache::new(),
        session_rgb: 0,
        seq_rgb: 0,
    });
    a.open_search(false);
    a.ui.search.query = "NEEDLE".into();
    a.ui.search.matches = vec![Hit { session: "s1".into(), name: "s1".into(), seq: 1, text: "hello needle world".into() }];
    a.ui.search.index = 0;

    let (w, h) = (960, 400);
    let mut buf = vec![0u32; w * h];
    a.compose(&mut buf, w, h, 0).unwrap();
    let active_pill_px = buf.iter().filter(|&&px| px == KEYWORD_BG_ACTIVE).count();
    assert!(active_pill_px > 20, "expected active keyword pill pixels in Ctrl+F compose, got {active_pill_px}");

    // Closing Ctrl+F clears keyword highlight pixels cleanly.
    a.search_close();
    a.compose(&mut buf, w, h, 0).unwrap();
    assert_eq!(buf.iter().filter(|&&px| px == KEYWORD_BG_ACTIVE).count(), 0);

    // Search words panel paints amber keyword highlight pills on matching titles, folders, and snippets.
    a.words_tab_activate();
    a.words_ask("needle");
    a.on_words_async(
        0,
        serde_json::json!({
            "ok": 1,
            "matched": 1,
            "hits": [{
                "handle": "h1",
                "program": "claude",
                "at": 1000,
                "title": "Fix needle bug",
                "folder": "/work/needle_app",
                "said": "found the needle here"
            }]
        }),
    );
    a.compose(&mut buf, w, h, 0).unwrap();
    let words_pill_px = buf.iter().filter(|&&px| px == KEYWORD_BG).count();
    assert!(words_pill_px > 60, "expected Search words keyword pill pixels across title/folder/said, got {words_pill_px}");
}
