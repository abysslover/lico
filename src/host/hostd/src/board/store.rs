//! The verbs of the board: cards, answers, events and notes. No caller gets SQL. Every write that changes a row carries the version it read (`Stale` tells the current one), `answers` and `events` are
//! append-only by the triggers of `schema`, and a change and its event are one transaction, so a refused or interrupted write leaves nothing half done.

use super::{db, now_ms, Error};
use rusqlite::{params, Connection, OptionalExtension};

pub const MAX_TITLE: usize = 200;
pub const MAX_BODY: usize = 64 * 1024;
pub const MAX_OPTIONS: usize = 16 * 1024;
#[cfg(test)] // read by `event_add` below
pub const MAX_EVENT_BODY: usize = 16 * 1024;
pub const MAX_NOTE: usize = 64 * 1024;
pub const MAX_CARDS: i64 = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: i64,
    pub ver: i64,
    pub title: String,
    pub body: String,
    /// A JSON array as text, the options of the card.
    pub options: String,
    pub state: String,
    pub asker: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A card to make (`id: None`) or to change (`id` and the `expect_ver` it was read at).
pub struct NewCard<'a> {
    pub id: Option<i64>,
    pub expect_ver: Option<i64>,
    pub title: &'a str,
    pub body: &'a str,
    pub options: &'a str,
    pub asker: &'a str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub key: String,
    pub ver: i64,
    pub text: String,
    pub updated_at: i64,
}

#[derive(Debug, PartialEq)]
pub struct Counts {
    pub cards: i64,
    pub open: i64,
    pub answers: i64,
    pub events: i64,
    pub notes: i64,
}

pub struct Board {
    pub(super) conn: Connection,
}

fn valid_options(text: &str) -> bool {
    text.len() <= MAX_OPTIONS && matches!(serde_json::from_str::<serde_json::Value>(text), Ok(serde_json::Value::Array(a)) if a.len() <= 12)
}

fn valid_name(text: &str, longest: usize) -> bool {
    !text.is_empty() && text.len() <= longest && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
}

fn card_of(r: &rusqlite::Row) -> rusqlite::Result<Card> {
    Ok(Card { id: r.get(0)?, ver: r.get(1)?, title: r.get(2)?, body: r.get(3)?, options: r.get(4)?, state: r.get(5)?, asker: r.get(6)?, created_at: r.get(7)?, updated_at: r.get(8)? })
}

const CARD_COLUMNS: &str = "id, ver, title, body, options, state, asker, created_at, updated_at";

impl Board {
    pub fn open(path: &std::path::Path) -> Result<Board, Error> {
        Ok(Board { conn: db::open(path)? })
    }

    pub fn check(&self) -> Result<Vec<String>, Error> {
        db::check(&self.conn)
    }

    pub fn counts(&self) -> Result<Counts, Error> {
        let one = |sql: &str| -> Result<i64, Error> { Ok(self.conn.query_row(sql, [], |r| r.get(0))?) };
        Ok(Counts {
            cards: one("SELECT count(*) FROM cards")?,
            open: one("SELECT count(*) FROM cards WHERE state = 'open'")?,
            answers: one("SELECT count(*) FROM answers")?,
            events: one("SELECT count(*) FROM events")?,
            notes: one("SELECT count(*) FROM notes")?,
        })
    }

    pub fn card_get(&self, id: i64) -> Result<Card, Error> {
        self.conn.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [id], card_of).optional()?.ok_or(Error::NotFound)
    }

    /// Cards in the order they were made, `after` the id given (0 for the first page), at most `limit` (1..=500), of one state or of all.
    pub fn card_list(&self, state: Option<&str>, after: i64, limit: i64) -> Result<Vec<Card>, Error> {
        let limit = limit.clamp(1, 500);
        let mut stmt = self.conn.prepare(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id > ?1 AND (?2 IS NULL OR state = ?2) ORDER BY id LIMIT ?3"))?;
        let rows = stmt.query_map(params![after, state, limit], card_of)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Make a card, or change an open one at the version it was read at. A card that has an answer is not edited (its words are what the answer was about).
    pub fn card_put(&mut self, new: &NewCard) -> Result<Card, Error> {
        if new.title.is_empty() || new.title.len() > MAX_TITLE || new.body.len() > MAX_BODY || !valid_options(new.options) {
            return Err(Error::Refused("bad_card"));
        }
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let id = match new.id {
            None => {
                let cards: i64 = tx.query_row("SELECT count(*) FROM cards", [], |r| r.get(0))?;
                if cards >= MAX_CARDS {
                    return Err(Error::Refused("board_full"));
                }
                tx.execute("INSERT INTO cards(title, body, options, asker, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)", params![new.title, new.body, new.options, new.asker, now])?;
                tx.last_insert_rowid()
            }
            Some(id) => {
                let expect = new.expect_ver.ok_or(Error::Refused("version_needed"))?;
                let changed = tx.execute("UPDATE cards SET title = ?1, body = ?2, options = ?3, ver = ver + 1, updated_at = ?4 WHERE id = ?5 AND ver = ?6 AND state = 'open'", params![new.title, new.body, new.options, now, id, expect])?;
                if changed == 0 {
                    let now_row: Option<(i64, String)> = tx.query_row("SELECT ver, state FROM cards WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
                    return Err(match now_row {
                        None => Error::NotFound,
                        Some((ver, _)) if ver != expect => Error::Stale { current: ver },
                        Some(_) => Error::Refused("not_open"),
                    });
                }
                id
            }
        };
        tx.execute("INSERT INTO events(at, kind, card, session, body) VALUES (?1, ?2, ?3, ?4, '')", params![now, if new.id.is_some() { "card.changed" } else { "card.made" }, id, new.asker])?;
        let card = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [id], card_of)?;
        tx.commit()?;
        Ok(card)
    }

    /// Close a card nobody needs any more (`withdrawn`), by the version it was read at. Only an open card can be withdrawn.
    pub fn card_withdraw(&mut self, id: i64, expect_ver: i64, session: &str) -> Result<Card, Error> {
        self.card_state(id, expect_ver, "open", "withdrawn", "card.withdrawn", session)
    }

    /// The work of an answered card is carried out (`done`).
    #[cfg(test)] // host-internal: the host's own code calls it from M27-P02 (delivery) and M27-P04 (the window's answer); no operation of the board does
    pub fn card_done(&mut self, id: i64, expect_ver: i64, session: &str) -> Result<Card, Error> {
        self.card_state(id, expect_ver, "answered", "done", "card.done", session)
    }

    fn card_state(&mut self, id: i64, expect_ver: i64, from: &str, to: &str, kind: &str, session: &str) -> Result<Card, Error> {
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let changed = tx.execute("UPDATE cards SET state = ?1, ver = ver + 1, updated_at = ?2 WHERE id = ?3 AND ver = ?4 AND state = ?5", params![to, now, id, expect_ver, from])?;
        if changed == 0 {
            let row: Option<i64> = tx.query_row("SELECT ver FROM cards WHERE id = ?", [id], |r| r.get(0)).optional()?;
            return Err(match row {
                None => Error::NotFound,
                Some(ver) if ver != expect_ver => Error::Stale { current: ver },
                Some(_) => Error::Refused("wrong_state"),
            });
        }
        tx.execute("INSERT INTO events(at, kind, card, session, body) VALUES (?1, ?2, ?3, ?4, '')", params![now, kind, id, session])?;
        let card = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [id], card_of)?;
        tx.commit()?;
        Ok(card)
    }

    /// The person's answer to an open card: the answer row, the card's change of state and the event are one transaction. **For the host's own code only**, after it has checked who answers; no
    /// operation of the protocol calls it in P01.
    #[cfg(test)] // host-internal: the host's own code calls it from M27-P02 (delivery) and M27-P04 (the window's answer); no operation of the board does
    pub fn answer(&mut self, card: i64, option: &str, note: &str, by: &str) -> Result<Card, Error> {
        if option.is_empty() || option.len() > 64 || note.len() > MAX_BODY || by.is_empty() {
            return Err(Error::Refused("bad_answer"));
        }
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let changed = tx.execute("UPDATE cards SET state = 'answered', ver = ver + 1, updated_at = ?1 WHERE id = ?2 AND state = 'open'", params![now, card])?;
        if changed == 0 {
            let exists: Option<i64> = tx.query_row("SELECT id FROM cards WHERE id = ?", [card], |r| r.get(0)).optional()?;
            return Err(if exists.is_none() { Error::NotFound } else { Error::Refused("not_open") });
        }
        tx.execute("INSERT INTO answers(card, option, note, by, at) VALUES (?1, ?2, ?3, ?4, ?5)", params![card, option, note, by, now])?;
        tx.execute("INSERT INTO events(at, kind, card, session, body) VALUES (?1, 'card.answered', ?2, '', ?3)", params![now, card, option])?;
        let card = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [card], card_of)?;
        tx.commit()?;
        Ok(card)
    }

    /// Add a line to the log of the board. `kind` is a short lowercase name (`card.made`, `told`, ...).
    #[cfg(test)] // host-internal: the host's own code calls it from M27-P02 (delivery) and M27-P04 (the window's answer); no operation of the board does
    pub fn event_add(&mut self, kind: &str, card: Option<i64>, session: &str, body: &str) -> Result<i64, Error> {
        if !valid_name(kind, 64) || body.len() > MAX_EVENT_BODY || session.len() > 64 {
            return Err(Error::Refused("bad_event"));
        }
        self.conn.execute("INSERT INTO events(at, kind, card, session, body) VALUES (?1, ?2, ?3, ?4, ?5)", params![now_ms(), kind, card, session, body])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn note_get(&self, key: &str) -> Result<Note, Error> {
        self.conn.query_row("SELECT key, ver, text, updated_at FROM notes WHERE key = ?", [key], |r| Ok(Note { key: r.get(0)?, ver: r.get(1)?, text: r.get(2)?, updated_at: r.get(3)? })).optional()?.ok_or(Error::NotFound)
    }

    /// Write the text under `key`: `expect_ver: None` makes it (and says `Stale` with the current version when it is there), `Some(v)` replaces it when it is still at `v`.
    pub fn note_put(&mut self, key: &str, text: &str, expect_ver: Option<i64>) -> Result<Note, Error> {
        if !valid_name(key, 128) || text.len() > MAX_NOTE {
            return Err(Error::Refused("bad_note"));
        }
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let current: Option<i64> = tx.query_row("SELECT ver FROM notes WHERE key = ?", [key], |r| r.get(0)).optional()?;
        match (current, expect_ver) {
            (None, None) => {
                tx.execute("INSERT INTO notes(key, text, updated_at) VALUES (?1, ?2, ?3)", params![key, text, now])?;
            }
            (Some(have), Some(expect)) if have == expect => {
                tx.execute("UPDATE notes SET text = ?1, ver = ver + 1, updated_at = ?2 WHERE key = ?3", params![text, now, key])?;
            }
            (Some(have), _) => return Err(Error::Stale { current: have }),
            (None, Some(_)) => return Err(Error::NotFound),
        }
        let note = tx.query_row("SELECT key, ver, text, updated_at FROM notes WHERE key = ?", [key], |r| Ok(Note { key: r.get(0)?, ver: r.get(1)?, text: r.get(2)?, updated_at: r.get(3)? }))?;
        tx.commit()?;
        Ok(note)
    }
}
