//! `lico account login ID` (M25-P23): the two things the command did badly on 2026-11-27. Run with `!` in a session (no keyboard) it sent an empty code and left the sign-in waiting, and the
//! next run then met `busy` and said nothing more. Now an earlier attempt of the account is ended first (as the window does before it starts one), and a code that was not typed is not sent:
//! the attempt that waits for it is cancelled and the command says what to do. `cli.rs` sends every request over the socket; this file names no other module of the program.

use serde_json::{json, Value};
use std::time::Duration;

pub const NO_CODE: &str = "no code was typed: run this command in a terminal and paste the code there (the sign-in that was waiting for it is cancelled)";

/// The code the person typed: the line without its ends, when something is left and it holds no control character.
pub fn code_of(line: &str) -> Option<String> {
    let code = line.trim();
    (!code.is_empty() && !code.chars().any(char::is_control)).then(|| code.to_string())
}

/// End an attempt of the account that is still running (a cancel, and up to a second for it to end), so that a new one does not meet `busy`.
pub fn end_earlier(account: &str, mut ask: impl FnMut(Value) -> Value) {
    ask(json!({"op": "account.login.cancel", "account": account}));
    for _ in 0..20 {
        if !matches!(ask(json!({"op": "account.login.status", "account": account}))["state"].as_str(), Some("waiting" | "browser" | "code")) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Ask the person for the code the browser shows and read one line from standard input. No code (nothing typed, or no input at all) cancels the attempt and is an error.
pub fn read_code(account: &str, mut ask: impl FnMut(Value) -> Value) -> Result<String, &'static str> {
    eprint!("Paste the code the browser shows, then press Enter: ");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).ok();
    code_of(&line).ok_or_else(|| {
        ask(json!({"op": "account.login.cancel", "account": account}));
        NO_CODE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_what_was_typed_without_its_ends_and_nothing_typed_is_no_code() {
        assert_eq!(code_of("abc123\n").as_deref(), Some("abc123"));
        assert_eq!(code_of("  abc#def  \r\n").as_deref(), Some("abc#def"));
        for none in ["", "\n", "   \r\n", "a\u{1b}[31mb", "a\tb", "a\u{0}b"] {
            assert_eq!(code_of(none), None, "{none:?}");
        }
    }

    #[test]
    fn an_earlier_attempt_is_cancelled_first_and_the_wait_ends_when_it_has_ended() {
        let mut asked: Vec<String> = Vec::new();
        let mut states = vec!["code", "waiting", "cancelled"].into_iter();
        end_earlier("acc", |request| {
            asked.push(request["op"].as_str().unwrap().to_string());
            if request["op"] == "account.login.status" {
                json!({"ok": 1, "state": states.next().unwrap()})
            } else {
                json!({"ok": 1})
            }
        });
        assert_eq!(asked, ["account.login.cancel", "account.login.status", "account.login.status", "account.login.status"]);
        let mut none = Vec::new();
        end_earlier("acc", |request| {
            none.push(request["op"].as_str().unwrap().to_string());
            json!({"ok": 0, "error": "no_login", "state": null})
        });
        assert_eq!(none, ["account.login.cancel", "account.login.status"], "no attempt at all: one look and on");
    }
}
