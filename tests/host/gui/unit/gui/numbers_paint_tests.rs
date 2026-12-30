use super::*;

#[test]
fn the_top_of_the_picture_is_a_round_number_that_holds_every_column() {
    assert_eq!([0, 10, 11, 21, 4_900_000, 5_000_001].map(top_of), [10, 10, 20, 50, 5_000_000, 10_000_000]);
    assert!(top_of(u64::MAX - 1) >= 10_000_000_000_000_000_000, "the largest number ends too");
}

#[test]
fn the_columns_stay_in_their_places_and_are_never_wider_than_a_column_may_be() {
    for (count, s) in [(1, 1.0), (7, 1.0), (31, 1.0), (31, 2.0), (190, 1.0)] {
        let (place, thick) = places(50.0, 850.0, count, s);
        assert!(place * count as f32 <= 800.5 && thick <= WIDEST * s && thick >= 1.0 && thick <= place, "{count} at {s}: {place} {thick}");
    }
}
