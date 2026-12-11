//! `turns` of a chat: the visible user and assistant messages of its transcript, counted by a bounded stream.
//! A transcript over `MAX_BYTES` or `MAX_LINES` has no count (`None`: unknown), never a wrong one. Only the items of a returned page are counted,
//! and a small cache keyed by (file, modification time, size) keeps a repeated listing from reading the files again. A compressed Codex record (`.jsonl.zst`, `M25-P34`) is counted from
//! what it holds decoded, with the same bounds: more than `MAX_BYTES` decoded, or a record that does not decode, has no count.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

use super::open_regular_nofollow;
use lico_sayings::{claude_msg_text, codex_msg_text};

pub(super) const MAX_BYTES: u64 = 8 * 1024 * 1024;
pub(super) const MAX_LINES: usize = 100_000;
const CACHE_ENTRIES: usize = 512;

type Cache = HashMap<PathBuf, (u64, u64, Option<u32>)>;

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The turns of the transcript `path` of a `provider` chat, or `None` when it cannot be read or is over the bound.
pub(super) fn count(provider: &str, path: &Path) -> Option<u32> {
    let (file, len, mtime) = open_regular_nofollow(path)?;
    if let Some(&(m, l, n)) = cache().lock().unwrap().get(path) {
        if m == mtime && l == len {
            return n;
        }
    }
    let packed = path.as_os_str().as_encoded_bytes().ends_with(b".jsonl.zst");
    let counted = if len > MAX_BYTES {
        None // a compressed record this long holds more than the bound decoded, too
    } else if packed {
        count_packed(provider, file.take(len))
    } else {
        count_lines(provider, BufReader::new(file.take(MAX_BYTES)))
    };
    let mut table = cache().lock().unwrap();
    if table.len() >= CACHE_ENTRIES {
        table.clear();
    }
    table.insert(path.to_path_buf(), (mtime, len, counted));
    counted
}

/// The turns of a compressed record: what it holds is decoded (at most `MAX_BYTES` of it, so at most that much memory) and counted as a plain record is. A record that is cut off, does not decode
/// or holds more than the bound has no count: a failure is never taken for the end of the record.
fn count_packed(provider: &str, file: impl Read) -> Option<u32> {
    let mut decoded = Vec::new();
    crate::records::compressed_stream(file, MAX_BYTES).read_to_end(&mut decoded).ok()?;
    count_lines(provider, decoded.as_slice())
}

/// Count the messages of a transcript read as lines: a Claude `user` or `assistant` record with text, a Codex `response_item` message with text
/// (tool results, tool calls, side chains and the program's own context text do not count).
pub(super) fn count_lines(provider: &str, reader: impl BufRead) -> Option<u32> {
    let mut turns = 0u32;
    for (index, line) in reader.lines().enumerate() {
        if index >= MAX_LINES {
            return None;
        }
        let Ok(line) = line else { continue };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        let counts = if provider == "claude" {
            match v.get("type").and_then(Value::as_str) {
                Some(role @ ("user" | "assistant")) => claude_msg_text(&v, role == "user").is_some(),
                _ => false,
            }
        } else {
            codex_msg_text(&v).is_some()
        };
        turns += u32::from(counts);
    }
    Some(turns)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> std::io::Cursor<Vec<u8>> {
        std::io::Cursor::new(text.as_bytes().to_vec())
    }

    #[test]
    fn claude_counts_text_messages_and_not_tool_calls_or_tool_results_or_side_chains() {
        let text = r#"{"type":"user","message":{"role":"user","content":"q"}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"a"}]}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t","name":"Bash","input":{}}]}}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"ok"}]}}
{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"side"}]}}
not json at all
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"b"}]}}
"#;
        assert_eq!(count_lines("claude", lines(text)), Some(3));
    }

    #[test]
    fn a_command_without_words_its_output_and_orcas_wake_up_are_no_turn_and_a_command_with_words_is_one() {
        let text = r#"{"type":"user","message":{"role":"user","content":"<command-name>/model</command-name>\n<command-message>model</command-message>\n<command-args></command-args>"}}
{"type":"user","message":{"role":"user","content":"<local-command-stdout>Kept model as `Sonnet`</local-command-stdout>"}}
{"type":"user","message":{"role":"user","content":"You have 1 orchestration message. Run `orca orchestration check --terminal term_1`."}}
{"type":"user","message":{"role":"user","content":"<command-name>/orchestration</command-name>\n<command-args>fix the bug</command-args>"}}
{"type":"user","message":{"role":"user","content":"plan the release"}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}}
"#;
        assert_eq!(count_lines("claude", lines(text)), Some(3), "the command with words, the question and the answer");
    }

    #[test]
    fn codex_counts_messages_and_not_the_programs_own_context() {
        let text = r#"{"type":"session_meta","payload":{"id":"x","cwd":"/w"}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>\n<cwd>/w</cwd>"}]}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"q"}]}}
{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"a"}]}}
{"type":"response_item","payload":{"type":"function_call","name":"shell"}}
"#;
        assert_eq!(count_lines("codex", lines(text)), Some(2));
    }

    #[test]
    fn a_compressed_record_is_counted_as_its_plain_form_and_one_that_is_cut_off_or_holds_more_than_the_bound_has_no_count() {
        let dir = std::env::temp_dir().join(format!("lico_turns_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let whole = crate::records::fixture("codex_400");
        let mut plain = Vec::new();
        crate::records::compressed_stream(whole, u64::MAX).read_to_end(&mut plain).unwrap();
        assert_eq!(count_lines("codex", plain.as_slice()), Some(800), "400 questions and 400 answers");
        assert_eq!(count("codex", &put("a.jsonl.zst", whole)), Some(800), "the same count from the compressed record");
        assert_eq!(count("codex", &put("b.jsonl.zst", &whole[..whole.len() / 2])), None, "a record that is cut off has no count, not the count of its first half");
        assert_eq!(count("codex", &put("c.jsonl.zst", crate::records::fixture("window_8m"))), None, "406 bytes that hold 12 MiB are over the bound of 8 MiB decoded");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_transcript_over_the_line_bound_has_no_count() {
        let one = "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"q\"}}\n";
        assert_eq!(count_lines("claude", lines(&one.repeat(MAX_LINES))), Some(MAX_LINES as u32));
        assert_eq!(count_lines("claude", lines(&one.repeat(MAX_LINES + 1))), None);
    }
}
