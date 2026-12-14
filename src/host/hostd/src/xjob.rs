//! Thin hostd adapter over `lico_screen::xjob`, adding the host's `computer` job.

const EXTRA: &[(&str, lico_screen::xjob::Job)] = &[("computer", crate::computer::job_command)];

pub fn lookup(name: &str) -> Option<lico_screen::xjob::Job> {
    lico_screen::xjob::lookup_with(name, EXTRA)
}

pub fn run(args: &[String]) -> ! {
    lico_screen::xjob::run_with(args, EXTRA)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_knows_capture_clipboard_read_and_computer() {
        assert!(lookup("capture").is_some());
        assert!(lookup("clipboard_read").is_some());
        assert!(lookup("computer").is_some());
        assert!(lookup("unknown").is_none());
    }

    #[test]
    fn the_hidden_name_is_in_no_usage_text() {
        let cli = include_str!("cli.rs");
        let usage = cli.split("const USAGE: &str = ").nth(1).and_then(|t| t.split("\";\n").next()).expect("the usage text");
        assert!(usage.contains("capture"), "the slice found the right text");
        assert!(!usage.contains("xjob"));
    }
}
