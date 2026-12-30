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
#[path = "../../../tests/components/cli/unit/login_cli__tests.rs"]
mod tests;
