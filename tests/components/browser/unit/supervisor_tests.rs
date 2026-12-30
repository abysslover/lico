use super::*;

#[test]
fn the_fence_of_an_ordinary_engine_is_public_addresses_only_and_that_of_a_local_one_is_loopback_only() {
    let ordinary = fence_policy(false);
    assert_eq!(ordinary, Policy::default());
    assert!(!ordinary.allow_loopback && !ordinary.only_loopback, "an ordinary tab never reaches this machine's own services");
    let local = fence_policy(true);
    assert!(local.allow_loopback && local.only_loopback, "a local tab reaches this machine's own services and no other site");
}
