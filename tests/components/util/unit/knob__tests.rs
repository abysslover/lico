use super::*;

#[test]
fn a_value_inside_the_bounds_shortens_the_cadence_and_anything_else_leaves_the_default() {
    assert_eq!(millis_from(Some("300"), 100, 2_000), 300);
    assert_eq!(millis_from(Some(" 300 "), 100, 2_000), 300, "a trailing newline or space is not a reason to ignore it");
    assert_eq!(millis_from(Some("100"), 100, 2_000), 100, "the floor itself is allowed");
    assert_eq!(millis_from(Some("2000"), 100, 2_000), 2_000, "the default itself is the same as none");
    for raw in [None, Some(""), Some("fast"), Some("-5"), Some("1.5"), Some("99"), Some("2001"), Some("999999999999999999999999")] {
        assert_eq!(millis_from(raw, 100, 2_000), 2_000, "{raw:?} is ignored: never longer than the person's interval, never shorter than the floor");
    }
}

#[test]
fn the_cadence_of_a_name_nobody_set_is_the_default() {
    assert_eq!(shortened("LICO_KNOB_NOBODY_SETS_THIS", Duration::from_millis(100), Duration::from_secs(2)), Duration::from_secs(2));
}
