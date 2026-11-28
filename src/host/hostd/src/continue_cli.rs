//! `lico session continue ID claude|codex|agy [--again ID]` (M25-P19) and `lico session continue --conversation PROGRAM:ID claude|codex|agy [--account A] [--folder DIR] [--name N]` (M25-P20,
//! a conversation that began outside Lico): the command line of the operation `ipc/continued.rs` serves. It builds the request from the arguments; `cli.rs` sends
//! it over the socket as it does the other commands (this file names no other module of the program), and the host checks every value.

use serde_json::{json, Value};

/// The request of the command: the program to go on in, and `--again ID` to send once more to the session an earlier request made. `Err` is a usage error.
pub fn request(session: &str, args: &[&str]) -> Result<Value, &'static str> {
    if session == "--conversation" {
        return outside(args);
    }
    let (kind, rest) = args.split_first().ok_or("usage")?;
    let mut request = json!({"op": "session.continue", "session": session, "kind": kind});
    match rest {
        [] => {}
        ["--again", id] => request["again"] = json!(id),
        _ => return Err("usage"),
    }
    Ok(request)
}

/// The request for a conversation of a program's own files: `PROGRAM:ID`, the program to go on in, and the optional account, folder and name (each once).
fn outside(args: &[&str]) -> Result<Value, &'static str> {
    let [conversation, kind, rest @ ..] = args else { return Err("usage") };
    let mut rest = rest;
    let (program, id) = conversation.split_once(':').ok_or("usage")?;
    let mut object = json!({"program": program, "id": id});
    while let [flag, value, tail @ ..] = rest {
        let key = match *flag {
            "--account" => "account",
            "--folder" => "folder",
            "--name" => "name",
            _ => return Err("usage"),
        };
        if object.get(key).is_some() {
            return Err("usage");
        }
        object[key] = json!(value);
        rest = tail;
    }
    if !rest.is_empty() {
        return Err("usage");
    }
    Ok(json!({"op": "session.continue", "conversation": object, "kind": kind}))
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

    #[test]
    fn a_conversation_of_a_programs_own_files_is_named_by_program_and_number() {
        assert_eq!(request("--conversation", &["claude:abc-1", "codex"]).unwrap(), json!({"op": "session.continue", "conversation": {"program": "claude", "id": "abc-1"}, "kind": "codex"}));
        let all = request("--conversation", &["agy:x9", "claude", "--account", "a1", "--folder", "/work/proj", "--name", "Old talk"]).unwrap();
        assert_eq!(all["conversation"], json!({"program": "agy", "id": "x9", "account": "a1", "folder": "/work/proj", "name": "Old talk"}));
        assert!(all.get("session").is_none() && all.get("again").is_none());
    }

    #[test]
    fn a_conversation_with_a_missing_part_a_repeat_or_a_stray_word_is_a_usage_error() {
        let cases: [&[&str]; 8] = [&[], &["claude:a"], &["claude", "codex"], &["claude:a", "codex", "--again", "s1"], &["claude:a", "codex", "--folder"], &["claude:a", "codex", "--name", "a", "--name", "b"], &["claude:a", "codex", "x"], &["claude:a", "codex", "--folder", "/a", "x"]];
        for args in cases {
            assert_eq!(request("--conversation", args), Err("usage"), "{args:?}");
        }
    }
}
