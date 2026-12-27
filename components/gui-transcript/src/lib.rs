//! Pure GUI transcript model: line classification and styling (`transcript`, `header`),
//! conversation blocks and timestamp formatting (`blocks`), collapsible tool/command cards
//! (`tool_fold`), conversation block folding (`block_fold`), and timestamp query cache / gutter
//! rendering (`times`). Zero dependency on `lico-gui` or `lico-host`.

pub mod block_fold;
pub mod blocks;
pub mod header;
pub mod marks;
pub mod times;
pub mod tool_fold;
pub mod transcript;

/// Host callbacks needed by pure transcript/times models when running inside `lico-gui`.
pub trait TranscriptHost {
    /// Strip `[call done]` display markers from a line, returning `None` if the line becomes empty.
    fn strip_call_done_display_line(&self, line: &str) -> Option<String> {
        Some(line.to_string())
    }

    /// Wake the host event loop when visible lines have unknown timestamps.
    fn request_fast_times(&self) {}
}

impl TranscriptHost for () {}
