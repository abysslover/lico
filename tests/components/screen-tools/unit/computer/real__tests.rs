use super::*;

#[test]
fn grant_counts_down_expires_cleanly_and_revokes_at_once() {
    let base = Instant::now();
    let sid = format!("rs-test-{}", lico_util::random::random_hex(4));
    assert_eq!(seconds_left_at(&sid, base), None);
    assert_eq!(grant_at(&sid, base, Duration::from_secs(900)), 900);
    assert_eq!(seconds_left_at(&sid, base + Duration::from_secs(120)), Some(780));
    assert_eq!(seconds_left_at(&sid, base + Duration::from_secs(900)), None);
    grant_at(&sid, base, Duration::from_secs(60));
    assert!(revoke(&sid) && !revoke(&sid));
    assert_eq!(seconds_left_at(&sid, base + Duration::from_secs(1)), None);
}

#[test]
fn window_secs_clamps_to_at_most_fifteen_minutes_and_ignores_zero_or_invalid() {
    assert_eq!(clamp_window_secs(None), DEFAULT_SECS);
    assert_eq!(clamp_window_secs(Some("0")), DEFAULT_SECS);
    assert_eq!(clamp_window_secs(Some("abc")), DEFAULT_SECS);
    assert_eq!(clamp_window_secs(Some("45")), 45);
    assert_eq!(clamp_window_secs(Some("999999")), DEFAULT_SECS);
}
