//! `lico session continue ID claude|codex|agy [--again ID]` (M25-P19): the command line of the operation `ipc/continued.rs` serves. It builds the request from the arguments; `cli.rs` sends
//! it over the socket as it does the other commands (this file names no other module of the program), and the host checks every value.

use serde_json::{json, Value};

/// The request of the command: the program to go on in, and `--again ID` to send once more to the session an earlier request made. `Err` is a usage error.
pub fn request(session: &str, args: &[&str]) -> Result<Value, &'static str> {
    let (kind, rest) = args.split_first().ok_or("usage")?;
    let mut request = json!({"op": "session.continue", "session": session, "kind": kind});
    match rest {
        [] => {}
        ["--again", id] => request["again"] = json!(id),
        _ => return Err("usage"),
    }
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_alone_asks_for_a_new_session() {
        assert_eq!(request("s1", &["codex"]).unwrap(), json!({"op": "session.continue", "session": "s1", "kind": "codex"}));
    }

    #[test]
    fn again_names_the_session_to_send_to() {
        assert_eq!(request("s1", &["agy", "--again", "s9"]).unwrap(), json!({"op": "session.continue", "session": "s1", "kind": "agy", "again": "s9"}));
    }

    #[test]
    fn a_missing_program_or_a_stray_word_is_a_usage_error() {
        let cases: [&[&str]; 5] = [&[], &["claude", "--again"], &["claude", "again", "s9"], &["claude", "--again", "s9", "x"], &["claude", "x"]];
        for args in cases {
            assert_eq!(request("s1", args), Err("usage"), "{args:?}");
        }
    }
}
