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
#[path = "../../../tests/components/cli/unit/continue_cli__tests.rs"]
mod tests;
