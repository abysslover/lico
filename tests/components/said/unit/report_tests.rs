//! Unit tests for `said::report`: period counts, provider/folder breakdowns, sayings parsing, sub-agent exclusion, dir filter, and pagination.

use crate::report::{parse_handle, parse_sayings, ReportQuery};
use crate::{About, Line, Reached, Store};
use std::path::PathBuf;

fn temp_store(tag: &str) -> (PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("lico-said-report-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::open(&dir).unwrap();
    (dir, store)
}

fn seed(store: &Store, handle: &str, title: &str, folder: &str, at: i64, sayings: i64, sub: bool) {
    let line = Line { seq: 1, saying: 1, at, person: true, between: false, text: "hello".into() };
    store.add(handle, &Reached { next: 10, note: format!("{sayings} -p 1 100 {at}") }, &[line]).unwrap();
    store
        .tell(handle, &About { sub, parent: String::new(), title: title.into(), folder: folder.into(), at, gone: false, begun: false })
        .unwrap();
}

#[test]
fn report_aggregates_periods_providers_folders_and_paginates() {
    let (dir, store) = temp_store("basic");
    assert_eq!(parse_handle("codex:abc@acc1"), ("codex", "abc", Some("acc1")));
    assert_eq!(parse_handle("agy:uuid-1"), ("agy", "uuid-1", None));
    assert_eq!(parse_sayings("42 -op 0 10 20"), 42);
    assert_eq!(parse_sayings(""), 0);

    let day = 1_800_000_000i64;
    let week = day - 3 * 86_400;
    let month = day - 15 * 86_400;
    let older = day - 40 * 86_400;

    seed(&store, "claude:c1", "Today Claude", "/work/alpha", day + 100, 12, false);
    seed(&store, "agy:a1@acc2", "Today Agy", "/work/alpha/wt1", day + 200, 8, false);
    seed(&store, "codex:x1", "This Week Codex", "/work/beta", week + 50, 5, false);
    seed(&store, "local:l1", "This Month Local", "/work/beta", month + 50, 3, false);
    seed(&store, "claude:old", "Older Claude", "/work/gamma", older, 20, false);
    seed(&store, "agy:sub1", "Subagent", "/work/alpha", day + 300, 99, true); // excluded

    // All-time report with pagination (limit=2, offset=1).
    let q = ReportQuery {
        day_start: day,
        week_start: week,
        month_start: month,
        period_from: None,
        period_to: None,
        chart_cutoff: older - 10,
        dir_filter: None,
        limit: 2,
        offset: 1,
    };
    let rep = store.report(&q).unwrap();
    assert_eq!((rep.total_indexed, rep.day_count, rep.week_count, rep.month_count), (5, 2, 3, 4));
    assert_eq!((rep.period_total, rep.period_sayings), (5, 48));
    assert_eq!(rep.by_provider, [2, 1, 1, 1]);
    assert_eq!(rep.by_folder[0], ("/work/beta".to_string(), 2));
    assert_eq!(rep.items.len(), 2);
    assert!(rep.has_more);
    assert_eq!(rep.items[0].provider_session, "c1");
    assert_eq!(rep.items[1].provider_session, "x1");

    // Day-only report filtered to /work/alpha (matches /work/alpha and /work/alpha/wt1).
    let q_dir = ReportQuery {
        period_from: Some(day),
        period_to: Some(day + 86_400),
        dir_filter: Some("/work/alpha"),
        limit: 10,
        offset: 0,
        ..q
    };
    let dir_rep = store.report(&q_dir).unwrap();
    assert_eq!((dir_rep.total_indexed, dir_rep.period_total, dir_rep.period_sayings), (2, 2, 20));
    assert_eq!(dir_rep.items[0].account.as_deref(), Some("acc2"));
    assert!(!dir_rep.has_more);

    let _ = std::fs::remove_dir_all(&dir);
}
