//! The questions the program answers, one for each run. The first word names it; the words of a search and the names of accounts come on standard input, because the command
//! line of a process can be read by everybody on a computer that others use.

mod chats;
mod find;
mod folders;
mod kept;
mod paths;
mod put;
mod record;

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use paths::{ident, named};

/// Writes one line of the answer. Nobody is left to tell when it cannot be written: the other side has gone.
pub(crate) fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    if out.write_all(line.as_bytes()).and_then(|()| out.write_all(b"\n")).and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

/// An answer that is one object, or the word of a refusal.
fn answered(answer: Result<Value, &'static str>) {
    match answer {
        Ok(value) => say(&format!("LICO_JSON={value}")),
        Err(code) => say(&format!("LICO_ERR={code}")),
    }
}

/// The word for a write that failed there.
pub(crate) fn write_failed(e: &std::io::Error) -> &'static str {
    const ENOSPC: i32 = 28;
    const EDQUOT: i32 = 122;
    if matches!(e.raw_os_error(), Some(ENOSPC | EDQUOT)) { "remote_full" } else { "remote_failed" }
}

extern "C" {
    fn signal(number: i32, handler: usize) -> usize;
}

const SIGXFSZ: i32 = 25;
const SIG_IGN: usize = 1;

pub fn run(args: &[String]) -> i32 {
    unsafe { signal(SIGXFSZ, SIG_IGN) }; // a file over the limit of the user is a write that failed, and what was half written is taken back
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match words.as_slice() {
        ["hello"] => Some(say(&format!("LICO_FAR {}", env!("CARGO_PKG_VERSION")))),
        ["list", folder, hidden] => Some(answered(folders::list(folder, *hidden == "1"))),
        ["read", path, most] => most.parse().ok().map(|most| answered(folders::read(path, most))),
        ["check", folder] => Some(match folders::checked(folder) {
            Ok(folder) => say(&format!("LICO_OK={folder}")),
            Err(code) => say(&format!("LICO_ERR={code}")),
        }),
        ["kept", kind, folder, top, note, first, only] if named(kind) && (*only == "-" || ident(only)) => numbers(&[top, note, first]).map(|n| kept::list(kind, folder, n[0], n[1], n[2], only)),
        ["find", kind, rest @ ..] if named(kind) => numbers(rest).and_then(|n| find::Bounds::of(&n)).map(|bounds| find::run(kind, &bounds)),
        ["put", names, days] => days.parse().ok().map(|days| put::receive(names, days)),
        ["record", what, kind, name, rest @ ..] if named(kind) && ident(name) => numbers(rest).and_then(|n| record::run(what, kind, name, &n)),
        ["llm", root, all, secs] => secs.parse().ok().map(|secs| {
            let looked = crate::llm::run_as(Path::new(root), *all == "1", Duration::from_secs(secs), crate::llm::THERE);
            say(&format!("LICO_JSON={looked}"))
        }),
        ["chats", folder] => Some(answered(chats::list(folder))),
        ["turns", account, program, session] if named(account) && ident(session) => Some(chats::turns(account, program, session)),
        _ => None,
    };
    if done.is_some() { 0 } else { 2 }
}

fn numbers(words: &[&str]) -> Option<Vec<usize>> {
    words.iter().map(|w| w.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::write_failed;
    use std::io::{Error, ErrorKind};

    #[test]
    fn a_disk_without_room_and_a_used_up_quota_have_the_word_that_says_so() {
        assert_eq!([28, 122, 27, 5].map(|n| write_failed(&Error::from_raw_os_error(n))), ["remote_full", "remote_full", "remote_failed", "remote_failed"]);
        assert_eq!(write_failed(&ErrorKind::InvalidInput.into()), "remote_failed");
    }
}
