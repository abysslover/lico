//! `lico find WORDS [--limit N] [--after NAME] [--ssh-host HOST]` (`M25-P28e`): the command line of the operation `find.words` (`ipc/find_words.rs`), the word search of the window: the conversations of this
//! machine whose title, folder or one saying holds every word. It builds the request from the arguments; `cli.rs` sends it over the socket and prints the text of the answer as `lico bot find` does
//! (`bot_cli::finish`), and the host checks every value. `--after` is the place the last answer gave for the page that follows. With `--ssh-host` the words are searched in the chats kept on that
//! computer (`M30-P03`; since `M30-P09` the Claude and Codex conversations of the person's accounts there too): the search runs there.

use serde_json::{json, Value};

/// The request of the command. `Err` is a usage error.
pub fn request(args: &[&str]) -> Result<Value, &'static str> {
    let (mut request, mut words, mut rest) = (json!({"op": "find.words"}), Vec::new(), args.iter());
    while let Some(arg) = rest.next() {
        match *arg {
            "--limit" | "--after" if request.get(&arg[2..]).is_some() => return Err("usage"),
            "--ssh-host" if request.get("ssh_host").is_some() => return Err("usage"),
            "--ssh-host" => request["ssh_host"] = json!(rest.next().ok_or("usage")?),
            "--limit" => request["limit"] = json!(rest.next().ok_or("usage")?.parse::<i64>().map_err(|_| "usage")?),
            "--after" => request["after"] = json!(rest.next().ok_or("usage")?),
            word if word.starts_with("--") => return Err("usage"),
            word => words.push(word),
        }
    }
    if words.is_empty() {
        return Err("usage");
    }
    request["query"] = json!(words.join(" "));
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_come_as_they_are_typed_and_the_limit_and_the_page_once_each() {
        assert_eq!(request(&["the", "cache"]).unwrap(), json!({"op": "find.words", "query": "the cache"}));
        assert_eq!(request(&["--limit", "5", "cache", "--after", "claude:abc"]).unwrap(), json!({"op": "find.words", "query": "cache", "limit": 5, "after": "claude:abc"}));
        assert_eq!(request(&["--ssh-host", "gpu-box", "cache"]).unwrap(), json!({"op": "find.words", "query": "cache", "ssh_host": "gpu-box"}), "the chats kept on that computer");
        for bad in [&[][..], &["a", "--ssh-host"], &["a", "--ssh-host", "x", "--ssh-host", "y"], &["--limit", "5"], &["a", "--limit"], &["a", "--limit", "x"], &["a", "--limit", "1", "--limit", "2"], &["a", "--after", "x", "--after", "y"], &["a", "--kind", "chats"], &["a", "--after"]] {
            assert_eq!(request(bad), Err("usage"), "{bad:?}");
        }
    }
}
