//! `lico find WORDS [--sort main|between|sub] [--limit N] [--after NAME] [--ssh-host HOST]` (`M25-P28e`): the command line of the operation `find.words` (`ipc/find_words.rs`), the word search of the window: the conversations of this
//! machine whose title, folder or one saying holds every word. It builds the request from the arguments; `cli.rs` sends it over the socket and prints the text of the answer,
//! and the host checks every value. `--after` is the place the last answer gave for the page that follows. With `--ssh-host` the words are searched in the chats kept on that
//! computer (`M30-P03`; since `M30-P09` the Claude and Codex conversations of the person's accounts there too): the search runs there.
//! `--sort` may be given more than once and names the conversations that are looked in (`M33-P52`): the ones of the person and an agent, the ones between agents, the ones of sub-agents; without it, all.

use serde_json::{json, Value};

/// The request of the command. `Err` is a usage error.
pub fn request(args: &[&str]) -> Result<Value, &'static str> {
    let (mut request, mut words, mut sorts, mut rest) = (json!({"op": "find.words"}), Vec::new(), Vec::new(), args.iter());
    while let Some(arg) = rest.next() {
        match *arg {
            "--limit" | "--after" if request.get(&arg[2..]).is_some() => return Err("usage"),
            "--ssh-host" if request.get("ssh_host").is_some() => return Err("usage"),
            "--ssh-host" => request["ssh_host"] = json!(rest.next().ok_or("usage")?),
            "--sort" => {
                let sort = json!(rest.next().filter(|s| matches!(**s, "main" | "between" | "sub")).ok_or("usage")?);
                if !sorts.contains(&sort) {
                    sorts.push(sort);
                }
            }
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
    if !sorts.is_empty() {
        request["sorts"] = json!(sorts);
    }
    Ok(request)
}

#[cfg(test)]
#[path = "../../../tests/components/cli/unit/find_cli__tests.rs"]
mod tests;
