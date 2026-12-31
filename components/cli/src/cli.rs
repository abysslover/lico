//! The `lico` command line: a client of the host's local socket.
//!
//! Exit codes: 0 success, 1 usage error, 2 the host answered with an error, 3 the host could not be reached, 4 timed out.
//! Output is JSON, one object per line, so scripts and people read the same thing. No secret is ever an argument.

use serde_json::{json, Value};
use std::io::{BufRead, Read};
use std::time::{Duration, Instant};

use lico_host_guard::client::{call, connect, connect_timeout, die, expect_ok, Conn};

/// Host-provided browser CLI request builder and install-progress formatter (`browser_cli` lives in `lico-host`).
pub trait BrowserCliPort {
    fn request(&self, args: &[&str], cwd: &std::path::Path) -> Result<Value, &'static str>;
    fn installing_line(&self, reply: &Value) -> Option<String>;
    fn finished_line(&self, row: &Value) -> String;
}

/// Host-provided virtual display CLI entrypoint (`vdisplay` lives in `lico-host`).
pub trait DisplayCliPort {
    fn cli(&self, args: &[String], socket: &str) -> !;
}

pub const USAGE: &str = "usage: lico [--socket PATH] <command>\n\
  gui [--verbose]                open the window, as `lico` alone does at a terminal; --verbose: stay in it and say what it does\n\
  help | -h                      this list | the common commands\n\
  capabilities                   protocol, operations, HTTP routes, MCP tools and limits\n\
  status                         host and session status\n\
  resources                      host resource report\n\
  session list                   list sessions\n\
  session create [--kind synthetic|codex|claude|local|agy] [--account ID] [--mode auto|default] [--rate N] [--history N]\n\
                 [--cwd DIR] [--worktree BRANCH] [--name TEXT] [--model NAME] [--effort LEVEL] [--resume ID | --resume-latest]\n\
                 (--resume-latest: continue the latest chat of --cwd for the account, or make a new session and say so; the reply says which)\n\
                 (DIR: the folder it runs in; none = a scratch workspace; --worktree creates a new git worktree and branch)\n\
  session create --kind local --endpoint ADDRESS:PORT --api openai|ollama --model NAME [--ssh-host HOST | --llm-ssh-host HOST]\n\
                 [--pane-host auto|local|ssh] [--vision | --no-vision] [--effort LEVEL] [--thinking on|off | --no-thinking]\n\
                 [--response-format text|json_object] [--context TOKENS] [--name TEXT]\n\
                 (a model server on this machine or tunneled via --ssh-host/--llm-ssh-host; --llm-ssh-host defaults --pane-host to local; loopback address only; no account, no folder; local keys via `lico local-key`)\n\
  session create --kind local --ssh-host HOST --resume NAME\n\
                 (open a Local LLM chat kept on HOST, by the name `chat list --ssh-host HOST --cwd DIR` gives it; its server and model are read from the note kept there)\n\
  local-key set ADDRESS:PORT     store the key of a model server in the OS keyring (the key on standard input)\n\
  local-key clear ADDRESS:PORT   remove it\n\
  chat latest [--cwd DIR] [--ssh-host HOST] [--account ID]   the latest chat of a folder and account that has a saved transcript (the first item of `chat list --recorded`)\n\
  chat [list] [--cwd DIR | --global | --all] [--ssh-host HOST] [--account ID] [--query TEXT] [--recorded] [--others] [--offset N] [--limit N]\n\
                 list the Claude and Codex chats (earlier conversations) with full offset/limit pagination; --all: every folder and Anon in one list, newest first (this machine only);\n\
                 a folder of --ssh-host also lists the Local LLM chats kept on that computer\n\
  llm discover [--ssh-host HOST] [--all-users]\n\
                 find OpenAI-compatible and Ollama servers on the listening ports of this machine (or an ssh host): read-only, on demand\n\
  browser open URL [--local] | own URL | list | close ID | shot ID FILE | go ID ADDRESS | nav ID back|forward|reload | type ID TEXT\n\
  browser input ID move X Y | down X Y BUTTON | up X Y BUTTON | wheel X Y DELTA | key_down KEY CODE | key_up KEY CODE\n\
                 own: the address in your own browser, outside Lico; BROWSER='lico browser own %s' before a command lets its sign-in page come up there\n\
                 a browser tab (http or https; the engine is installed by itself the first time, the command waits for that and says so; it is started with the first tab and ended with the last; --local lets that tab reach this computer's own addresses; shot writes the newest frame to a new PNG)\n\
  terminal open [--cwd DIR] [--shell PATH | --ssh-host HOST] [--size COLSxROWS] | list | close ID | send ID TEXT [--enter] | show ID [--scroll N] [--text] | resize ID COLSxROWS\n\
                 a terminal: your own shell on a pty, with no window yet (it runs as you; only this socket opens one, never the HTTP door); show prints the screen (--text: as plain text)\n\
  sandbox profiles | list --profile P | new --profile P --job ID [--net off|allowlist|web] [--ssd] | put --profile P --job ID --src PATH | run --profile P --job ID [--net ...] [--timeout N] [--thinking] PROMPT|- | inspect --profile P --job ID | pull --profile P --job ID --dest PATH [--file REL] [--force] | clean --profile P --job ID [--all] | tui-cmd --profile P --job ID [--mode tui|shell] [--net ...]\n\
                 drive an owner-configured sandbox profile from <state_dir>/sandboxes.json (socket-only)\n\
  provider install claude|codex|agy | status [claude|codex|agy] | cancel claude|codex|agy\n\
                 install a missing provider CLI from its official user-space HTTPS installer, check status, or cancel (socket-only)\n\
  project show [DIR] | move PROJECT DIR | migrate OLD_DIR|PROJECT NEW_DIR [--mode auto|in-place|renew] [--sessions all|open|none] [--no-archive|--wait-archive] [--dry-run]   project id, board rebind, or full automated project migration (handoffs, board, sessions, settings)\n\
  board show|check|cards [--state S] [--after N] [--limit N] | card N | card put TITLE [--body T] [--options JSON] [--card N --ver V] | card withdraw N --ver V | note KEY | note put KEY TEXT [--ver V] | search WORDS [--limit N] [--project ID]\n\
                 the decision board of a project (a sqlite file in the state folder, never in the project): `board aside --project ID` keeps a damaged one beside a new one, `board purge --project ID` deletes it, each after you type the id; `board` never answers a card\n\
  decision list [--state S] [--limit N] | get N | answer|change N OPTION [--note TEXT] [--no-tell] [--project ID]\n\
                 the cards agents ask the person: `answer` and `change` work at a terminal only and have you type the card number again; OPTION is one of the card's option ids or `other` with a note; `change` tells the session as one line unless `--no-tell`\n\
  report [--period day|week|month|all] [--bucket YYYY-MM-DD] [--by all|manual|automatic] [--dir PATH] [--limit N] [--offset N] [--json]\n\
                 Dashboard decision analytics (manual vs automatic, resettable automatic_since counter, drill-down) and indexed conversation reports\n\
  session options                models and efforts the installed Claude Code offers, and the recent folders\n\
  session rename ID [NAME]       give a session a name (no name = take it away)\n\
  session place ID [BEFORE]      put the tab of a session before the tab of BEFORE (no BEFORE = last)\n\
  session focus ID|NAME|PREFIX   bring a session's tab to the front in a running window (socket-only)\n\
  session archive ID|NAME|PREFIX|PROVIDER:CONV [--unarchive] [--force]\n\
                                 archive (or unarchive) a conversation; --force stops a running turn first\n\
  session renew ID [claude|codex|agy]   goes on in an empty context that is told the last turns (Claude goes on with its background work; agy that has some goes on with it in a short context; that of Codex ends); with another program: in a new session of it\n\
  session move ID NEW_DIR [--mode auto|in-place|renew]   move a session's working directory to NEW_DIR (in-place resume with optional cross-folder renew fallback)\n\
  session close ID|NAME|PREFIX [--hide-tab] [--keep-worktree|--remove-worktree] [--force-dirty]\n\
                                 end a session's process and keep it, disconnected (`session resume` brings it back); --hide-tab dismisses its tab\n\
  session resume ID              bring a disconnected session back (a new generation)\n\
  session rebind ID ACCOUNT      move a session whose provider is gone to another account\n\
  session mode ID auto|default   switch a session's permission mode (restarts an idle Claude session cleanly)\n\
  session continue ID|--conversation PROGRAM:ID claude|codex|agy [--again ID | --account A --folder DIR --name N]   go on with a session (or with a conversation of a program's own files) in a new session of another program (--again: send once more to the one made before)\n\
  find WORDS [--sort main|between|sub]... [--limit N] [--after NAME] [--ssh-host HOST]   the conversations of this machine whose title, folder or one saying holds every word (the word search of the window; --sort: only the conversations of you and an agent, those between agents, or those of sub-agents, more than one may be given; --after: the place the last answer gave for the next page; --ssh-host: the chats kept on that computer, searched there: Local LLM, and Claude and Codex of your accounts on it)\n\
  session choices ID | choose ID [--model NAME] [--effort LEVEL] [--ultracode on|off]   the model and the effort of a live session: what it offers, and a switch\n\
  session choose ID [--planner NAME|default] [--executor NAME|default]   the two roles of agy's Orchestrator, written to the settings of the session's home\n\
  account create --provider codex|claude|agy --label TEXT [--ssh-host HOST (not for agy)]\n\
  account rename ID LABEL        rename an account's label\n\
  account list | default ID | affected ID | credential ID REF | remove ID detach|end\n\
  account login ID [--device]    sign in with the provider's own login (shows the address, asks for a code when one is needed)\n\
  account keys ID [allow|refuse|entries NAME]   which entries of this computer's keyring the sessions of the account may read, by the name of their service (reading only; Lico keeps the names and no value; a session that is open is opened again before it sees its first)\n\
  account auth ID                whether the provider says the account is signed in (Codex only; Claude Code: null)\n\
  host stop [--force]            end the host of this socket (refused while sessions or a sign-in exist, unless forced)\n\
  archive [--once | --every SECONDS] [--dry-run] | --status | --set-dir PATH\n\
                 keep Lico's own copy of every conversation of Claude, Codex and agy in a folder you name (counts and sizes only are printed; once a folder is set the host runs it every half hour; `lico archive` alone prints its own usage)\n\
  history ID [BEFORE|latest [LIMIT]]   older records of a session (omitting BEFORE or passing latest reads the newest records)\n\
  search QUERY [--session ID] [--limit N]   search conversation text across one session or all sessions\n\
  files [DIR] [--hidden|-a] | files --read FILE   list a working directory (hidden off by default) or read up to 64 KiB of a regular file\n\
  ssh hosts | ssh check HOST     list SSH hosts from ~/.ssh/config or probe connectivity and installed claude/codex\n\
  call list [--all] | call show ID | call start --from S1 --to S2 [TEXT|-]\n\
  call say ID TEXT|- [--to SESSION] | call hangup ID | call close ID\n\
                                 manage persistent inter-session Call Rooms (`⇄ A / B`)\n\
  settings [--clipboard-write on|off] [--agent-panes on|off] [--agent-talk on|off] [--notifications on|off] [--claude-chrome on|off] [--agy-chrome on|off] [--go-on on|off] [--global-rules on|off] [--claude-ai on|off] [--group-by account|workspace] [--font-size 12..20] [--native-claude on|off|ask] [--native-codex on|off|ask]\n\
           [--show-hidden on|off] [--last-cwd DIR] [--last-view start|files|session] [--last-session ID]\n\
                                 show or update host and window settings\n\
  session show ID                one session
  session delete ID [--keep-worktree|--remove-worktree] [--force-dirty]\n\
                                 delete a session: its process, log and workspace (a folder you chose is never touched; `purge` is the same)\n\
  session send ID --conversation --from ID2 [--full]   hand the whole conversation of session ID2 to ID (--full exports Lico's full log for Claude, agy, Codex, or local as a file)
  session send ID TEXT|- [--from ID2 | --request-id RID] [--image FILE]... [--wait [--timeout S]]\n\
                                 ID and ID2 are the id of a session, the name it was given, or the first 7 or more characters of its id;\n\
                                 a name that two sessions have is refused with their ids\n\
                                 send input (- reads it from standard input; at most 64 KiB, newlines and tabs allowed);\n\
                                 --image attaches 1..=4 PNG files (`local` and `claude` single-image); --wait waits for the turn\n\
                                 and prints one JSON object with the reconstructed `answer` and host `notes`;\n\
                                 the request id is printed first, so after a timeout the\n\
                                 same command with --request-id RID cannot send the text twice;\n\
                                 with --from ID2 it is that session's text to ID: the host adds the header\n\
                                 [from session 'NAME' (ID7) | HH:MM | message | SIZE] and saves a long text as a file;\n\
                                 with --from and --wait the answer of the turn that text starts is printed, as for a plain input,\n\
                                 so a command in a session asks another and reads its answer: --from \"$LICO_SESSION\"\n\
  session broadcast TEXT|- [--folder-prefix PATH] [--include-disconnected]\n\
                                 broadcast a message to all active unarchived provider sessions (- reads from stdin);\n\
                                 agent callers always require explicit per-request human approval\n\
  session pause-all [--folder-prefix PATH] [--reason TEXT]\n\
  session renew-all [--folder-prefix PATH] [--batch-size 1..4] [--gap-ms N] [--wait]\n\
  session continue-stopped [--to auto|agy|codex|claude] [--from claude|codex|agy] [--folder-prefix PATH] [--batch-size 1..4] [--gap-ms N] [--wait]\n\
  fleet status | cancel          user-approved fleet pause, resource-throttled renew, and quota-aware continue-stopped\n\
  input status ID RID            state of an earlier request id\n\
  session watch ID [--after N] [--seconds S]\n\
  approval answer SESSION N allow|deny [--keep]   (--keep: with allow, a send of this agent to the same session needs no more questions while the session lives; a request to make a session is asked each time)\n\
  approval show SESSION N [OFFSET]   one page (16 KiB at most) of the whole text an agent's request waits with; `next` is the offset of the following page\n\
  catalog list [--json] | find <keyword...> [--json]\n\
          on-demand read-only local catalog of registered projects (projects.json) and optional scan roots (catalog_roots.txt); needs no host\n\
  skill list [--cwd DIR] | show NAME [--cwd DIR]   the skills an agent in Lico reads: the person's (the settings folder of Lico, skills/NAME/SKILL.md)\n\
          and the project's (.lico/skills/NAME/SKILL.md in DIR or the nearest folder above it; it hides the person's of the same name);\n\
          the skill `lico` is the program's own and is written again with it; the list ends with the skills on this computer that this session does not load; needs no host\n\
  wait file PATH... | change PATH... | process PID...  [--limit SECONDS]   ends when the files are there, when one of them changes, or when the processes have ended:\n\
          for an agent to run in the background in place of sleeping and looking again; the limit ends it with 124; needs no host\n\
  capture [--screen | --window ID | --region x,y,w,h] --out FILE   save the screen, a window or a region as a PNG (and FILE.agent.png, at most 1568 px)\n\
          one JSON line: path, width, height, bytes, offset, server, agent {path, width, height, bytes, scale}; needs no host\n\
  clipboard read [--selection clipboard|primary] [--kind text|image|auto] [--out FILE] [--max-bytes N] [--timeout-ms N]\n\
          one JSON line: a text in the line, a PNG picture in FILE (required for image and auto); needs no host\n\
  clipboard write (--text STRING | --text-file FILE | --image FILE) [--timeout-ms N]\n\
          put a text (at most 64 KiB) or a PNG picture (at most 3 MiB, 8000 px a side) on the clipboard through the window; one JSON line;\n\
          the host and a window must run (the window owns the selection)\n\
  display [--session ID] [--json] | display status [--session ID] | display stop [--session ID] | display run [--session ID] [--] CMD [ARGS...]\n\
          start, inspect, stop, or run a program on a session's private virtual display\n\
  real-screen stop [--session ID]  immediately revoke time-bounded real-screen control\n\
  view attach SESSION [--kind gui|cli]\n\
  view detach VIEW\n\
The socket defaults to $LICO_SOCKET, then to $XDG_RUNTIME_DIR/lico/host.sock.";

/// Like `expect_ok` but prints nothing: for the repeated polls of a login.
fn quiet_ok(reply: Value) -> Value {
    if reply["ok"] != json!(1) {
        die(2, &reply.to_string());
    }
    reply
}

/// Line ends as a paste in the window has them: CRLF and a lone CR become LF.
fn with_lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The text of an `input` read from standard input, with LF line ends. Up to twice the limit is read, because a file with Windows line ends is
/// longer as it comes than once they are LF; the limit applies to the LF text, as the host counts it.
fn text_from_stdin() -> String {
    let limit = lico_core::wire::MAX_INPUT_TEXT;
    let mut bytes = Vec::new();
    std::io::stdin().take(2 * limit as u64 + 1).read_to_end(&mut bytes).unwrap_or_else(|e| die(1, &format!("cannot read standard input: {e}")));
    let text = with_lf(&String::from_utf8(bytes).unwrap_or_else(|_| die(1, "standard input is not UTF-8 text")));
    if text.len() > limit {
        die(1, "standard input is longer than 64 KiB; nothing was sent");
    }
    text
}

pub(crate) fn flag(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn random_token() -> String {
    let mut bytes = [0u8; 6];
    #[cfg(windows)]
    lico_os::sys::random(&mut bytes);
    #[cfg(not(windows))]
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).unwrap_or_else(|_| die(3, "no randomness"));
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn session_generation(conn: &mut Conn, session: &str) -> i64 {
    let listing = call(conn, json!({"op": "session.list"}));
    listing["sessions"]
        .as_array()
        .and_then(|all| all.iter().find(|s| s["session"] == json!(session)))
        .and_then(|s| s["generation"].as_i64())
        .unwrap_or_else(|| die(2, "unknown session"))
}

pub fn run_with(args: Vec<String>, browser: &dyn BrowserCliPort, display: &dyn DisplayCliPort) {
    let mut args: Vec<String> = args.into_iter().skip(1).collect();
    let socket = match args.iter().position(|a| a == "--socket") {
        Some(i) if i + 1 < args.len() => {
            let value = args[i + 1].clone();
            args.drain(i..=i + 1);
            value
        }
        _ => std::env::var("LICO_SOCKET").ok().filter(|s| !s.is_empty()).or_else(|| std::env::var("XDG_RUNTIME_DIR").ok().map(|d| format!("{d}/lico/host.sock"))).unwrap_or_default(),
    };
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        println!("{}", crate::bare::GUIDE); // the common commands; `lico help` has every one
        return;
    }
    if args.first().map(String::as_str) == Some("help")
        || ((matches!(args.first().map(String::as_str), Some("session" | "history"))) && crate::session_cli::wants_help(&args))
    {
        println!("{USAGE}");
        return;
    }
    if args.first().map(String::as_str) == Some("catalog") {
        // read-only local catalog read directly by this process, no host socket needed
        let words: Vec<&str> = args[1..].iter().map(String::as_str).collect();
        std::process::exit(crate::catalog_cli::run(&words));
    }
    if args.first().map(String::as_str) == Some("skill") {
        // the skills are files read by this process, not by the host: no socket is needed
        let words: Vec<&str> = args[1..].iter().map(String::as_str).collect();
        std::process::exit(crate::skill_cli::run(&words, &std::env::current_dir().unwrap_or_default(), USAGE));
    }
    if args.first().map(String::as_str) == Some("wait") {
        // the kernel is asked by this process, not by the host: no socket is needed
        match crate::wait_cli::run(&args[1..]) {
            Ok((said, exit)) => {
                println!("{said}");
                std::process::exit(exit);
            }
            Err(why) => die(if why == crate::wait_cli::USAGE { 1 } else { 2 }, &why),
        }
    }
    if args.first().map(String::as_str) == Some("capture") {
        // the screen is read by this process, not by the host: no socket is needed
        lico_screen::capture::command(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("clipboard") {
        // `read`: the selection is read by this process, not by the host, so no socket is needed. `write`: a client of the host (the window owns the selection)
        lico_screen::clipboard::job::cli(&args[1..], &socket);
    }
    if args.first().map(String::as_str) == Some("display") {
        display.cli(&args[1..], &socket);
    }
    if args.first().map(String::as_str) == Some("real-screen") {
        crate::real_screen_cli::cli(&args[1..], &socket);
    }
    if socket.is_empty() || args.is_empty() {
        die(1, USAGE);
    }
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["capabilities"] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "capabilities"})));
        }
        ["status"] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "status"})));
        }
        ["resources"] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "resources"})));
        }
        ["session", "list"] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "session.list"})));
        }
        ["session", "create", rest @ ..] => {
            let cwd = std::env::current_dir().unwrap_or_default();
            let request = crate::session_cli::create_request(rest, &cwd).unwrap_or_else(|_| die(1, USAGE));
            expect_ok(call(&mut connect(&socket), request));
        }
        ["chat", rest @ ..] => {
            let latest = rest.first() == Some(&"latest"); // `chat latest`: the first chat of the same list, the one `--resume-latest` continues
            let rest = if latest || rest.first() == Some(&"list") { &rest[1..] } else { rest };
            let mut request = json!({"op": "session.chats"});
            let mut is_global = false;
            let mut is_all = false;
            let mut cwd_opt: Option<String> = None;
            let mut ssh_host: Option<String> = None;
            let mut idx = 0;
            while idx < rest.len() {
                match rest[idx] {
                    "--global" => is_global = true,
                    "--all" => is_all = true,
                    "--recorded" => request["recorded"] = json!(true),
                    "--others" => request["others"] = json!(true),
                    "--cwd" => {
                        idx += 1;
                        cwd_opt = Some((*rest.get(idx).unwrap_or_else(|| die(1, USAGE))).to_string());
                    }
                    "--ssh-host" => {
                        idx += 1;
                        let h = (*rest.get(idx).unwrap_or_else(|| die(1, USAGE))).to_string();
                        request["ssh_host"] = json!(h.clone());
                        ssh_host = Some(h);
                    }
                    "--account" => {
                        idx += 1;
                        request["account"] = json!(*rest.get(idx).unwrap_or_else(|| die(1, USAGE)));
                    }
                    "--query" | "-q" => {
                        idx += 1;
                        request["query"] = json!(*rest.get(idx).unwrap_or_else(|| die(1, USAGE)));
                    }
                    "--offset" => {
                        idx += 1;
                        let n: i64 = rest.get(idx).and_then(|v| v.parse().ok()).unwrap_or_else(|| die(1, USAGE));
                        request["offset"] = json!(n);
                    }
                    "--limit" => {
                        idx += 1;
                        let n: i64 = rest.get(idx).and_then(|v| v.parse().ok()).unwrap_or_else(|| die(1, USAGE));
                        request["limit"] = json!(n);
                    }
                    _ => die(1, USAGE),
                }
                idx += 1;
            }
            if (is_global && cwd_opt.is_some()) || (is_all && (is_global || cwd_opt.is_some() || ssh_host.is_some() || latest)) {
                die(1, USAGE);
            }
            if is_all {
                request["all"] = json!(true);
            } else if is_global {
                request["global"] = json!(true);
            } else if let Some(raw) = cwd_opt {
                if ssh_host.is_some() || raw == "~" || raw.starts_with("~/") || lico_os::rooted(&raw) {
                    request["cwd"] = json!(raw);
                } else {
                    let abs = std::env::current_dir().map(|d| d.join(&raw)).unwrap_or_else(|_| raw.clone().into());
                    request["cwd"] = json!(abs.to_string_lossy());
                }
            }
            if latest {
                request["limit"] = json!(1);
                request["recorded"] = json!(true); // a tab that has said nothing yet is not a chat to continue
            }
            expect_ok(call(&mut connect(&socket), request));
        }
        ["session", "options"] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "session.options"})));
        }
        ["session", "rename", id, rest @ ..] if rest.len() <= 1 => {
            expect_ok(call(&mut connect(&socket), json!({"op": "session.rename", "session": id, "name": rest.first().copied().unwrap_or("")})));
        }
        ["session", "place", id, rest @ ..] if rest.len() <= 1 => {
            let mut request = json!({"op": "session.place", "session": id});
            if let Some(before) = rest.first() { request["before"] = json!(before); }
            expect_ok(call(&mut connect(&socket), request));
        }
        ["session", "resume", id] => {
            let mut conn = connect(&socket);
            let generation = session_generation(&mut conn, id);
            expect_ok(call(&mut conn, json!({"op": "session.resume", "session": id, "generation": generation, "via": "cli"})));
        }
        ["session", "rebind", id, account] => {
            let mut conn = connect(&socket);
            let generation = session_generation(&mut conn, id);
            expect_ok(call(&mut conn, json!({"op": "session.rebind", "session": id, "generation": generation, "account": account})));
        }
        ["find", rest @ ..] => {
            let reply = call(&mut connect(&socket), crate::find_cli::request(rest).unwrap_or_else(|_| die(1, USAGE)));
            let ok = reply["ok"] == json!(1);
            match reply.get("text").and_then(Value::as_str).filter(|text| ok && !text.is_empty()) {
                Some(text) => print!("{text}"),
                None => println!("{reply}"),
            }
            if !ok {
                std::process::exit(2);
            }
        }
        ["report", rest @ ..] => {
            let parsed = crate::report_cli::parse(rest).unwrap_or_else(|_| die(1, USAGE));
            let reply = call(&mut connect(&socket), parsed.request);
            if parsed.json_out {
                expect_ok(reply);
            } else {
                let ok = quiet_ok(reply);
                println!("{}", crate::report_cli::format_summary(&ok));
            }
        }
        ["project", "migrate", rest @ ..] => crate::migrate_cli::run_project_migrate(&socket, rest, USAGE),
        ["project", rest @ ..] => crate::board_cli::finish(call(&mut connect(&socket), crate::board_cli::project_request(rest, &std::env::current_dir().unwrap_or_default()).unwrap_or_else(|_| die(1, USAGE)))),
        ["decision", verb @ ("answer" | "change"), rest @ ..] => {
            let card = crate::decision_cli::answer_target(rest).unwrap_or_else(|| die(1, USAGE));
            let typed = crate::decision_cli::typed_card(verb, card, rest).unwrap_or_else(|| die(1, "a card is answered only from a terminal, by typing its number again"));
            crate::board_cli::finish(call(&mut connect(&socket), crate::decision_cli::answer_request(verb, rest, &std::env::current_dir().unwrap_or_default(), &typed).unwrap_or_else(|_| die(1, "the number typed is not the card's: nothing was changed"))))
        }
        ["decision", rest @ ..] => crate::board_cli::finish(call(&mut connect(&socket), crate::decision_cli::request(rest, &std::env::current_dir().unwrap_or_default()).unwrap_or_else(|_| die(1, USAGE)))),
        ["board", verb @ ("purge" | "aside"), rest @ ..] => {
            let id = crate::board_cli::purge_target(rest).unwrap_or_else(|| die(1, USAGE));
            let typed = crate::board_cli::typed_id(id).unwrap_or_else(|| die(1, "a board is purged or set aside only from a terminal, by typing its project id again"));
            crate::board_cli::finish(call(&mut connect(&socket), crate::board_cli::confirmed_request(verb, rest, &typed).unwrap_or_else(|_| die(1, "the id typed is not the project's: nothing was changed"))))
        }
        ["board", rest @ ..] => crate::board_cli::finish(call(&mut connect(&socket), crate::board_cli::board_request(rest, &std::env::current_dir().unwrap_or_default()).unwrap_or_else(|_| die(1, USAGE)))),
        ["session", "continue", id, rest @ ..] => drop(expect_ok(call(&mut connect(&socket), crate::continue_cli::request(id, rest).unwrap_or_else(|_| die(1, USAGE))))),
        ["session", verb @ ("choices" | "choose"), id, rest @ ..] => drop(expect_ok(call(&mut connect(&socket), crate::choices_cli::request(verb, id, rest, || session_generation(&mut connect(&socket), id)).unwrap_or_else(|_| die(1, USAGE))))),
        ["session", "mode", id, mode] => {
            let mut conn = connect(&socket);
            let generation = session_generation(&mut conn, id);
            expect_ok(call(&mut conn, json!({"op": "session.mode", "session": id, "generation": generation, "mode": mode})));
        }
        ["account", "create", ..] => {
            let (Some(provider), Some(label)) = (flag(&args, "--provider"), flag(&args, "--label")) else { die(1, USAGE) };
            let mut request = json!({"op": "account.create", "provider": provider, "label": label});
            if let Some(host) = flag(&args, "--ssh-host") {
                request["ssh_host"] = json!(host);
            }
            expect_ok(call(&mut connect(&socket), request));
        }
        ["account", "rename", id, label] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "account.rename", "account": id, "label": label})));
        }
        ["account", "login", id, ..] => {
            let mut conn = connect(&socket);
            let method = if args.iter().any(|a| a == "--device") { "device" } else { "browser" };
            crate::login_cli::end_earlier(id, |request| call(&mut conn, request)); // an attempt left waiting is ended first, as the window does
            quiet_ok(call(&mut conn, json!({"op": "account.login.start", "account": id, "method": method})));
            let mut shown = false;
            loop {
                let status = quiet_ok(call(&mut conn, json!({"op": "account.login.status", "account": id})));
                if let (false, Some(url)) = (shown, status["url"].as_str()) {
                    eprintln!("Open this address in your browser and sign in:\n{url}");
                    shown = true;
                }
                if status["needs_code"] == json!(true) {
                    let code = crate::login_cli::read_code(id, |request| call(&mut conn, request)).unwrap_or_else(|why| die(1, why)); // no code typed: nothing is sent
                    quiet_ok(call(&mut conn, json!({"op": "account.login.input", "account": id, "code": code})));
                }
                match status["state"].as_str().unwrap_or("") {
                    "succeeded" => return eprintln!("signed in"),
                    state @ ("failed" | "cancelled" | "timed_out") => die(1, &format!("login {state}")),
                    _ => std::thread::sleep(Duration::from_millis(500)),
                }
            }
        }
        ["account", "keys", id] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "account.keys", "account": id})));
        }
        ["account", "keys", id, "entries", name] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "account.keys.entries", "account": id, "name": name})));
        }
        ["account", "keys", id, choice @ ("allow" | "refuse"), name] => {
            if *choice == "allow" && std::env::var_os("LICO_SESSION").is_some() {
                die(1, "a session does not allow itself a key: the person does it, in the window (Accounts, the account, Keyring) or in a shell of their own");
            }
            expect_ok(call(&mut connect(&socket), json!({"op": "account.keys.set", "account": id, "name": name, "on": *choice == "allow"})));
        }
        ["account", "auth", id] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "account.login.status", "account": id, "check": true})));
        }
        ["host", "stop", ..] => {
            let force = args.iter().any(|a| a == "--force");
            expect_ok(call(&mut connect(&socket), json!({"op": "host.stop", "force": force})));
        }
        ["account", "list"] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "account.list"})));
        }
        ["account", "default", id] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "account.default", "account": id})));
        }
        ["account", "affected", id] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "account.affected", "account": id})));
        }
        ["account", "credential", id, reference] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "account.credential", "account": id, "credential_ref": reference})));
        }
        ["account", "remove", id, choice] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "account.remove", "account": id, "sessions": choice})));
        }
        ["history", rest @ ..] => {
            crate::session_cli::run_history(&socket, rest, USAGE);
        }
        ["search", query, ..] => {
            let mut request = json!({"op": "session.search", "query": query});
            if let Some(id) = flag(&args, "--session") {
                request["session"] = json!(id);
            }
            if let Some(v) = flag(&args, "--limit") {
                request["limit"] = json!(v.parse::<i64>().unwrap_or_else(|_| die(1, USAGE)));
            }
            expect_ok(call(&mut connect(&socket), request));
        }
        ["files", rest @ ..] => {
            let mut read_arg: Option<&str> = None;
            let mut dir_arg: Option<&str> = None;
            let mut ssh_host: Option<&str> = None;
            let mut show_hidden = false;
            let mut idx = 0;
            while idx < rest.len() {
                match rest[idx] {
                    "--read" => {
                        idx += 1;
                        read_arg = Some(*rest.get(idx).unwrap_or_else(|| die(1, USAGE)));
                    }
                    "--ssh-host" => {
                        idx += 1;
                        ssh_host = Some(*rest.get(idx).unwrap_or_else(|| die(1, USAGE)));
                    }
                    "--hidden" | "-a" => show_hidden = true,
                    "--no-hidden" => show_hidden = false,
                    s if !s.starts_with('-') && dir_arg.is_none() => dir_arg = Some(s),
                    _ => die(1, USAGE),
                }
                idx += 1;
            }
            if let Some(file) = read_arg {
                if dir_arg.is_some() || show_hidden {
                    die(1, USAGE);
                }
                let mut request = if let Some(host) = ssh_host {
                    json!({"op": "folder.read", "path": file, "ssh_host": host})
                } else {
                    let p = std::path::Path::new(file);
                    let abs = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf()) };
                    json!({"op": "folder.read", "path": abs.to_string_lossy()})
                };
                if let Some(host) = ssh_host {
                    request["ssh_host"] = json!(host);
                }
                expect_ok(call(&mut connect(&socket), request));
            } else {
                let mut request = if let Some(host) = ssh_host {
                    json!({"op": "folder.list", "cwd": dir_arg.unwrap_or("~"), "ssh_host": host})
                } else {
                    let raw = dir_arg.unwrap_or(".");
                    let p = std::path::Path::new(raw);
                    let abs = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf()) };
                    json!({"op": "folder.list", "cwd": abs.to_string_lossy()})
                };
                if show_hidden {
                    request["show_hidden"] = json!(true);
                }
                expect_ok(call(&mut connect(&socket), request));
            }
        }
        ["ssh", "hosts"] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "ssh.hosts"})));
        }
        ["ssh", "check", host] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "ssh.check", "host": host})));
        }
        ["settings", rest @ ..] => {
            if rest.is_empty() {
                let status = quiet_ok(call(&mut connect(&socket), json!({"op": "status"})));
                println!("{}", json!({"ok": 1, "settings": status["settings"]}));
            } else {
                let request = crate::settings_cli::request(&args, flag).unwrap_or_else(|_| die(1, USAGE));
                expect_ok(call(&mut connect(&socket), request));
            }
        }
        ["session", "renew", id, program @ ..] if program.len() < 2 => {
            let mut conn = connect(&socket);
            let mut request = json!({"op": "session.renew", "session": id, "generation": session_generation(&mut conn, id)});
            if let Some(kind) = program.first() {
                request["kind"] = json!(kind);
            }
            expect_ok(call(&mut conn, request));
        }
        ["session", "move", rest @ ..] => crate::migrate_cli::run_session_move(&socket, rest, USAGE),
        ["session", "archive", rest @ ..] => {
            crate::session_ops_cli::run_archive(&socket, rest, USAGE);
        }
        ["session", "focus", rest @ ..] => {
            crate::session_ops_cli::run_focus(&socket, rest, USAGE);
        }
        ["session", op @ ("purge" | "delete" | "close"), rest @ ..] => {
            crate::session_ops_cli::run_close_or_purge(&socket, op, rest, USAGE);
        }
        ["session", "show", id] => {
            let mut conn = connect(&socket);
            let status = call(&mut conn, json!({"op": "status"}));
            match status["sessions"].as_array().and_then(|all| all.iter().find(|s| s["session"] == json!(id))) {
                Some(entry) => println!("{entry}"),
                None => die(2, "unknown session"),
            }
        }
        ["input", "status", id, rid] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "input.status", "session": id, "request_id": rid})));
        }
        ["session", "send", rest @ ..] => {
            crate::session_cli::run_send(&socket, rest, USAGE, text_from_stdin, random_token);
        }
        ["session", "broadcast", rest @ ..] => {
            crate::broadcast_cli::run_broadcast(&socket, rest, USAGE, text_from_stdin);
        }
        ["session", "pause-all", rest @ ..] => {
            crate::fleet_cli::run_pause_all(&socket, rest, USAGE);
        }
        ["session", "renew-all", rest @ ..] => {
            crate::fleet_cli::run_renew_all(&socket, rest, USAGE);
        }
        ["session", "continue-stopped", rest @ ..] => {
            crate::fleet_cli::run_continue_stopped(&socket, rest, USAGE);
        }
        ["fleet", rest @ ..] => {
            crate::fleet_cli::run_fleet(&socket, rest, USAGE);
        }
        ["session", "watch", id, ..] => {
            let mut conn = connect(&socket);
            let after = flag(&args, "--after").and_then(|v| v.parse::<i64>().ok());
            let seconds: u64 = flag(&args, "--seconds").and_then(|v| v.parse().ok()).unwrap_or(5);
            let mut request = json!({"op": "subscribe", "session": id, "after": after.unwrap_or(-1)});
            if after.is_none() {
                request["snapshot"] = json!(true);
            }
            expect_ok(call(&mut conn, request));
            let until = Instant::now() + Duration::from_secs(seconds);
            conn.writer.set_read_timeout(Some(Duration::from_millis(250))).ok();
            while Instant::now() < until {
                let mut line = String::new();
                match conn.reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => print!("{line}"),
                    Err(_) => continue,
                }
            }
        }
        ["approval", "answer", session, number, answer, rest @ ..] if matches!(rest, [] | ["--keep"]) => {
            let mut conn = connect(&socket);
            let generation = session_generation(&mut conn, session);
            let approval: i64 = number.parse().unwrap_or_else(|_| die(1, USAGE));
            let mut request = json!({"op": "approval.answer", "session": session, "generation": generation, "approval_id": approval, "answer": answer});
            if !rest.is_empty() {
                request["keep"] = json!(true);
            }
            expect_ok(call(&mut conn, request));
        }
        ["approval", "show", session, number, rest @ ..] if rest.len() <= 1 => {
            let mut conn = connect(&socket);
            let generation = session_generation(&mut conn, session);
            let approval: i64 = number.parse().unwrap_or_else(|_| die(1, USAGE));
            let offset: i64 = rest.first().map_or(0, |at| at.parse().unwrap_or_else(|_| die(1, USAGE)));
            expect_ok(call(&mut conn, json!({"op": "approval.text", "session": session, "generation": generation, "approval_id": approval, "offset": offset})));
        }
        ["browser", rest @ ..] => {
            let cwd = std::env::current_dir().unwrap_or_default();
            let request = browser.request(rest, &cwd).unwrap_or_else(|_| die(1, USAGE));
            let is_open = rest.first() == Some(&"open");
            let mut conn = connect(&socket);
            let mut reply = call(&mut conn, request);
            if let (true, Some(line)) = (is_open && reply["ok"] == json!(1), browser.installing_line(&reply)) {
                // the engine is being installed for this tab: wait on the host's watch (no polling) and say how it ended
                eprintln!("{line}");
                let tab = reply["tab"].as_str().unwrap_or("").to_string();
                let mut seq = 0;
                loop {
                    let w = call(&mut conn, json!({"op": "browser.watch", "tab": tab, "seq": seq}));
                    if w["ok"] != json!(1) || w.get("tab").is_none() {
                        break;
                    }
                    seq = w["seq"].as_u64().unwrap_or(seq);
                    if w["tab"]["phase"] != json!("installing") {
                        eprintln!("{}", browser.finished_line(&w["tab"]));
                        reply["phase"] = w["tab"]["phase"].clone();
                        if let Some(n) = w["tab"].get("notice") {
                            reply["notice"] = n.clone();
                        }
                        break;
                    }
                }
            }
            expect_ok(reply);
        }
        ["terminal", rest @ ..] => {
            let request = crate::terminal_cli::request(rest, &std::env::current_dir().unwrap_or_default()).unwrap_or_else(|_| die(1, USAGE));
            let reply = call(&mut connect(&socket), request);
            match crate::terminal_cli::plain_text(rest, &reply) {
                Some(text) => print!("{text}"),
                None => {
                    expect_ok(reply);
                }
            }
        }
        ["sandbox", rest @ ..] => {
            let cwd = std::env::current_dir().unwrap_or_default();
            let request = crate::sandbox_cli::request_with_stdin(rest, &cwd, text_from_stdin).unwrap_or_else(|_| die(1, USAGE));
            let reply = call(&mut connect_timeout(&socket, 210), request);
            let runner_failed = reply["exit_code"].as_i64().is_some_and(|code| code != 0);
            expect_ok(reply);
            if runner_failed {
                std::process::exit(2);
            }
        }
        ["provider", rest @ ..] => {
            let request = crate::provider_cli::request(rest).unwrap_or_else(|_| die(1, USAGE));
            expect_ok(call(&mut connect(&socket), request));
        }
        ["llm", "discover", rest @ ..] => {
            let mut request = json!({"op": "llm.discover"});
            let mut idx = 0;
            while idx < rest.len() {
                match rest[idx] {
                    "--all-users" => request["all_users"] = json!(true),
                    "--ssh-host" => {
                        idx += 1;
                        request["ssh_host"] = json!(*rest.get(idx).unwrap_or_else(|| die(1, USAGE)));
                    }
                    _ => die(1, USAGE),
                }
                idx += 1;
            }
            expect_ok(call(&mut connect(&socket), request));
        }
        ["call", "list", rest @ ..] => {
            if !matches!(rest, [] | ["--all"]) {
                die(1, USAGE);
            }
            let mut req = json!({"op": "call.list"});
            if !rest.is_empty() {
                req["include_closed"] = json!(true);
            }
            expect_ok(call(&mut connect(&socket), req));
        }
        ["call", "show", cid] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "call.get", "call": cid})));
        }
        ["call", "start", ..] => {
            let (Some(from), Some(to)) = (flag(&args, "--from"), flag(&args, "--to")) else { die(1, USAGE) };
            let mut text_arg: Option<String> = None;
            let mut idx = 2usize;
            while idx < args.len() {
                match args[idx].as_str() {
                    "--from" | "--to" => idx += 2,
                    other if text_arg.is_none() => {
                        text_arg = Some(if other == "-" { text_from_stdin() } else { with_lf(other) });
                        idx += 1;
                    }
                    _ => die(1, USAGE),
                }
            }
            let mut req = json!({"op": "call.start", "from": from, "to": to});
            if let Some(t) = text_arg {
                req["text"] = json!(t);
            }
            expect_ok(call(&mut connect(&socket), req));
        }
        ["call", "say", cid, raw_text, ..] => {
            let text_val = if *raw_text == "-" { text_from_stdin() } else { with_lf(raw_text) };
            let mut req = json!({"op": "call.say", "call": cid, "text": text_val});
            if let Some(to) = flag(&args, "--to") {
                req["to"] = json!(to);
            }
            expect_ok(call(&mut connect(&socket), req));
        }
        ["call", "hangup", cid] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "call.hangup", "call": cid})));
        }
        ["call", "close", cid] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "call.close", "call": cid})));
        }
        ["view", "attach", session, ..] => {
            let kind = flag(&args, "--kind").unwrap_or_else(|| "cli".to_string());
            expect_ok(call(&mut connect(&socket), json!({"op": "view.attach", "session": session, "kind": kind})));
        }
        ["view", "detach", view] => {
            expect_ok(call(&mut connect(&socket), json!({"op": "view.detach", "view": view})));
        }
        _ => die(1, USAGE),
    }
}

#[cfg(test)]
#[path = "../../../tests/components/cli/unit/cli__tests.rs"]
mod tests;
