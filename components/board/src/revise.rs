//! Changing what was answered (M27-P04, D13). **The person changes an answer**: a new row of the same card (the earlier answers stay readable, the table is append-only), the card's version rises, and the
//! person says whether the asker's session is told. **The asker amends its own answered card** (a decision that rested on wrong information on its side): the card goes back to open with the reason, the
//! earlier answer stays in the history, and the person answers again with `Board::answer`.
//!
//! What the session is told is never the card again: a change sets `change_due` on a delivery that was told, and the tick (`decision_tell`) tells one short line, once, only into a turn that runs. Changes
//! made before that line goes out fold into one, because the line says what the session was last told (`told_option`) and what stands now.

use super::answer::{answer_of, check_answer, check_shape, put_answer, Answer, ANSWER_COLUMNS};
use super::cards::MAX_OPEN_PER_ASKER;
use super::store::{card_of, log, Board, Card, CARD_COLUMNS};
use super::{now_ms, Error};
use rusqlite::{params, OptionalExtension};

/// The longest reason an asker gives when it amends its card.
pub const MAX_AMEND_NOTE: usize = 500;

impl Board {
    /// The person changes the answer of an answered card: `option` and `note` as in `answer`, `tell` whether the asker's session is told of the change (the tick box of the window; true by default
    /// everywhere else). A change recorded with `tell` false leaves the delivery untouched. A card that is open (never answered, or amended) has nothing to change, and a closed one cannot be
    /// changed, except one that was decided automatically: the person sees it only afterwards, and a change that is told opens it for its asker again.
    pub fn change(&mut self, card: i64, option: &str, note: &str, tell: bool, by: &str) -> Result<Card, Error> {
        check_shape(option, note, by)?;
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let row = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [card], card_of).optional()?.ok_or(Error::NotFound)?;
        let by_whom: Option<String> = tx.query_row("SELECT by FROM answers WHERE card = ? ORDER BY seq DESC LIMIT 1", [card], |r| r.get(0)).optional()?;
        match row.state.as_str() {
            "answered" => {}
            "done" if by_whom.as_deref() == Some(super::auto::AUTO) => {} // nobody but the asker has seen it (`auto.rs`)
            "open" => return Err(Error::Refused("not_answered")),
            _ => return Err(Error::Refused("not_changeable")),
        }
        check_answer(&row, option, note, by)?;
        tx.execute("UPDATE cards SET ver = ver + 1, updated_at = ?1, state = CASE WHEN ?3 THEN 'answered' ELSE state END WHERE id = ?2", params![now, card, tell])?;
        put_answer(&tx, card, option, note, by, tell, now)?;
        if tell {
            // only a session that was told has anything to hear; one that was not told yet gets the newest answer with its first telling
            tx.execute("UPDATE deliveries SET change_due = 1, state = CASE state WHEN 'done' THEN 'told' ELSE state END WHERE card = ? AND told > 0", [card])?;
        }
        log(&tx, now, "card.answer_changed", Some(card), "", &format!("{option}{}", if tell { "" } else { " untold" }))?;
        let changed = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [card], card_of)?;
        tx.commit()?;
        Ok(changed)
    }

    /// The asker takes its answered card back for a correction: the card is open again, says who amended it and why, and the person answers once more. Only the asker, only an answered card (not a closed
    /// one), and only while the asker has room for one more open card. The earlier answer stays in the history; what the session was told stays as it was, and it is not told of its own amend.
    pub fn amend(&mut self, card: i64, asker: &str, note: &str) -> Result<Card, Error> {
        if note.trim().is_empty() || note.len() > MAX_AMEND_NOTE {
            return Err(Error::Refused("bad_note"));
        }
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let row = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [card], card_of).optional()?.ok_or(Error::NotFound)?;
        if row.asker != asker {
            return Err(Error::Refused("not_asker"));
        }
        match row.state.as_str() {
            "answered" => {}
            "open" => return Err(Error::Refused("not_answered")),
            _ => return Err(Error::Refused("not_amendable")),
        }
        let open: i64 = tx.query_row("SELECT count(*) FROM cards WHERE asker = ?1 AND state = 'open'", [asker], |r| r.get(0))?;
        if open >= MAX_OPEN_PER_ASKER {
            return Err(Error::Refused("too_many_open"));
        }
        tx.execute("UPDATE cards SET state = 'open', ver = ver + 1, updated_at = ?1, amended_by = ?2, amend_note = ?3 WHERE id = ?4", params![now, asker, note.trim(), card])?;
        // a change that was waiting to be told is moot: the answer it was about no longer stands
        tx.execute("UPDATE deliveries SET change_due = 0 WHERE card = ?", [card])?;
        log(&tx, now, "card.amended", Some(card), asker, note.trim())?;
        let amended = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [card], card_of)?;
        tx.commit()?;
        Ok(amended)
    }

    /// Every answer the card ever had, oldest first (an amended card has all of them in the past and none that stands).
    pub fn answers_of(&self, card: i64) -> Result<Vec<Answer>, Error> {
        let mut stmt = self.conn.prepare(&format!("SELECT {ANSWER_COLUMNS} FROM answers WHERE card = ? ORDER BY seq"))?;
        let rows = stmt.query_map([card], answer_of)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}
