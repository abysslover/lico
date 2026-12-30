use super::*;

fn flag(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

#[test]
fn agy_chrome_flag_maps_on_and_off_and_rejects_other_values() {
    let on = request(&["settings".into(), "--agy-chrome".into(), "on".into()], flag).unwrap();
    assert_eq!(on, json!({"op": "settings.set", "agy_chrome": true}));
    let off = request(&["settings".into(), "--agy-chrome".into(), "off".into()], flag).unwrap();
    assert_eq!(off, json!({"op": "settings.set", "agy_chrome": false}));
    assert_eq!(request(&["settings".into(), "--agy-chrome".into(), "maybe".into()], flag), Err("usage"));
}
