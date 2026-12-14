//! Thin host adapter over `lico_screen::xjob`, adding the host's `computer` job.

pub use lico_screen::xjob::Job;

const EXTRA: &[(&str, Job)] = &[("computer", crate::computer::job_command)];

pub fn lookup(name: &str) -> Option<Job> {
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
}
