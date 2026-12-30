use super::*;
use serde_json::json;

#[test]
fn a_session_is_named_by_its_id_then_by_its_name_then_by_the_first_part_of_its_id_and_a_name_of_two_names_neither() {
    let all = [
        json!({"session": "s1111111aaaa", "name": "Left", "provider": "claude"}),
        json!({"session": "s2222222bbbb", "name": "Right", "provider": "codex"}),
        json!({"session": "s3333333cccc", "name": "Right", "provider": "agy"}),
        json!({"session": "s4444444dddd", "name": "s1111111aaaa", "provider": "claude"}),
        json!({"session": "s4444444eeee", "provider": "claude"}),
    ];
    assert_eq!(resolve(&all, "Left"), Named::One("s1111111aaaa".into()));
    assert_eq!(resolve(&all, "s1111111aaaa"), Named::One("s1111111aaaa".into()), "an id is the id, whatever another session is called");
    assert_eq!(resolve(&all, "s222222"), Named::One("s2222222bbbb".into()), "the part of an id a header shows");
    assert_eq!(resolve(&all, "s22222"), Named::Unknown, "a shorter part names nothing");
    assert_eq!(resolve(&all, "left"), Named::Unknown, "a name is taken as it is written");
    assert_eq!(resolve(&all, ""), Named::Unknown);
    assert_eq!(resolve(&all, "Right"), Named::Several("2 sessions are called 'Right': s2222222bbbb (codex), s3333333cccc (agy). Name one by its id.".into()));
    assert!(matches!(resolve(&all, "s4444444"), Named::Several(_)), "a part that two ids begin with");
}
