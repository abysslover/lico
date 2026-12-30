use super::*;

#[test]
fn banner_shows_session_name_and_mm_ss_countdown() {
    assert_eq!(banner_text(&[]), None);
    assert_eq!(height_px(&[], 1.0), 0.0);
    let one = vec![RealEntry { session: "s1".into(), name: "ui-agent".into(), seconds_left: 899 }];
    assert_eq!(banner_text(&one).as_deref(), Some("!! REAL SCREEN: 'ui-agent' is controlling this screen   14:59 left"));
    assert!(height_px(&one, 1.0) > 20.0);
}
