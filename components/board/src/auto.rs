//! Automatic decisions (M33-P48, the owner's words of 2026-12-29): while the person is away, for the night say, a card is answered with what its asker recommends, so that the work goes on. The person
//! turns it on and off with the switch beside the Call tab; it is off until then, and no tool of an agent turns it on.
//!
//! It takes the place of the answer and of nothing else. The asker asks as often as before, and the card stands on the board like every other one. **Who decided is never lost**: the answer's `by` is
//! `AUTO`, the rows of the answers are never altered, and a card whose answer nobody has looked at yet stands in a tab of its own (`Tab::Automatic`) until the person keeps it or changes it. A change is
//! told to the session also when it rests and also when it had closed the card (`revise.rs`, `decision_tell`): it corrects what the person did not mean.

use super::cards::option_ids;
use super::store::Board;
use super::{Error, Path};
use std::io::Write;

/// Who answered, when nobody did: the `by` of an automatic decision.
pub const AUTO: &str = "auto";
/// How long after the switch was turned on the first card is answered: the time to turn it off again when it was pressed by mistake.
pub const GRACE_MS: i64 = 5_000;
/// The file of the state folder that says since when it is on (its milliseconds); there is none while it is off.
const FILE: &str = "automatic_decisions";

/// Since when automatic decisions are on, or none while they are off. What cannot be read is off.
pub fn since(state: &Path) -> Option<i64> {
    std::fs::read_to_string(state.join(FILE)).ok()?.trim().parse().ok()
}

/// Turns it on (from `now`; one that is on already stays on since it was) or off.
pub fn set(state: &Path, on: bool, now: i64) -> std::io::Result<()> {
    let place = state.join(FILE);
    if !on {
        return match std::fs::remove_file(&place) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if since(state).is_some() {
        return Ok(());
    }
    let next = state.join(format!("{FILE}.new"));
    let mut file = std::fs::File::create(&next)?;
    file.write_all(now.to_string().as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&next, &place)
}

/// Whether cards are answered now.
pub fn decides(state: &Path, now: i64) -> bool {
    since(state).is_some_and(|since| now - since >= GRACE_MS)
}

/// The option a recommendation begins with (`A. it is small`), by its id.
pub fn recommended(options: &str, recommendation: &str) -> Option<String> {
    let said = recommendation.trim_start();
    let named = |id: &String| said.get(..id.len()).is_some_and(|head| head.eq_ignore_ascii_case(id)) && !said[id.len()..].starts_with(|c: char| c.is_ascii_alphanumeric());
    option_ids(options).into_iter().filter(|id| !id.is_empty()).find(named)
}

/// The condition that the answer `a` is the newest of its card and was automatic. It begins at the answers that were: a few of them, whatever the board holds.
const STANDS: &str = "a.by = 'auto' AND NOT EXISTS (SELECT 1 FROM answers later WHERE later.card = a.card AND later.seq > a.seq)";

impl Board {
    /// Answers every open card with what its asker recommends: the cards and the options taken. A card that recommends none of its options waits for the person.
    pub fn decide_open(&mut self) -> Result<Vec<(i64, String)>, Error> {
        let mut decided = Vec::new();
        for card in self.cards_of(None, Some("open"), 200)? {
            let Some(option) = recommended(&card.options, &card.recommendation) else { continue };
            match self.answer(card.id, &option, "", AUTO) {
                Ok(_) => decided.push((card.id, option)),
                Err(Error::Refused(_) | Error::NotFound) => {} // the person or the asker was faster
                Err(other) => return Err(other),
            }
        }
        Ok(decided)
    }

    /// How many cards stand on an automatic answer the person has not looked at.
    pub fn automatic_left(&self) -> Result<i64, Error> {
        Ok(self.conn.query_row(&format!("SELECT count(*) FROM answers a JOIN cards c ON c.id = a.card WHERE {STANDS} AND c.state IN ('answered','done')"), [], |r| r.get(0))?)
    }

    /// Whether the answer that stands is the person's and corrects an automatic one.
    pub fn corrects_automatic(&self, card: i64) -> Result<bool, Error> {
        let all = self.answers_of(card)?;
        Ok(all.last().is_some_and(|now| now.by != AUTO) && all.iter().any(|a| a.by == AUTO))
    }
}
