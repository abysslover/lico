use super::*;

fn row(used: u64, size: Option<u64>, state: &str) -> Row {
    Row { fill: Some((used, size)), state: state.into(), ..Default::default() }
}

#[test]
fn the_persons_limit_decides_and_a_smaller_window_is_full_before_it() {
    let table = [
        (row(301_000, Some(1_050_000), "running"), Some(Level::Red)), // 29 percent of the window, and over the limit all the same
        (row(250_000, Some(1_050_000), "running"), Some(Level::Orange)),
        (row(120_000, Some(1_050_000), "running"), Some(Level::Ok)),
        (row(300_000, None, "running"), Some(Level::Red)),
        (row(180_000, Some(200_000), "running"), Some(Level::Red)),
        (row(140_000, Some(200_000), "running"), Some(Level::Orange)),
        (row(301_000, None, "disconnected"), None),
        (Row { state: "running".into(), ..Default::default() }, None),
    ];
    for (row, want) in table {
        assert_eq!(level(&row), want, "{:?} {}", row.fill, row.state);
    }
    assert_eq!(hint(&row(301_400, Some(1_050_000), "running")).unwrap(), "context 301k, over your limit of 300k");
    assert_eq!(hint(&row(185_000, Some(200_000), "running")).unwrap(), "context 185k, nearly all its model can hold");
    assert_eq!(hint(&row(12_000, None, "running")).unwrap(), "context 12k");
}

#[test]
fn a_program_that_makes_the_conversation_shorter_by_itself_says_the_limit() {
    let own = |used| Row { compacts_at: Some(267_000), ..row(used, Some(1_000_000), "running") };
    assert_eq!([level(&own(200_000)), level(&own(214_000)), level(&own(267_000))], [Some(Level::Ok), Some(Level::Orange), Some(Level::Red)]);
    assert_eq!(hint(&own(230_000)).unwrap(), "context 230k, compacts itself at 267k");
    let later = Row { compacts_at: Some(500_000), ..row(320_000, Some(1_000_000), "running") };
    assert_eq!(level(&later), Some(Level::Ok), "what the person set there counts, not the limit of Lico");
}
