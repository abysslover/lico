use super::*;

#[test]
fn a_day_is_written_and_read_back_and_a_sum_never_goes_round() {
    assert_eq!((day_text(20_814), day_from("2026-12-27")), ("2026-12-27".to_string(), Some(20_814)));
    assert_eq!((day_from("2026-12-2"), day_from("2026-13-27"), day_from("yesterday!")), (None, None, None));
    let mut used = Used { fresh: u64::MAX, again: 1, out: 2, cache_write: 5 };
    used.add(Used { fresh: 1, again: 1, out: 1, cache_write: 7 });
    assert_eq!((used, used.work()), (Used { fresh: u64::MAX, again: 2, out: 3, cache_write: 12 }, u64::MAX));
    let sample = Used { fresh: 100, again: 400, out: 25, cache_write: 40 };
    assert_eq!((sample.uncached_read(), sample.total()), (60, 525));
    let over = Used { fresh: 10, again: 0, out: 0, cache_write: 25 };
    assert_eq!(over.uncached_read(), 0, "saturating subtraction");
    let noon = 20_814 * 86_400 + 43_200;
    assert!((day_of(noon) - 20_814).abs() <= 1, "within the day beside it, whatever the machine's zone is");
}
