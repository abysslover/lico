//! `lico decision list|get|answer|change` (M27-P02; `change` is M27-P04): the command line of the operations `board_ops/decisions.rs` serves. It builds the request from the arguments; `cli.rs` sends it over the socket. With no
//! `--project ID` the board is the one of the project the command was run in.
//!
//! **The answer is the person's**: `answer` is asked for at a terminal only, and the person types the card number again (as a purge of a board is), so a script, a pipe or an agent's shell cannot answer a
//! card. No tool of an agent offers it, and the host refuses it on `POST /v1`. **`change`** is the same for a card that is answered already: `change CARD OPTION [--note TEXT] [--no-tell]`; the asker's session
//! is told of the change as one line unless `--no-tell` (the person told it already).

use serde_json::{json, Value};
use std::path::Path;

use crate::board_cli::{flags, number, scope};

/// The request of `lico decision list|get` (`answer` is `answer_request`). `Err` is a usage error.
pub fn request(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    let (verb, rest) = args.split_first().ok_or("usage")?;
    let mut request = match *verb {
        "list" => {
            let (words, given) = flags(rest, &["project", "state", "limit", "tab", "cursor"])?;
            if !words.is_empty() {
                return Err("usage");
            }
            let mut request = json!({"op": "decision.list"});
            for (name, value) in &given {
                match name.as_str() {
                    "state" => request["state"] = json!(value),
                    "limit" => request["limit"] = json!(number(value)?),
                    "tab" => request["tab"] = json!(value),
                    "cursor" => request["cursor"] = json!(value),
                    _ => {}
                }
            }
            (given, request)
        }
        "get" => {
            let (words, given) = flags(rest, &["project"])?;
            let [card] = words[..] else { return Err("usage") };
            (given, json!({"op": "decision.get", "card": number(card)?}))
        }
        _ => return Err("usage"),
    };
    let (key, value) = scope(&request.0, cwd);
    request.1[key] = value;
    Ok(request.1)
}

/// The card number an `answer` or `change` names (so that the command can ask the person to type it): `answer CARD OPTION [--note TEXT] [--project ID]`.
pub fn answer_target(args: &[&str]) -> Option<u64> {
    let (words, _) = flags(&without_tell_flags(args), &["project", "note"]).ok()?;
    words.first()?.parse().ok()
}

/// The arguments with `--tell` and `--no-tell` taken out: they take no value, which `flags` cannot say.
fn without_tell_flags<'a>(args: &[&'a str]) -> Vec<&'a str> {
    args.iter().copied().filter(|a| !matches!(*a, "--tell" | "--no-tell")).collect()
}

/// Ask the person at the terminal to type the card number; `None` when there is no terminal to ask at (a card is never answered by a pipe or a script). `verb` is `answer` or `change`.
pub fn typed_card(verb: &str, card: u64, args: &[&str]) -> Option<String> {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return None;
    }
    let option = flags(&without_tell_flags(args), &["project", "note"]).ok().and_then(|(words, _)| words.get(1).copied()).unwrap_or("");
    let what = if verb == "change" { "changes the answer of card" } else { "answers card" };
    eprint!("This {what} {card} with {option} for good. Type the card number to confirm: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    Some(line)
}

/// The request of `lico decision answer|change CARD OPTION [--note TEXT] [--project ID]` (`change` also takes `--tell` or `--no-tell`), once the person has typed the card number again (`typed`).
pub fn answer_request(verb: &str, args: &[&str], cwd: &Path, typed: &str) -> Result<Value, &'static str> {
    let untold = args.contains(&"--no-tell");
    if verb != "change" && (untold || args.contains(&"--tell")) {
        return Err("usage"); // only a change has someone to tell
    }
    let (words, given) = flags(&without_tell_flags(args), &["project", "note"])?;
    let [card, option] = words[..] else { return Err("usage") };
    if typed.trim() != card {
        return Err("not_confirmed");
    }
    let mut request = json!({"op": if verb == "change" { "decision.change" } else { "decision.answer" }, "card": number(card)?, "option": option});
    if untold {
        request["tell"] = json!(false);
    }
    if let Some((_, note)) = given.iter().find(|(n, _)| n == "note") {
        request["note"] = json!(note);
    }
    let (key, value) = scope(&given, cwd);
    request[key] = value;
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "/work/repo";

    fn list(args: &[&str]) -> Result<Value, &'static str> {
        request(args, Path::new(AT))
    }

    #[test]
    fn a_list_or_a_get_is_about_the_project_of_the_folder_or_the_one_named() {
        assert_eq!(list(&["list"]).unwrap(), json!({"op": "decision.list", "dir": AT}));
        assert_eq!(list(&["list", "--state", "open", "--limit", "5", "--project", "ba9876543210"]).unwrap(), json!({"op": "decision.list", "state": "open", "limit": 5, "project": "ba9876543210"}));
        assert_eq!(list(&["list", "--tab", "recorded", "--cursor", "1700.42", "--limit", "20"]).unwrap(), json!({"op": "decision.list", "tab": "recorded", "cursor": "1700.42", "limit": 20, "dir": AT}));
        assert_eq!(list(&["get", "7"]).unwrap(), json!({"op": "decision.get", "card": 7, "dir": AT}));
        for bad in [&["list", "x"][..], &["list", "--limit", "x"], &["list", "--state"], &["get"], &["get", "x"], &["get", "1", "2"], &["answer", "1", "A"], &["list", "--state", "open", "--state", "done"], &[]] {
            assert_eq!(list(bad), Err("usage"), "{bad:?}");
        }
    }

    #[test]
    fn an_answer_is_built_only_when_the_person_typed_the_card_number_again() {
        let answer = |args: &[&str], typed: &str| answer_request("answer", args, Path::new(AT), typed);
        assert_eq!(answer(&["3", "A"], "3\n").unwrap(), json!({"op": "decision.answer", "card": 3, "option": "A", "dir": AT}));
        assert_eq!(
            answer(&["3", "other", "--note", "do half", "--project", "ba9876543210"], " 3 ").unwrap(),
            json!({"op": "decision.answer", "card": 3, "option": "other", "note": "do half", "project": "ba9876543210"})
        );
        assert_eq!(answer(&["3", "A"], "4"), Err("not_confirmed"));
        assert_eq!(answer(&["3", "A"], ""), Err("not_confirmed"));
        assert_eq!(answer(&["3"], "3"), Err("usage"));
        assert_eq!(answer(&["3", "A", "B"], "3"), Err("usage"));
        assert_eq!(answer(&["x", "A"], "x"), Err("usage"), "a card is a number");
        assert_eq!(answer(&["3", "A", "--no-tell"], "3"), Err("usage"), "a first answer has no one to leave untold");
        assert_eq!((answer_target(&["3", "A", "--note", "x"]), answer_target(&["x", "A"]), answer_target(&[])), (Some(3), None, None));
    }

    #[test]
    fn a_change_is_built_like_an_answer_and_says_untold_only_when_asked_to_and_by_typing_the_number_again() {
        let change = |args: &[&str], typed: &str| answer_request("change", args, Path::new(AT), typed);
        assert_eq!(change(&["3", "B"], "3").unwrap(), json!({"op": "decision.change", "card": 3, "option": "B", "dir": AT}), "told by default: the request says nothing");
        assert_eq!(change(&["3", "B", "--tell"], "3").unwrap(), json!({"op": "decision.change", "card": 3, "option": "B", "dir": AT}));
        assert_eq!(
            change(&["--no-tell", "3", "other", "--note", "told in the chat", "--project", "ba9876543210"], "3").unwrap(),
            json!({"op": "decision.change", "card": 3, "option": "other", "note": "told in the chat", "project": "ba9876543210", "tell": false})
        );
        assert_eq!(change(&["3", "B"], "4"), Err("not_confirmed"));
        assert_eq!(change(&["3"], "3"), Err("usage"));
        assert_eq!(answer_target(&["--no-tell", "3", "B"]), Some(3), "the flag takes no value and does not swallow the card");
    }
}
