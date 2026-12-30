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
