//! What `lico` does when nothing follows it (M33-P12): the window for a person at a terminal, a short guide for everybody else.
//!
//! A person who types `lico` wants the window. An agent or a script that types it wants to learn what the program can do, and a window
//! opened in the middle of their work would only disturb the person, so they get the guide and no window.

/// Names a program of an agent finds in its environment: Lico's own sessions, Claude Code and Codex.
pub const AGENT_NAMES: [&str; 5] = ["LICO_SESSION", "AI_AGENT", "CLAUDECODE", "CODEX_CI", "CODEX_THREAD_ID"];

/// The line a person sees in the terminal they typed `lico` in, while the window opens.
pub const WINDOW_LINE: &str = "Opening the Lico window. For the command line: lico -h";

/// The same line for a person whose computer speaks Korean.
pub const WINDOW_LINE_KO: &str = "Lico 창을 엽니다. 명령줄은 lico -h";

/// The line in the language of the terminal: `locale` is the first of `LC_ALL`, `LC_MESSAGES` and `LANG` that is set.
pub fn window_line(locale: &str) -> &'static str {
    if locale.starts_with("ko") { WINDOW_LINE_KO } else { WINDOW_LINE }
}

/// The line for this process.
pub fn window_line_here() -> &'static str {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|n| std::env::var(n).ok().filter(|v| !v.is_empty()));
    window_line(&locale.unwrap_or_default())
}

/// The common commands, short enough to be read at a glance; `lico help` has every one.
pub const GUIDE: &str = "\
usage: lico [--socket PATH] [command]

Lico has a window and a command line, in this one program.
  lico                 a person at a terminal: opens the window (an agent, a script or a pipe gets this text)
  lico gui             opens the window; with --verbose it stays in the terminal and says what it does

Common commands (they answer in JSON):
  lico status                              the host and its sessions
  lico session send NAME --wait TEXT       ask a session and wait for its answer
  lico session rename ID NAME              name a session
  lico history ID                          what was said in a session
  lico find WORDS                          search the conversations of this computer
  lico terminal list                       the terminal tabs
  lico browser open ADDRESS                open a page in a browser tab
  lico wait file PATH                      end when a file is there
  lico catalog list | find KEYWORD         search registered projects and local scan roots
  lico skill list                          what an agent in Lico can read about working here

  lico help            every command
  lico version         the version";

#[derive(Debug, PartialEq, Eq)]
pub enum Bare {
    Window,
    Guide,
}

/// `at_terminal`: a person can read what is printed; `screen`: a window can be shown; `agent`: the program runs in an agent's session.
pub fn choose(at_terminal: bool, screen: bool, agent: bool) -> Bare {
    if at_terminal && screen && !agent {
        Bare::Window
    } else {
        Bare::Guide
    }
}

/// The choice for this process. A name that is set to nothing counts as not set.
pub fn here() -> Bare {
    use std::io::IsTerminal;
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    choose(std::io::stdin().is_terminal() && std::io::stdout().is_terminal(), set("DISPLAY") || set("WAYLAND_DISPLAY"), AGENT_NAMES.iter().any(|n| set(n)))
}

/// `lico gui`, and `lico --verbose` alone: what follows the word, without the switch, and whether the window opens apart from the terminal, as with `lico` alone (M33-P18).
/// With `--verbose` (`-v`) it stays, and its own lines are seen; a program that reads them through a pipe gets them without the switch.
pub fn window_asked(args: &[String], at_terminal: bool) -> Option<(Vec<String>, bool)> {
    let switch = |a: &String| a == "--verbose" || a == "-v";
    let rest = match args.split_first() {
        Some((word, rest)) if word == "gui" => rest,
        Some((word, [])) if switch(word) => args,
        _ => return None,
    };
    Some((rest.iter().filter(|a| !switch(a)).cloned().collect(), at_terminal && !rest.iter().any(switch)))
}

#[cfg(test)]
#[path = "../../../tests/components/cli/unit/bare__tests.rs"]
mod tests;
