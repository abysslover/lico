//! The words of a hand-over whose shortening failed (M36-P08). agy tries a summary that failed again with its next question to the model, whatever that comes from, and goes on in the short conversation without a word
//! (measured with 1.6.5). So the words are kept beside the hand-over, for the one program that was asked, until its transcript says that it is short, or the person asks once more. On the disk, so that the next build
//! of the host has them too.

use serde_json::{json, Value};

use super::*;

const ENDING: &str = "late";

/// The conversation of `s` is as it was, and may still be made short: the words that stand there now know it up to the record `known`.
pub(crate) fn keeps(shared: &Shared, s: &Session, known: i64) {
    let Some(place) = place(shared, &s.id) else { return };
    let Some((_, later)) = stand(&place) else { return };
    let same = kept(&place.with_extension("same")).and_then(|said| said.split_once('\n').map(|(_, text)| text.to_string()));
    let _ = written(&place.with_extension(ENDING), &json!({"pid": s.agent_pid, "known": known, "same": same, "later": later}).to_string());
}

/// It is short now: the words stand there again, for the program of `s`. The last record that they know.
pub(crate) fn comes(shared: &Shared, s: &Session) -> Option<i64> {
    let said: Value = serde_json::from_str(&kept(&place(shared, &s.id)?.with_extension(ENDING))?).ok().filter(|said: &Value| said["pid"] == s.agent_pid)?;
    let known = said["known"].as_i64()?;
    made(shared, &s.id, known, said["later"].as_str()?).ok()?.stands(s).ok()?;
    if let Some(same) = said["same"].as_str() { for_the_same(shared, s, same); }
    Some(known)
}

/// Another hand-over is tried, or the session is gone.
pub(super) fn forgotten(place: &Path) { let _ = std::fs::remove_file(place.with_extension(ENDING)); }
