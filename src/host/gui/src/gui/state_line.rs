//! The window's state line on its output: written when it says something new, or when it was asked for (`M30-P05`).
//!
//! The window of a person asks the host for its state once a second, and a line followed every answer. While nothing changed
//! that was the same line again and again on the terminal the person started `lico gui` from (the owner's report of 2026-12-23;
//! measured: 29 of the 32 lines of 30 quiet seconds). A line that answers a command on the input, or that tells of an event, is
//! written as before; the line after an answer of the host is written when it differs from the line written last.

use std::io::Write;

/// What the window wrote last, and whether the next line after an answer of the host was asked for.
#[derive(Default)]
pub(crate) struct Said {
    last: String, // kept and written over: the line has one length for the life of a window, give or take the digits of its numbers
    asked: bool,
    formed: u64,
    written: u64,
}

impl Said {
    /// A command on the input asked for the state after the next answer of the host: that line is written whatever it says.
    pub(crate) fn ask(&mut self) {
        self.asked = true;
    }

    /// Whether this line is to be written. Only the line after an answer of the host (`loaded`) can be held back, and only
    /// while it repeats the line written last and no command asked for it.
    pub(crate) fn writes(&mut self, why: &str, line: &str) -> bool {
        self.formed += 1;
        let asked = why != "loaded" || std::mem::take(&mut self.asked);
        if !asked && self.last == line {
            return false;
        }
        self.last.clear();
        self.last.push_str(line);
        self.written += 1;
        true
    }

    /// For the dump: how many state lines were formed and how many of them were written.
    pub(crate) fn json(&self) -> serde_json::Value {
        serde_json::json!({"formed": self.formed, "written": self.written})
    }
}

impl super::App {
    pub(super) fn emit_state(&mut self, why: &str) {
        let line = format!(
            "{{\"ev\":\"state\",\"why\":\"{}\",\"session\":\"{}\",\"view_resident\":{},\"line_buffer_lines\":{},\"cursor\":{},\"subscribed\":{},\"dups\":{},\"gaps\":{},\"resyncs\":{},\"known_sessions\":{}}}",
            why, self.session, self.view.is_some(),
            self.view.as_ref().map_or(0, |v| v.lines.len()),
            self.cursor, self.subscribed, self.dups, self.gaps, self.resyncs, self.meta.len()
        );
        if self.ui.said.writes(why, &line) {
            println!("{line}");
            let _ = std::io::stdout().flush();
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/state_line_tests.rs"]
mod tests;
