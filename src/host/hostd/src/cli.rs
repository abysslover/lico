//! Thin `hostd` adapter over `lico_cli::cli`, supplying `BrowserCliPort` and `DisplayCliPort`.

use serde_json::Value;
use std::path::Path;

pub use lico_cli::cli::USAGE;

struct HostBrowserCli;

impl lico_cli::cli::BrowserCliPort for HostBrowserCli {
    fn request(&self, args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
        crate::browser_cli::request(args, cwd)
    }

    fn installing_line(&self, reply: &Value) -> Option<String> {
        crate::browser_cli::installing_line(reply)
    }

    fn finished_line(&self, row: &Value) -> String {
        crate::browser_cli::finished_line(row)
    }
}

struct HostDisplayCli;

impl lico_cli::cli::DisplayCliPort for HostDisplayCli {
    fn cli(&self, args: &[String], socket: &str) -> ! {
        crate::vdisplay::cli(args, socket)
    }
}

/// Dispatches the `lico` CLI using the host's `browser_cli` and `vdisplay` implementations.
pub fn run(args: Vec<String>) {
    lico_cli::cli::run_with(args, &HostBrowserCli, &HostDisplayCli);
}
