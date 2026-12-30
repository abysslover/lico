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
#[path = "../../../tests/components/screen-tools/unit/xjob__tests.rs"]
mod tests;
