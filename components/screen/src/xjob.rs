//! `lico xjob <job> [args...]`: the job side of the helper process (plan M02-P04, S03; XF-07).
//!
//! Every job that needs the X server (a capture now, the clipboard in S04) runs in a process of its own: the one program called with the
//! hidden first argument `xjob`, which does the job, writes ONE JSON line on standard output and ends. The long-lived host holds no X
//! connection; `helper::run_job` is the host side that starts such a process and reads the line. The name is not in any usage text or help.
//! A job needs no host socket and reads nothing from standard input.
//!
//! The jobs are one table, `JOBS`: a new job is one more line. A job takes the words after its name and never returns (it prints its line and
//! exits: 0 on success, 1 for a usage error, 2 for any other failure, as `lico capture` does).

use serde_json::json;

/// A job: the words after its name; prints the one answer line and exits.
pub type Job = fn(&[String]) -> !;

/// The table of built-in X11 jobs.
pub const JOBS: &[(&str, Job)] = &[
    ("capture", crate::capture::command),
    ("clipboard_read", crate::clipboard::job::read_command),
];

/// The job of that name among the built-in and caller-supplied jobs.
pub fn lookup_with(name: &str, extra: &[(&str, Job)]) -> Option<Job> {
    JOBS.iter().chain(extra.iter()).find(|(n, _)| *n == name).map(|(_, job)| *job)
}

/// The built-in job of that name.
pub fn lookup(name: &str) -> Option<Job> {
    lookup_with(name, &[])
}

/// The words after `xjob`, with optional extra host jobs.
pub fn run_with(args: &[String], extra: &[(&str, Job)]) -> ! {
    match args.first().map(String::as_str) {
        None => fail("no job given"),
        Some(name) => match lookup_with(name, extra) {
            Some(job) => job(&args[1..]),
            None => fail(&format!("unknown job {name}")),
        },
    }
}

/// The words after `xjob` (built-in jobs only).
pub fn run(args: &[String]) -> ! {
    run_with(args, &[])
}

fn fail(detail: &str) -> ! {
    println!("{}", json!({"ok": 0, "error": "usage", "detail": detail}));
    std::process::exit(1);
}

#[cfg(test)]
#[path = "../../../tests/components/screen/unit/xjob__tests.rs"]
mod tests;
