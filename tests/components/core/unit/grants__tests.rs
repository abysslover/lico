use super::*;

#[test]
fn a_grant_is_taken_once_and_only_for_the_tool_and_the_target_it_was_given_for() {
    let mut g = Grants::default();
    g.give("capture", "screen", 1000);
    assert!(g.has("capture", "screen", 1000));
    assert!(!g.take("capture", "region:0,0,10,10", 1000), "another region needs its own yes");
    assert!(!g.take("capture", "window:5", 1000) && !g.take("clipboard_read", "screen", 1000), "another window, another tool");
    assert!(g.take("capture", "screen", 1000));
    assert!(!g.take("capture", "screen", 1000) && !g.has("capture", "screen", 1000), "single use");
}

#[test]
fn a_yes_given_twice_for_one_target_is_still_one_use() {
    let mut g = Grants::default();
    g.give("capture", "screen", 1000);
    g.give("capture", "screen", 1005);
    assert_eq!(g.len(), 1);
    assert!(g.take("capture", "screen", 1006) && !g.take("capture", "screen", 1006));
}

#[test]
fn a_grant_lives_600_seconds_and_not_one_second_more() {
    let mut g = Grants::default();
    g.give("capture", "screen", 1000);
    assert!(g.has("capture", "screen", 1599) && !g.has("capture", "screen", 1600), "the last second it is alive is the 599th");
    assert!(!g.take("capture", "screen", 1600), "dead at 600");
    assert_eq!(g.len(), 0, "and gone");
    g.give("capture", "screen", 2000);
    assert!(g.take("capture", "screen", 2599), "alive at 599");
}

#[test]
fn at_most_four_grants_are_held_and_the_oldest_goes() {
    let mut g = Grants::default();
    for (k, target) in ["window:1", "window:2", "window:3", "window:4", "window:5"].into_iter().enumerate() {
        g.give("capture", target, 1000 + k as u64);
    }
    assert_eq!(g.len(), MAX_GRANTS);
    assert!(!g.has("capture", "window:1", 1010), "the oldest went");
    assert!(["window:2", "window:3", "window:4", "window:5"].iter().all(|t| g.has("capture", t, 1010)));
}
