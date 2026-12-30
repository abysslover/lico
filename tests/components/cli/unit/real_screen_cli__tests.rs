use super::*;

fn vecs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn parse_request_builds_stop_requests_and_rejects_bad_forms() {
    assert_eq!(parse_request(&vecs(&["stop"])), Ok(json!({"op": "real_screen.stop"})));
    assert_eq!(parse_request(&vecs(&["stop", "--session", "s123"])), Ok(json!({"op": "real_screen.stop", "session": "s123"})));
    for bad in [&[][..], &["start"], &["stop", "--session"], &["stop", "--other", "s1"], &["stop", "extra"]] {
        assert_eq!(parse_request(&vecs(bad)), Err("usage: lico real-screen stop [--session ID]"), "{bad:?}");
    }
}
