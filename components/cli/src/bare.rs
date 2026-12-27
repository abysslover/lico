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
mod tests {
    use super::*;

    #[test]
    fn only_a_person_at_a_terminal_with_a_screen_gets_the_window() {
        for bits in 0..8 {
            let (terminal, screen, agent) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            let want = if (terminal, screen, agent) == (true, true, false) { Bare::Window } else { Bare::Guide };
            assert_eq!(choose(terminal, screen, agent), want, "terminal {terminal}, screen {screen}, agent {agent}");
        }
    }

    #[test]
    fn the_window_says_what_it_does_only_when_asked_to_or_when_a_program_reads_it() {
        let asked = |line: &str, terminal| window_asked(&line.split_whitespace().map(str::to_string).collect::<Vec<_>>(), terminal).map(|(rest, apart)| (rest.join(" "), apart));
        assert_eq!(asked("gui", true), Some(("".into(), true)));
        assert_eq!(asked("gui --windowed", true), Some(("--windowed".into(), true)));
        assert_eq!(asked("gui", false), Some(("".into(), false)), "a pipe reads the lines");
        for line in ["gui --verbose", "gui -v", "--verbose", "-v"] {
            assert_eq!(asked(line, true), Some(("".into(), false)), "{line}");
        }
        assert_eq!(asked("gui --verbose --socket /x", true), Some(("--socket /x".into(), false)));
        for line in ["", "status", "status --verbose", "--verbose status"] {
            assert_eq!(asked(line, true), None, "{line:?} is not the window's");
        }
    }

    #[test]
    fn the_guide_is_short_and_names_only_commands_the_long_help_has() {
        assert!(GUIDE.lines().count() <= 24 && GUIDE.lines().all(|l| l.chars().count() <= 112), "it is read at a glance");
        assert!(GUIDE.starts_with("usage: lico") && GUIDE.contains("lico help") && WINDOW_LINE.contains("lico -h"));
        assert!(window_line("ko_KR.UTF-8") == WINDOW_LINE_KO && WINDOW_LINE_KO.contains("lico -h") && window_line("C.UTF-8") == WINDOW_LINE && window_line("") == WINDOW_LINE);
        let long = crate::cli::USAGE;
        for line in GUIDE.lines().skip_while(|l| !l.starts_with("Common")).skip(1).take_while(|l| !l.is_empty()) {
            // the command stands before the first two spaces; its small words are its name
            let words: Vec<&str> = line.trim().trim_start_matches("lico ").split("  ").next().unwrap().split_whitespace().take_while(|w| w.chars().all(|c| c.is_ascii_lowercase())).take(2).collect();
            let known = long.lines().any(|l| l.trim_start().starts_with(words[0]) && words.iter().all(|w| l.contains(w)));
            assert!(!words.is_empty() && known, "`lico help` does not have {line:?}");
        }
    }
}
