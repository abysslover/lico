//! Command-line front of `lico real-screen`: sends `real_screen.stop` over the host socket via `client`.

use serde_json::{json, Value};

/// Build the host request for `lico real-screen ...`.
pub fn parse_request(args: &[String]) -> Result<Value, &'static str> {
    match args {
        [sub] if sub == "stop" => Ok(json!({"op": "real_screen.stop"})),
        [sub, flag, sid] if sub == "stop" && flag == "--session" => Ok(json!({"op": "real_screen.stop", "session": sid})),
        _ => Err("usage: lico real-screen stop [--session ID]"),
    }
}

/// `lico real-screen stop [--session ID]`
pub fn cli(args: &[String], socket: &str) -> ! {
    if socket.is_empty() {
        lico_host_guard::client::die(1, "lico real-screen needs a host socket (--socket PATH or $LICO_SOCKET)");
    }
    let request = parse_request(args).unwrap_or_else(|msg| lico_host_guard::client::die(1, msg));
    lico_host_guard::client::expect_ok_pub(lico_host_guard::client::call_once(socket, request));
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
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
}
