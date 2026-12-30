use super::*;

#[test]
fn a_row_names_the_folder_the_role_and_what_the_session_waits_on_besides_the_five_fields() {
    let ordinary = row("sffdbd19860853a5b", Some("reviewer"), "claude", "running", false, Some("/work/repo"));
    assert_eq!(ordinary, json!({"id": "sffdbd19860853a5b", "name": "reviewer", "kind": "claude", "state": "running", "busy": false, "folder": "/work/repo", "role": "ordinary", "waits_on": null}));
    let no_folder = row("s0000000000000001", None, "codex", "running", true, None);
    assert_eq!((no_folder["role"].clone(), no_folder["folder"].clone(), no_folder["busy"].clone()), (json!("ordinary"), Value::Null, json!(true)));
    assert_eq!(ordinary.as_object().unwrap().len(), 8, "the five fields of before and the three of M27-P01, no more");
}
