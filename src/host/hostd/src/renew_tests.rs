use super::*;

fn map(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

#[test]
fn a_renewal_names_the_build_it_replaces_the_program_and_its_build_and_nothing_else() {
    let ok = |v: Value| Renewal.valid("host.renew", &map(v));
    assert!(ok(json!({"op": "host.renew", "build": "a", "exe": "/x/lico", "to": "b", "v": 1, "id": "1"})));
    for bad in [
        json!({"op": "host.renew"}),
        json!({"op": "host.renew", "build": "a", "exe": "/x/lico"}),
        json!({"op": "host.renew", "build": "a", "exe": "lico", "to": "b"}),
        json!({"op": "host.renew", "build": "a", "exe": "/x/lico", "to": ""}),
        json!({"op": "host.renew", "build": 1, "exe": "/x/lico", "to": "b"}),
        json!({"op": "host.renew", "build": "a", "exe": "/x/lico", "to": "b", "args": []}),
        json!({"op": "host.renew", "build": "a", "exe": "/x/lico", "to": "b", "v": 2}),
    ] {
        assert!(!ok(bad.clone()), "{bad}");
    }
}

#[test]
fn only_a_file_of_the_owner_with_the_named_content_is_a_program_to_become() {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("lico_renew_{}", lico_util::random::random_hex(6)));
    lico_testkit::stand_in(&path, "a program");
    let id = format!("{:016x}", crate::wire::fnv1a(&b"a program"[..]).0);
    let name = path.to_str().unwrap();
    assert!(opened(name, &id).is_some());
    assert!(opened(name, "0000000000000000").is_none(), "another content than the one that was named");
    assert!(opened(std::env::temp_dir().to_str().unwrap(), &id).is_none(), "a folder");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o757)).unwrap();
    assert!(opened(name, &id).is_none(), "anybody could have written it");
    std::fs::remove_file(&path).unwrap();
    assert!(opened(name, &id).is_none(), "nothing there");
}

#[test]
fn a_program_that_does_not_say_the_form_is_not_handed_anything() {
    assert!(!reads(&File::open("/bin/false").unwrap()));
    assert!(!reads(&File::open("/bin/echo").unwrap()), "it ends well and says something else");
}

#[test]
fn the_next_build_is_started_with_the_words_of_the_first_start() {
    let args = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    assert_eq!(own_args(&args(&["lico-host", "--socket", "/s", "--hand-over", "7", "--sessions", "0"])), args(&["--socket", "/s", "--sessions", "0"]));
    assert_eq!(own_args(&args(&["lico-host", "--socket", "/s", "--hand-over", "7", "--hand-over", "9"])), args(&["--socket", "/s"]));
}

#[test]
fn a_host_that_was_not_started_as_one_is_not_renewed() {
    let world = crate::test_shared::world(&[]);
    assert_eq!(begin(&world.shared, core::build_id(), "/bin/true", "x").unwrap_err(), "option_unavailable");
}
