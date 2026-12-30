use super::*;

#[test]
fn only_an_address_of_the_web_is_taken_and_the_log_names_its_site_alone() {
    let long = format!("https://a.test/?s={}", "x".repeat(MAX_ADDRESS));
    for good in ["https://accounts.example.test/o/oauth2?client_id=1&redirect_uri=http%3A%2F%2Flocalhost%3A8085", "http://localhost:8085/", "HTTPS://A.test", "http://[::1]:80/"] {
        assert!(is_web(good), "{good}");
    }
    for bad in ["", "a.test", "file:///etc/hosts", "javascript:alert(1)", "https://", "https:///x", "http://-x", "--help", "https://a.test/\nb", "https://a.test/a b", "https://a.test/\u{202e}", &long] {
        assert!(!is_web(bad), "{bad}");
    }
    assert_eq!(site("https://me:pw@accounts.test:8443/o?code=secret"), "accounts.test:8443");
    assert_eq!(site("http://a.test?token=1"), "a.test");
    let ops = Addresses(Mutex::new(Vec::new()));
    let asked = |body: Value| ops.valid("address.open", body.as_object().unwrap());
    assert!(asked(json!({"op": "address.open", "v": 1, "id": "x", "url": "https://a.test/"})));
    assert!(!asked(json!({"op": "address.open", "url": "https://a.test/", "program": "sh"})) && !asked(json!({"op": "address.open"})) && !asked(json!({"op": "address.open", "url": 5})));
}

#[test]
fn the_program_gets_the_address_whole_and_what_it_says_soon_is_heard_and_a_browser_that_runs_on_is_not_waited_for() {
    let dir = std::env::temp_dir().join(format!("lico_address_{}_{}", std::process::id(), lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let (said, takes, refuses, stays) = (dir.join("said"), dir.join("takes"), dir.join("refuses"), dir.join("stays"));
    lico_testkit::stand_in(&takes, &format!("#!/bin/sh\nprintf '%s|' \"$@\" > '{}'\n", said.display()));
    lico_testkit::stand_in(&refuses, "#!/bin/sh\nexit 3\n");
    lico_testkit::stand_in(&stays, "#!/bin/sh\nexec sleep 3\n");
    let address = "https://a.test/o?a=1&b='$(id)';c";
    assert_eq!(hand_to(&takes.into(), address, Duration::from_secs(20)), Ok(()));
    assert_eq!(std::fs::read_to_string(&said).unwrap(), format!("{address}|"));
    assert_eq!(hand_to(&refuses.into(), address, Duration::from_secs(20)), Err("option_unavailable"));
    assert_eq!(hand_to(&dir.join("none").into(), address, Duration::from_secs(20)), Err("option_unavailable"));
    assert_eq!(hand_to(&stays.into(), address, Duration::from_millis(100)), Ok(()), "it is the browser itself");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ten_pages_in_a_minute_come_up_and_no_more() {
    let (ops, began) = (Addresses(Mutex::new(Vec::new())), Instant::now());
    assert!((0..A_MINUTE).all(|_| ops.take(began).is_ok()));
    assert_eq!(ops.take(began + Duration::from_secs(59)), Err("busy"));
    assert_eq!(ops.take(began + Duration::from_secs(61)), Ok(()));
}
