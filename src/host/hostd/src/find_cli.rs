//! `lico find WORDS [--limit N] [--after NAME]` (`M25-P28e`): the command line of the operation `find.words` (`ipc/find_words.rs`), the word search of the window: the conversations of this machine whose title,
//! folder or one saying holds every word. It builds the request from the arguments; `cli.rs` sends it over the socket and prints the text of the answer as `lico bot find` does (`bot_cli::finish`), and the host
//! checks every value. `--after` is the name the last answer gave for the page that follows.

use serde_json::{json, Value};

/// The request of the command. `Err` is a usage error.
pub fn request(args: &[&str]) -> Result<Value, &'static str> {
    let (mut request, mut words, mut rest) = (json!({"op": "find.words"}), Vec::new(), args.iter());
    while let Some(arg) = rest.next() {
        match *arg {
            "--limit" | "--after" if request.get(&arg[2..]).is_some() => return Err("usage"),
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
        for bad in [&[][..], &["--limit", "5"], &["a", "--limit"], &["a", "--limit", "x"], &["a", "--limit", "1", "--limit", "2"], &["a", "--after", "x", "--after", "y"], &["a", "--kind", "chats"], &["a", "--after"]] {
            assert_eq!(request(bad), Err("usage"), "{bad:?}");
        }
    }
}
