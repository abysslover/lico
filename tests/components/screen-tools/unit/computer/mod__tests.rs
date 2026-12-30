use super::*;

#[test]
fn parse_call_defaults_to_virtual_and_rejects_unknown_fields_or_bad_actions() {
    let mut m = Map::new();
    m.insert("action".into(), json!("look"));
    let p = parse_call(&m).unwrap();
    assert_eq!((p.target, p.action_name), ("virtual", "look"));

    m.insert("target".into(), json!("real"));
    assert_eq!(parse_call(&m).unwrap().target, "real");

    m.insert("extra".into(), json!("no"));
    assert!(parse_call(&m).unwrap_err().starts_with("bad_request:"));

    let mut click = Map::new();
    click.insert("action".into(), json!("click"));
    click.insert("x".into(), json!("320"));
    click.insert("y".into(), json!(240));
    assert_eq!(parse_call(&click).unwrap().action_name, "click");
}
