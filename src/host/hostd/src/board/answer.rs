//! The person's answer and what follows it (M27-P02): the answer row, the delivery that tracks the telling, and the asker's acknowledgements. **For the host's own code only**: the window
//! (P04), a host-checked chat quote (P05) and the terminal command `lico decision answer` call `Board::answer` after they have checked who answers; no tool of an agent does.
//!
//! The counters of the telling live here, in the database, and not in memory: a restart between an answer and its telling loses nothing and resets nothing.

use super::cards::{option_ids, OTHER};
use super::store::{card_of, log, Board, Card, CARD_COLUMNS, MAX_BODY};
use super::{now_ms, Error};
use rusqlite::{params, OptionalExtension};

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub card: i64,
    pub option: String,
    pub note: String,
    pub by: String,
    pub at: i64,
}

/// Where the telling of one answered card stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivery {
    pub card: i64,
    pub lineage: String,
    pub answered_at: i64,
    pub told: i64,
    pub last_told_at: i64,
    /// When the first telling was made (0: not yet): the ten minutes of the stall count from here.
    pub first_told_at: i64,
    /// `pending`, `told`, `seen`, `started`, `done`, `stalled` or `waiting`.
    pub state: String,
    /// When the asker first acknowledged (0: not yet): the time from the answer to this is what the board shows.
    pub first_ack_at: i64,
    /// Whether the host compacted the asker's session to tell it (the cost of the telling).
    pub compacted: bool,
    /// How many turns the telling started (a notice to an idle session starts one; to a running one it is folded in and starts none).
    pub turns_started: i64,
}

fn delivery_of(r: &rusqlite::Row) -> rusqlite::Result<Delivery> {
    Ok(Delivery { card: r.get(0)?, lineage: r.get(1)?, answered_at: r.get(2)?, told: r.get(3)?, last_told_at: r.get(4)?, first_told_at: r.get(5)?, state: r.get(6)?, first_ack_at: r.get(7)?, compacted: r.get::<_, i64>(8)? != 0, turns_started: r.get(9)? })
}

const DELIVERY_COLUMNS: &str = "card, lineage, answered_at, told, last_told_at, first_told_at, state, first_ack_at, compacted, turns_started";

/// The kinds of acknowledgement, in the order they happen: the asker saw the answer, started the work, finished it.
const ACKS: [&str; 3] = ["seen", "started", "done"];

/// How far a delivery has come: told or not is 0 or 1, then the acknowledgements.
fn rank(state: &str) -> usize {
    match ACKS.iter().position(|k| *k == state) {
        Some(i) => i + 2,
        None => usize::from(matches!(state, "told" | "stalled")),
    }
}

impl Board {
    /// The person's answer to an open card: one of the card's option ids, or `other` with a note. The answer row, the change of the card, the delivery that tracks the telling and the event are
    /// one transaction. `by` says who answered (`window`, `terminal`, `chat`).
    pub fn answer(&mut self, card: i64, option: &str, note: &str, by: &str) -> Result<Card, Error> {
        if option.is_empty() || option.len() > 64 || note.len() > MAX_BODY || by.is_empty() || by.len() > 64 {
            return Err(Error::Refused("bad_answer"));
        }
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let row = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [card], card_of).optional()?.ok_or(Error::NotFound)?;
        if row.state != "open" {
            return Err(Error::Refused("not_open"));
        }
        if option == OTHER {
            if note.trim().is_empty() {
                return Err(Error::Refused("note_needed"));
            }
        } else if !option_ids(&row.options).iter().any(|id| id == option) {
            return Err(Error::Refused("bad_option"));
        }
        tx.execute("UPDATE cards SET state = 'answered', ver = ver + 1, updated_at = ?1 WHERE id = ?2", params![now, card])?;
        tx.execute("INSERT INTO answers(card, option, note, by, at) VALUES (?1, ?2, ?3, ?4, ?5)", params![card, option, note, by, now])?;
        // a card nobody asked (made by a person's command) has no one to tell: it waits
        let state = if row.asker.is_empty() { "waiting" } else { "pending" };
        tx.execute("INSERT INTO deliveries(card, lineage, answered_at, state) VALUES (?1, ?2, ?3, ?4)", params![card, row.asker, now, state])?;
        log(&tx, now, "card.answered", Some(card), "", option)?;
        let answered = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [card], card_of)?;
        tx.commit()?;
        Ok(answered)
    }

    /// The answer a card has (there is at most one: a card is answered once).
    pub fn answer_get(&self, card: i64) -> Result<Answer, Error> {
        self.conn
            .query_row("SELECT card, option, note, by, at FROM answers WHERE card = ?", [card], |r| Ok(Answer { card: r.get(0)?, option: r.get(1)?, note: r.get(2)?, by: r.get(3)?, at: r.get(4)? }))
            .optional()?
            .ok_or(Error::NotFound)
    }

    pub fn delivery_get(&self, card: i64) -> Result<Delivery, Error> {
        self.conn.query_row(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE card = ?"), [card], delivery_of).optional()?.ok_or(Error::NotFound)
    }

    /// The deliveries the tick has to look at: not yet told, told and not acknowledged, or waiting for a session. In the order the cards were answered.
    pub fn deliveries_live(&self) -> Result<Vec<Delivery>, Error> {
        let mut stmt = self.conn.prepare(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE state IN ('pending','told','waiting') ORDER BY answered_at, card"))?;
        let rows = stmt.query_map([], delivery_of)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Every delivery of the cards of one asker (the lineage), newest last: what the asker waits on or has been told.
    pub fn deliveries_of(&self, lineage: &str) -> Result<Vec<Delivery>, Error> {
        let mut stmt = self.conn.prepare(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE lineage = ? ORDER BY card"))?;
        let rows = stmt.query_map([lineage], delivery_of)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// The host has told the asker's session (at `at`). `compacted` says it compacted the session first, `started_turn` that the notice started a turn (it was idle). Counted and logged in one
    /// transaction. Only a delivery that is not acknowledged can be told again.
    pub fn delivery_told(&mut self, card: i64, at: i64, compacted: bool, started_turn: bool) -> Result<Delivery, Error> {
        let tx = self.conn.transaction()?;
        let have = tx.query_row(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE card = ?"), [card], delivery_of).optional()?.ok_or(Error::NotFound)?;
        if !matches!(have.state.as_str(), "pending" | "told" | "waiting" | "stalled") {
            return Err(Error::Refused("already_acknowledged"));
        }
        tx.execute(
            "UPDATE deliveries SET told = told + 1, last_told_at = ?1, first_told_at = CASE WHEN first_told_at = 0 THEN ?1 ELSE first_told_at END, state = CASE WHEN state = 'stalled' THEN 'stalled' ELSE 'told' END, compacted = compacted OR ?2, turns_started = turns_started + ?3 WHERE card = ?4",
            params![at, compacted, i64::from(started_turn), card],
        )?;
        log(&tx, at, "delivery.told", Some(card), &have.lineage, &format!("{}{}", have.told + 1, if compacted { " compacted" } else { "" }))?;
        let now = tx.query_row(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE card = ?"), [card], delivery_of)?;
        tx.commit()?;
        Ok(now)
    }

    /// The delivery cannot be made now: no session of the lineage is live, or the session is over the person's limit. Only a delivery that is not told and not acknowledged goes to `waiting`;
    /// asking again is not an error.
    pub fn delivery_wait(&mut self, card: i64, at: i64) -> Result<Delivery, Error> {
        let tx = self.conn.transaction()?;
        let have = tx.query_row(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE card = ?"), [card], delivery_of).optional()?.ok_or(Error::NotFound)?;
        if have.state == "pending" {
            tx.execute("UPDATE deliveries SET state = 'waiting' WHERE card = ?", [card])?;
            log(&tx, at, "delivery.waiting", Some(card), &have.lineage, "")?;
        } else if have.state != "waiting" {
            return Err(Error::Refused("wrong_state"));
        }
        let now = tx.query_row(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE card = ?"), [card], delivery_of)?;
        tx.commit()?;
        Ok(now)
    }

    /// Told and not acknowledged for too long: `stalled`, never silently (an event says so). Only a told delivery stalls.
    pub fn delivery_stall(&mut self, card: i64, at: i64) -> Result<Delivery, Error> {
        let tx = self.conn.transaction()?;
        let have = tx.query_row(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE card = ?"), [card], delivery_of).optional()?.ok_or(Error::NotFound)?;
        if have.state != "told" {
            return Err(Error::Refused("wrong_state"));
        }
        tx.execute("UPDATE deliveries SET state = 'stalled' WHERE card = ?", [card])?;
        log(&tx, at, "delivery.stalled", Some(card), &have.lineage, &format!("{} told", have.told))?;
        let now = tx.query_row(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE card = ?"), [card], delivery_of)?;
        tx.commit()?;
        Ok(now)
    }

    /// The asker says it has seen the answer, started the work, or finished it (`done` also closes the card). Only the asker; an acknowledgement that is not further than the delivery already is
    /// changes nothing (a repeated call is not an error).
    pub fn ack(&mut self, card: i64, asker: &str, kind: &str) -> Result<Delivery, Error> {
        if !ACKS.contains(&kind) {
            return Err(Error::Refused("bad_ack"));
        }
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let row = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [card], card_of).optional()?.ok_or(Error::NotFound)?;
        if row.asker != asker {
            return Err(Error::Refused("not_asker"));
        }
        let have = tx.query_row(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE card = ?"), [card], delivery_of).optional()?.ok_or(Error::Refused("not_answered"))?;
        if rank(kind) > rank(&have.state) {
            tx.execute("UPDATE deliveries SET state = ?1, first_ack_at = CASE WHEN first_ack_at = 0 THEN ?2 ELSE first_ack_at END WHERE card = ?3", params![kind, now, card])?;
            log(&tx, now, &format!("delivery.{kind}"), Some(card), asker, "")?;
            if kind == "done" {
                tx.execute("UPDATE cards SET state = 'done', ver = ver + 1, updated_at = ?1 WHERE id = ?2 AND state = 'answered'", params![now, card])?;
                log(&tx, now, "card.done", Some(card), asker, "")?;
            }
        }
        let after = tx.query_row(&format!("SELECT {DELIVERY_COLUMNS} FROM deliveries WHERE card = ?"), [card], delivery_of)?;
        tx.commit()?;
        Ok(after)
    }

    /// The answered cards that wait for a session of their lineage (`waiting`) and have not yet been shown to `key` (a session and its generation): at most `limit`, in the order they were answered. They are
    /// marked as shown in the same transaction, so a restart does not show them again to the same session.
    pub fn waiting_not_shown(&mut self, key: &str, limit: i64) -> Result<Vec<(Card, Answer)>, Error> {
        let tx = self.conn.transaction()?;
        let ids: Vec<i64> = {
            let mut stmt = tx.prepare("SELECT d.card FROM deliveries d WHERE d.state = 'waiting' AND NOT EXISTS (SELECT 1 FROM events e WHERE e.kind = 'delivery.shown' AND e.card = d.card AND e.session = ?1) ORDER BY d.answered_at, d.card LIMIT ?2")?;
            let rows = stmt.query_map(params![key, limit.clamp(1, 20)], |r| r.get(0))?.collect::<Result<Vec<_>, _>>()?;
            rows
        };
        let mut out = Vec::with_capacity(ids.len());
        let now = now_ms();
        for id in ids {
            let card = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [id], card_of)?;
            let answer = tx.query_row("SELECT card, option, note, by, at FROM answers WHERE card = ?", [id], |r| Ok(Answer { card: r.get(0)?, option: r.get(1)?, note: r.get(2)?, by: r.get(3)?, at: r.get(4)? }))?;
            log(&tx, now, "delivery.shown", Some(id), key, "")?;
            out.push((card, answer));
        }
        tx.commit()?;
        Ok(out)
    }
}
