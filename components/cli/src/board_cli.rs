//! `lico project show [DIR]`, `lico project move PROJECT DIR`, and `lico board show|cards|card|note|search|check|aside|purge` (M27-P01): the command line of the operations `board/ops.rs` serves. It builds the
//! request from the arguments; `cli.rs` sends it over the socket (this file names no other module of the program), and the host checks every value. With no `--project ID`, the board is the one of the project
//! the command was run in (the folder, taken up to its git root). There is no command that answers a card: the person answers in the window.

use serde_json::{json, Value};
use std::path::Path;

fn absolute(dir: &str, cwd: &Path) -> String {
    if Path::new(dir).is_absolute() { Path::new(dir).to_path_buf() } else { cwd.join(dir) }.to_string_lossy().to_string()
}

pub(crate) fn number(text: &str) -> Result<u64, &'static str> {
    text.parse::<u64>().map_err(|_| "usage")
}

/// The words of `args` that are not flags, and the flags (`--name value`, each once) split off; `names` are the flags the command takes.
pub(crate) fn flags<'a>(args: &[&'a str], names: &[&str]) -> Result<(Vec<&'a str>, Vec<(String, &'a str)>), &'static str> {
    let (mut words, mut given, mut rest) = (Vec::new(), Vec::<(String, &str)>::new(), args.iter());
    while let Some(arg) = rest.next() {
        if let Some(name) = arg.strip_prefix("--") {
            if !names.contains(&name) || given.iter().any(|(n, _)| n == name) {
                return Err("usage");
            }
            given.push((name.to_string(), rest.next().ok_or("usage")?));
        } else {
            words.push(*arg);
        }
    }
    Ok((words, given))
}

pub(crate) fn scope(given: &[(String, &str)], cwd: &Path) -> (&'static str, Value) {
    match given.iter().find(|(n, _)| n == "project") {
        Some((_, id)) => ("project", json!(id)),
        None => ("dir", json!(cwd.to_string_lossy())),
    }
}

/// The request of `lico project ...`. `cwd` is where the command was run. `Err` is a usage error.
pub fn project_request(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    match args {
        ["show"] => Ok(json!({"op": "project.show", "dir": cwd.to_string_lossy()})),
        ["show", dir] => Ok(json!({"op": "project.show", "dir": absolute(dir, cwd)})),
        ["move", project, dir] => Ok(json!({"op": "project.move", "project": project, "dir": absolute(dir, cwd)})),
        _ => Err("usage"),
    }
}

/// The request of `lico board ...` (not `aside` and `purge`, which ask the person first: `confirmed_request`).
pub fn board_request(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    let (verb, rest) = args.split_first().ok_or("usage")?;
    let request = match *verb {
        "show" | "check" => {
            let (words, given) = flags(rest, &["project"])?;
            if !words.is_empty() {
                return Err("usage");
            }
            let mut request = json!({"op": format!("board.{verb}")});
            let (key, value) = scope(&given, cwd);
            request[key] = value;
            request
        }
        "cards" => {
            let (words, given) = flags(rest, &["project", "state", "after", "limit"])?;
            if !words.is_empty() {
                return Err("usage");
            }
            let mut request = json!({"op": "board.cards"});
            let (key, value) = scope(&given, cwd);
            request[key] = value;
            for (name, value) in given.iter().filter(|(n, _)| n != "project") {
                request[name.as_str()] = if name == "state" { json!(value) } else { json!(number(value)?) };
            }
            request
        }
        "search" => {
            let (words, given) = flags(rest, &["project", "limit"])?;
            if words.is_empty() {
                return Err("usage");
            }
            let mut request = json!({"op": "board.search", "query": words.join(" ")});
            let (key, value) = scope(&given, cwd);
            request[key] = value;
            if let Some((_, limit)) = given.iter().find(|(n, _)| n == "limit") {
                request["limit"] = json!(number(limit)?);
            }
            request
        }
        "card" => return card_request(rest, cwd),
        "note" => return note_request(rest, cwd),
        _ => return Err("usage"),
    };
    Ok(request)
}

fn card_request(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    let request = match args.split_first().ok_or("usage")? {
        (&"put", rest) => {
            let (words, given) = flags(rest, &["project", "body", "card", "ver", "asker", "options"])?;
            let [title] = words[..] else { return Err("usage") };
            let mut request = json!({"op": "board.card.put", "title": title});
            for (name, value) in given.iter().filter(|(n, _)| n != "project") {
                request[name.as_str()] = match name.as_str() {
                    "card" | "ver" => json!(number(value)?),
                    "options" => serde_json::from_str::<Value>(value).map_err(|_| "usage")?, // a JSON array of the choices
                    _ => json!(value),
                };
            }
            let (key, value) = scope(&given, cwd);
            request[key] = value;
            request
        }
        (&"withdraw", rest) => {
            let (words, given) = flags(rest, &["project", "ver", "asker"])?;
            let [card] = words[..] else { return Err("usage") };
            let mut request = json!({"op": "board.card.withdraw", "card": number(card)?, "ver": number(given.iter().find(|(n, _)| n == "ver").ok_or("usage")?.1)?});
            if let Some((_, asker)) = given.iter().find(|(n, _)| n == "asker") {
                request["asker"] = json!(asker);
            }
            let (key, value) = scope(&given, cwd);
            request[key] = value;
            request
        }
        (card, rest) => {
            let (words, given) = flags(rest, &["project"])?;
            if !words.is_empty() {
                return Err("usage");
            }
            let mut request = json!({"op": "board.card.get", "card": number(card)?});
            let (key, value) = scope(&given, cwd);
            request[key] = value;
            request
        }
    };
    Ok(request)
}

fn note_request(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    let request = match args.split_first().ok_or("usage")? {
        (&"put", rest) => {
            let (words, given) = flags(rest, &["project", "ver"])?;
            let [key, text] = words[..] else { return Err("usage") };
            let mut request = json!({"op": "board.note.put", "key": key, "text": text});
            if let Some((_, ver)) = given.iter().find(|(n, _)| n == "ver") {
                request["ver"] = json!(number(ver)?);
            }
            let (name, value) = scope(&given, cwd);
            request[name] = value;
            request
        }
        (key, rest) => {
            let (words, given) = flags(rest, &["project"])?;
            if !words.is_empty() {
                return Err("usage");
            }
            let mut request = json!({"op": "board.note.get", "key": key});
            let (name, value) = scope(&given, cwd);
            request[name] = value;
            request
        }
    };
    Ok(request)
}

/// The request of `lico board purge|aside --project ID` (`verb`), once the person has typed the id again (`typed`): the host takes the id twice and nothing else as the asking.
pub fn confirmed_request(verb: &str, args: &[&str], typed: &str) -> Result<Value, &'static str> {
    let (words, given) = flags(args, &["project"])?;
    let (true, Some((_, id))) = (words.is_empty(), given.iter().find(|(n, _)| n == "project")) else { return Err("usage") };
    if typed.trim() != *id {
        return Err("not_confirmed");
    }
    Ok(json!({"op": format!("board.{verb}"), "project": id, "confirm": id}))
}

/// Print the reply as one line of JSON (a note has a `text` of its own, which is not for printing alone) and end with 2 when the host refused.
pub fn finish(reply: Value) {
    println!("{reply}");
    if reply["ok"] != json!(1) {
        std::process::exit(2);
    }
}

/// Ask the person at the terminal to type the project id again; `None` when there is no terminal to ask at (a purge is never confirmed by a pipe or a script).
pub fn typed_id(id: &str) -> Option<String> {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return None;
    }
    eprint!("This deletes the whole board of project {id} for good. Type the project id to confirm: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    Some(line)
}

/// The project id a `purge` names (so that the command can ask the person to type it).
pub fn purge_target<'a>(args: &[&'a str]) -> Option<&'a str> {
    args.windows(2).find(|w| w[0] == "--project").map(|w| w[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "/work/repo";
    const ID: &str = "0123456789ab";

    fn board(args: &[&str]) -> Result<Value, &'static str> {
        board_request(args, Path::new(AT))
    }

    #[test]
    fn a_project_command_names_the_folder_from_where_it_ran_unless_one_is_given() {
        let at = Path::new(AT);
        assert_eq!(project_request(&["show"], at).unwrap(), json!({"op": "project.show", "dir": AT}));
        assert_eq!(project_request(&["show", "sub"], at).unwrap(), json!({"op": "project.show", "dir": "/work/repo/sub"}));
        assert_eq!(project_request(&["move", ID, "/new/place"], at).unwrap(), json!({"op": "project.move", "project": ID, "dir": "/new/place"}));
        assert!(project_request(&["move", ID], at).is_err() && project_request(&[], at).is_err() && project_request(&["forget", ID], at).is_err());
    }

    #[test]
    fn a_board_command_is_about_the_project_of_the_folder_or_the_one_named() {
        assert_eq!(board(&["show"]).unwrap(), json!({"op": "board.show", "dir": AT}));
        assert_eq!(board(&["check", "--project", ID]).unwrap(), json!({"op": "board.check", "project": ID}));
        assert_eq!(board(&["cards", "--state", "open", "--limit", "5", "--after", "2"]).unwrap(), json!({"op": "board.cards", "dir": AT, "state": "open", "limit": 5, "after": 2}));
        assert_eq!(board(&["search", "staging", "build", "--limit", "3"]).unwrap(), json!({"op": "board.search", "dir": AT, "query": "staging build", "limit": 3}));
        assert!(board(&["cards", "--state"]).is_err() && board(&["cards", "--limit", "x"]).is_err() && board(&["cards", "--limit", "1", "--limit", "2"]).is_err() && board(&["cards", "--weird", "1"]).is_err());
        assert!(board(&["show", "extra"]).is_err() && board(&["search"]).is_err() && board(&[]).is_err() && board(&["answer", "1"]).is_err());
    }

    #[test]
    fn a_card_is_read_made_changed_and_withdrawn_and_a_note_is_read_and_replaced() {
        assert_eq!(board(&["card", "7"]).unwrap(), json!({"op": "board.card.get", "card": 7, "dir": AT}));
        assert_eq!(board(&["card", "put", "Which?", "--body", "b", "--options", "[\"A\",\"B\"]", "--asker", "s1"]).unwrap(), json!({"op": "board.card.put", "title": "Which?", "body": "b", "options": ["A", "B"], "asker": "s1", "dir": AT}));
        assert_eq!(board(&["card", "put", "T", "--card", "3", "--ver", "2", "--project", ID]).unwrap(), json!({"op": "board.card.put", "title": "T", "card": 3, "ver": 2, "project": ID}));
        assert_eq!(board(&["card", "withdraw", "3", "--ver", "4"]).unwrap(), json!({"op": "board.card.withdraw", "card": 3, "ver": 4, "dir": AT}));
        assert!(board(&["card", "withdraw", "3"]).is_err(), "a withdrawal names the version it read");
        assert!(board(&["card", "put", "T", "--options", "not json"]).is_err() && board(&["card", "put"]).is_err() && board(&["card", "x"]).is_err());
        assert_eq!(board(&["note", "plan"]).unwrap(), json!({"op": "board.note.get", "key": "plan", "dir": AT}));
        assert_eq!(board(&["note", "put", "plan", "text", "--ver", "2"]).unwrap(), json!({"op": "board.note.put", "key": "plan", "text": "text", "ver": 2, "dir": AT}));
    }

    #[test]
    fn a_purge_or_an_aside_is_built_only_when_the_person_typed_the_id_and_it_names_the_id_twice() {
        assert_eq!(confirmed_request("purge", &["--project", ID], ID).unwrap(), json!({"op": "board.purge", "project": ID, "confirm": ID}));
        assert_eq!(confirmed_request("purge", &["--project", ID], &format!("{ID}\n")).unwrap()["confirm"], json!(ID), "the line the person typed ends with a newline");
        assert_eq!(confirmed_request("purge", &["--project", ID], "yes"), Err("not_confirmed"));
        assert_eq!(confirmed_request("purge", &["--project", ID], ""), Err("not_confirmed"));
        assert_eq!(confirmed_request("purge", &[], ID), Err("usage"), "a purge names its project: the folder is never taken");
        assert_eq!(confirmed_request("aside", &["--project", ID], ID).unwrap(), json!({"op": "board.aside", "project": ID, "confirm": ID}));
        assert_eq!(purge_target(&["--project", ID]), Some(ID));
    }
}
