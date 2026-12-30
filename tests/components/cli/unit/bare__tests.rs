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
