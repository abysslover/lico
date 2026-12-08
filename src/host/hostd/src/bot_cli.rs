//! `lico bot pin DIR --program claude|codex|agy [--account ID]`, `lico bot pin --session ID [--dir DIR]` (a session that is there, M25-P37), `lico bot unpin ADDRESS` and `lico bot list` (M25-P28a), `lico bot move ADDRESS NEWDIR` (M25-P28d),
//! `lico bot find ADDRESS WORDS [--kind files|commits|chats] [--limit N]` and `lico bot session ADDRESS CHAT [--before N] [--bytes N]` (M25-P28c):
//! the command line of the operations `ipc/bots_ops.rs` and `ipc/bots_read.rs` serve. It builds
//! the request from the arguments; `cli.rs` sends it over the socket as it does the other commands (this file names no other module of the program), and the host checks every value.

use serde_json::{json, Value};
use std::path::Path;

/// The request of the command. `cwd` is where the command was run: a folder that is not absolute is taken from there. `Err` is a usage error.
pub fn request(verb: &str, args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    match (verb, args) {
        ("list", []) => Ok(json!({"op": "bot.list"})),
        ("unpin", [address]) => Ok(json!({"op": "bot.unpin", "bot": address})),
        ("move", [address, dir]) => Ok(json!({"op": "bot.move", "bot": address, "dir": if Path::new(dir).is_absolute() { Path::new(dir).to_path_buf() } else { cwd.join(dir) }.to_string_lossy()})),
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
        ("find", [address, rest @ ..]) => {
            let (mut request, mut words, mut rest) = (json!({"op": "bot.find", "bot": address}), Vec::new(), rest.iter());
            while let Some(arg) = rest.next() {
                match *arg {
                    "--kind" | "--limit" if request.get(&arg[2..]).is_some() => return Err("usage"),
                    "--kind" => request["kind"] = json!(rest.next().ok_or("usage")?),
                    "--limit" => request["limit"] = json!(number(rest.next().ok_or("usage")?)?),
                    word if word.starts_with("--") => return Err("usage"),
                    word => words.push(word),
                }
            }
            request["query"] = json!(if words.is_empty() { return Err("usage") } else { words.join(" ") });
            Ok(request)
        }
        ("session", [address, chat, rest @ ..]) => {
            let (mut request, mut rest) = (json!({"op": "bot.session", "bot": address, "chat": chat}), rest.iter());
            while let Some(flag) = rest.next() {
                match (*flag, rest.next()) {
                    ("--before" | "--bytes", Some(value)) if request.get(&flag[2..]).is_none() => request[&flag[2..]] = json!(number(value)?),
                    _ => return Err("usage"),
                }
            }
            Ok(request)
        }
        ("memory", [address]) => Ok(json!({"op": "bot.memory", "bot": address})),
        ("memory", [address, "--previous"]) => Ok(json!({"op": "bot.memory", "bot": address, "previous": true})),
        ("refresh", [address]) => Ok(json!({"op": "bot.refresh", "bot": address})),
        _ => Err("usage"),
    }
}

/// A number the command line gives (a count, or the place a page of a conversation starts before).
fn number(text: &str) -> Result<i64, &'static str> {
    text.parse().map_err(|_| "usage")
}

/// What the command prints and how it ends: the text of an answer that has one (`find`, `session`, `memory`; an empty text is no text: a Bot with no note yet prints the reply), else the reply as the host sent it; a reply that is not ok is printed too and ends the command with 2.
pub fn finish(reply: Value) {
    let ok = reply["ok"] == json!(1);
    match reply.get("text").and_then(Value::as_str).filter(|text| ok && !text.is_empty()) {
        Some(text) => print!("{text}"),
        None => println!("{reply}"),
    }
    if !ok {
        std::process::exit(2);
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
    fn a_find_takes_the_words_as_they_come_and_the_kind_and_the_limit_once_each() {
        let at = Path::new("/");
        let address = "lico://bot/0123456789ab";
        assert_eq!(request("find", &[address, "the", "cache"], at).unwrap(), json!({"op": "bot.find", "bot": address, "query": "the cache"}));
        assert_eq!(request("find", &[address, "--kind", "chats", "cache", "--limit", "5"], at).unwrap(), json!({"op": "bot.find", "bot": address, "query": "cache", "kind": "chats", "limit": 5}));
        for bad in [&[][..], &[address], &[address, "--kind"], &[address, "x", "--kind", "files", "--kind", "chats"], &[address, "x", "--limit", "many"], &[address, "x", "--limit", "1", "--limit", "2"], &[address, "x", "--other", "1"]] {
            assert_eq!(request("find", bad, at), Err("usage"), "{bad:?}");
        }
    }

    #[test]
    fn a_session_takes_the_handle_and_the_place_to_read_before_and_the_size_once_each() {
        let at = Path::new("/");
        let address = "lico://bot/0123456789ab";
        assert_eq!(request("session", &[address, "claude:abc"], at).unwrap(), json!({"op": "bot.session", "bot": address, "chat": "claude:abc"}));
        assert_eq!(request("session", &[address, "claude:abc", "--before", "35", "--bytes", "8192"], at).unwrap(), json!({"op": "bot.session", "bot": address, "chat": "claude:abc", "before": 35, "bytes": 8192}));
        for bad in [&[][..], &[address], &[address, "c", "--before"], &[address, "c", "--before", "x"], &[address, "c", "--before", "1", "--before", "2"], &[address, "c", "extra"], &[address, "c", "--limit", "3"]] {
            assert_eq!(request("session", bad, at), Err("usage"), "{bad:?}");
        }
    }

    #[test]
    fn a_memory_names_the_bot_by_the_address_of_the_bot_or_of_its_note_or_by_its_id_and_asks_for_the_version_before_with_one_flag() {
        let at = Path::new("/");
        for address in ["lico://bot/0123456789ab", "lico://bot/0123456789ab/memory", "0123456789ab"] {
            assert_eq!(request("memory", &[address], at).unwrap(), json!({"op": "bot.memory", "bot": address}));
            assert_eq!(request("memory", &[address, "--previous"], at).unwrap(), json!({"op": "bot.memory", "bot": address, "previous": true}));
            for bad in [&[address, "--previous", "--previous"][..], &[address, "--before"], &[address, "x"], &[address, "--previous", "x"]] {
                assert_eq!(request("memory", bad, at), Err("usage"), "{bad:?}");
            }
        }
        assert_eq!(request("memory", &[], at), Err("usage"));
    }

    #[test]
    fn a_refresh_names_the_bot_and_takes_nothing_else() {
        let at = Path::new("/");
        for address in ["lico://bot/0123456789ab", "lico://bot/0123456789ab/memory", "0123456789ab"] {
            assert_eq!(request("refresh", &[address], at).unwrap(), json!({"op": "bot.refresh", "bot": address}));
            for bad in [&[address, "--previous"][..], &[address, "x"], &[address, address]] {
                assert_eq!(request("refresh", bad, at), Err("usage"), "{bad:?}");
            }
        }
        assert_eq!(request("refresh", &[], at), Err("usage"));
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

    #[test]
    fn a_move_names_the_bot_and_the_folder_it_is_in_now_and_a_relative_folder_is_taken_from_where_the_command_is_run() {
        let address = "lico://bot/0123456789ab";
        assert_eq!(request("move", &[address, "/work/new"], Path::new("/x")).unwrap(), json!({"op": "bot.move", "bot": address, "dir": "/work/new"}));
        assert_eq!(request("move", &["0123456789ab", "new/place"], Path::new("/work")).unwrap(), json!({"op": "bot.move", "bot": "0123456789ab", "dir": "/work/new/place"}));
        for bad in [&[][..], &[address], &[address, "/a", "/b"]] {
            assert_eq!(request("move", bad, Path::new("/")), Err("usage"), "{bad:?}");
        }
    }
}
