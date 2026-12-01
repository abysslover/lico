//! `lico bot pin DIR --program claude|codex|agy [--account ID]`, `lico bot pin --session ID [--dir DIR]` (a session that is there, M25-P37), `lico bot unpin ADDRESS` and `lico bot list` (M25-P28a):
//! the command line of the operations `ipc/bots_ops.rs` serves. It builds
//! the request from the arguments; `cli.rs` sends it over the socket as it does the other commands (this file names no other module of the program), and the host checks every value.

use serde_json::{json, Value};
use std::path::Path;

/// The request of the command. `cwd` is where the command was run: a folder that is not absolute is taken from there. `Err` is a usage error.
pub fn request(verb: &str, args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    match (verb, args) {
        ("list", []) => Ok(json!({"op": "bot.list"})),
        ("unpin", [address]) => Ok(json!({"op": "bot.unpin", "bot": address})),
        ("pin", ["--session", session, rest @ ..]) => {
            let mut request = json!({"op": "bot.pin", "session": session});
            match rest {
                [] => {}
                ["--dir", dir] => request["dir"] = json!(if Path::new(dir).is_absolute() { Path::new(dir).to_path_buf() } else { cwd.join(dir) }.to_string_lossy()),
                _ => return Err("usage"),
            }
            Ok(request)
        }
        ("pin", [dir, rest @ ..]) => {
            let dir = if Path::new(dir).is_absolute() { Path::new(dir).to_path_buf() } else { cwd.join(dir) };
            let mut request = json!({"op": "bot.pin", "dir": dir.to_string_lossy()});
            let mut rest = rest.iter();
            let mut program = None;
            while let Some(flag) = rest.next() {
                match (*flag, rest.next()) {
                    ("--program", Some(value)) if program.is_none() => program = Some(*value),
                    ("--account", Some(value)) if request.get("account").is_none() => request["account"] = json!(value),
                    _ => return Err("usage"),
                }
            }
            request["kind"] = json!(program.ok_or("usage")?);
            Ok(request)
        }
        _ => Err("usage"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_names_the_folder_from_where_the_command_ran_and_the_program_the_person_chose() {
        let at = Path::new("/work");
        assert_eq!(request("pin", &["proj", "--program", "codex"], at).unwrap(), json!({"op": "bot.pin", "dir": "/work/proj", "kind": "codex"}));
        assert_eq!(request("pin", &["/abs/p", "--account", "a1", "--program", "claude"], at).unwrap(), json!({"op": "bot.pin", "dir": "/abs/p", "kind": "claude", "account": "a1"}));
    }

    #[test]
    fn a_pin_of_a_session_that_is_there_names_it_and_perhaps_a_folder() {
        let at = Path::new("/work");
        assert_eq!(request("pin", &["--session", "s0000000000000001"], at).unwrap(), json!({"op": "bot.pin", "session": "s0000000000000001"}));
        assert_eq!(request("pin", &["--session", "s0000000000000001", "--dir", "proj"], at).unwrap(), json!({"op": "bot.pin", "session": "s0000000000000001", "dir": "/work/proj"}));
        for bad in [&["--session"][..], &["--session", "s1", "--program", "claude"], &["--session", "s1", "--dir"], &["--session", "s1", "--dir", "a", "b"]] {
            assert_eq!(request("pin", bad, at), Err("usage"), "{bad:?}");
        }
    }

    #[test]
    fn unpin_and_list_take_what_they_need_and_nothing_else() {
        let at = Path::new("/");
        assert_eq!(request("unpin", &["lico://bot/0123456789ab"], at).unwrap(), json!({"op": "bot.unpin", "bot": "lico://bot/0123456789ab"}));
        assert_eq!(request("list", &[], at).unwrap(), json!({"op": "bot.list"}));
        let cases: [(&str, &[&str]); 8] = [("pin", &[]), ("pin", &["d"]), ("pin", &["d", "--program"]), ("pin", &["d", "--program", "a", "--program", "b"]), ("pin", &["d", "--x", "y"]), ("unpin", &[]), ("list", &["x"]), ("other", &[])];
        for (verb, args) in cases {
            assert_eq!(request(verb, args, at), Err("usage"), "{verb} {args:?}");
        }
    }
}
