use super::*;

#[test]
fn scale_point_is_exact_on_unscaled_and_downscaled_screens_and_refuses_outside() {
    assert_eq!(scale_point(0, 0, 1280, 800, 1568).unwrap(), (0, 0));
    assert_eq!(scale_point(1279, 799, 1280, 800, 1568).unwrap(), (1279, 799));
    assert_eq!(scale_point(640, 400, 1280, 800, 1568).unwrap(), (640, 400));
    assert_eq!(scale_point(1280, 400, 1280, 800, 1568).unwrap_err().reason, "out_of_bounds");
    // 1920x1080 -> agent 1568x882
    assert_eq!(scale_point(0, 0, 1920, 1080, 1568).unwrap(), (0, 0));
    assert_eq!(scale_point(1567, 881, 1920, 1080, 1568).unwrap(), (1919, 1079));
    assert_eq!(scale_point(784, 441, 1920, 1080, 1568).unwrap(), (960, 540));
    assert_eq!(scale_point(1568, 0, 1920, 1080, 1568).unwrap_err().reason, "out_of_bounds");
    assert_eq!(scale_point(-1, 0, 1920, 1080, 1568).unwrap_err().reason, "out_of_bounds");
}

#[test]
fn combo_parser_maps_modifiers_special_keys_and_unicode() {
    assert_eq!(parse_combo("Return").unwrap(), (vec![], 0xff0d));
    assert_eq!(parse_combo("ctrl+l").unwrap(), (vec![0xffe3], b'l' as u32));
    assert_eq!(parse_combo("ctrl+shift+Tab").unwrap(), (vec![0xffe3, 0xffe1], 0xff09));
    assert_eq!(parse_combo("alt+F4").unwrap(), (vec![0xffe9], 0xffc1));
    assert_eq!(keysym_of("가"), Some(0x0100_0000 | ('가' as u32)));
    assert!(parse_combo("bogusmod+a").is_err());
    assert!(parse_combo("UnknownKeyName").is_err());
}
