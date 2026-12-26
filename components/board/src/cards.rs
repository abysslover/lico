//! The card of the owner's dashboard as an agent asks it (M27-P02): a title, a body, options `{id, text, pro, con}`, what the asker recommends, what happens if nobody decides and what the
//! answer does not allow. The asker is the lineage that asked (today one session); only the asker withdraws or replaces a card, and only while it is open. A request key makes a retried ask the same
//! card, so a call that timed out and is made again never makes a second card. Nothing here answers a card: that is `answer.rs`, for the host's own code.

use super::store::{card_of, log, valid_name, Board, Card, CARD_COLUMNS, MAX_BODY, MAX_CARDS, MAX_TITLE};
use super::{now_ms, Error};
use rusqlite::{params, OptionalExtension, Transaction};

pub const MAX_ASK_OPTIONS: usize = 12;
pub const MAX_OPTION_TEXT: usize = 300;
pub const MAX_NOTE_TEXT: usize = 2000;
/// How many open cards one asker may have: a session that loops cannot fill the board.
pub const MAX_OPEN_PER_ASKER: i64 = 30;
/// The id of the person's own words: it is always there and is never one of the options of a card.
pub const OTHER: &str = "other";

/// What an agent asks (and what a replace carries). `req` is the request key of the caller (empty: no retry protection).
#[derive(Clone, Debug, Default)]
pub struct Ask<'a> {
    pub title: &'a str,
    pub body: &'a str,
    /// A JSON array of `{id, text, pro?, con?}`.
    pub options: &'a str,
    pub recommendation: &'a str,
    pub if_undecided: &'a str,
    pub not_approved: &'a str,
    pub asker: &'a str,
    pub req: &'a str,
}

/// The ids the person may answer with: the `id` of each option of a card made by an agent, or the text itself for a card of P01 whose options are plain words. `other` is not among them.
pub fn option_ids(options: &str) -> Vec<String> {
    match serde_json::from_str::<serde_json::Value>(options) {
        Ok(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|o| match o {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Object(m) => m.get("id").and_then(|v| v.as_str()).map(str::to_string),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether `text` is the options of an agent's card: at most 12 objects with a short unique `id`, a `text`, and optionally `pro` and `con`; nothing else in them.
fn valid_ask_options(text: &str) -> bool {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    if items.len() > MAX_ASK_OPTIONS {
        return false;
    }
    let mut seen: Vec<&str> = Vec::new();
    for item in &items {
        let Some(map) = item.as_object() else { return false };
        if map.keys().any(|k| !["id", "text", "pro", "con"].contains(&k.as_str())) {
            return false;
        }
        let Some(id) = map.get("id").and_then(|v| v.as_str()) else { return false };
        let named = |k: &str, need: bool| match map.get(k) {
            None => !need,
            Some(v) => v.as_str().is_some_and(|s| (!need || !s.is_empty()) && s.len() <= MAX_OPTION_TEXT),
        };
        if id.is_empty() || id.len() > 3 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) || id == OTHER || seen.contains(&id) || !named("text", true) || !named("pro", false) || !named("con", false) {
            return false;
        }
        seen.push(id);
    }
    true
}

fn valid_ask(a: &Ask) -> bool {
    !a.title.is_empty()
        && a.title.len() <= MAX_TITLE
        && !a.title.contains('\n')
        && a.body.len() <= MAX_BODY
        && [a.recommendation, a.if_undecided, a.not_approved].iter().all(|t| t.len() <= MAX_NOTE_TEXT)
        && valid_ask_options(a.options)
        && !a.asker.is_empty()
        && a.asker.len() <= 64
        && (a.req.is_empty() || valid_name(a.req, 64))
}

fn find_req(tx: &Transaction, asker: &str, req: &str) -> Result<Option<Card>, Error> {
    if req.is_empty() {
        return Ok(None);
    }
    Ok(tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE asker = ?1 AND req = ?2"), params![asker, req], card_of).optional()?)
}

fn insert(tx: &Transaction, a: &Ask, replaces: Option<i64>, now: i64) -> Result<Card, Error> {
    let cards: i64 = tx.query_row("SELECT count(*) FROM cards", [], |r| r.get(0))?;
    if cards >= MAX_CARDS {
        return Err(Error::Refused("board_full"));
    }
    // a replace frees the place of the card it withdraws, so only the cards that stay open count
    let open: i64 = tx.query_row("SELECT count(*) FROM cards WHERE asker = ?1 AND state = 'open' AND id IS NOT ?2", params![a.asker, replaces], |r| r.get(0))?;
    if open >= MAX_OPEN_PER_ASKER {
        return Err(Error::Refused("too_many_open"));
    }
    tx.execute(
        "INSERT INTO cards(title, body, options, asker, created_at, updated_at, recommendation, if_undecided, not_approved, req, replaces) VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![a.title, a.body, a.options, a.asker, now, a.recommendation, a.if_undecided, a.not_approved, a.req, replaces],
    )?;
    let id = tx.last_insert_rowid();
    log(tx, now, "card.made", Some(id), a.asker, "")?;
    Ok(tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [id], card_of)?)
}

/// An open card of `asker`: its row, or the refusal that says why not.
fn own_open(tx: &Transaction, id: i64, asker: &str) -> Result<Card, Error> {
    let card = tx.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [id], card_of).optional()?.ok_or(Error::NotFound)?;
    if card.asker != asker {
        return Err(Error::Refused("not_asker"));
    }
    if card.state != "open" {
        return Err(Error::Refused("not_open"));
    }
    Ok(card)
}

fn withdraw_in(tx: &Transaction, card: &Card, now: i64, body: &str) -> Result<(), Error> {
    tx.execute("UPDATE cards SET state = 'withdrawn', ver = ver + 1, updated_at = ?1 WHERE id = ?2", params![now, card.id])?;
    log(tx, now, "card.withdrawn", Some(card.id), &card.asker, body)
}

impl Board {
    /// Ask a card. The second element says whether it was made now (`false`: the request key had asked it before and the same card is returned, unchanged).
    pub fn ask(&mut self, a: &Ask) -> Result<(Card, bool), Error> {
        if !valid_ask(a) {
            return Err(Error::Refused("bad_card"));
        }
        let tx = self.conn.transaction()?;
        if let Some(card) = find_req(&tx, a.asker, a.req)? {
            return Ok((card, false));
        }
        let card = insert(&tx, a, None, now_ms())?;
        tx.commit()?;
        Ok((card, true))
    }

    /// Replace an open card of the asker by a new one that carries the better words: the old one is withdrawn and the new one says which it replaces, in one transaction. The request key works as in
    /// `ask`: a retried replace returns the card it made.
    pub fn replace(&mut self, old: i64, a: &Ask) -> Result<(Card, bool), Error> {
        if !valid_ask(a) {
            return Err(Error::Refused("bad_card"));
        }
        let tx = self.conn.transaction()?;
        if let Some(card) = find_req(&tx, a.asker, a.req)? {
            return Ok((card, false));
        }
        let before = own_open(&tx, old, a.asker)?;
        let now = now_ms();
        let card = insert(&tx, a, Some(before.id), now)?;
        withdraw_in(&tx, &before, now, &format!("replaced by {}", card.id))?;
        tx.commit()?;
        Ok((card, true))
    }

    /// The asker takes the card back: nobody needs the answer. Only the asker, only while open.
    pub fn withdraw_own(&mut self, id: i64, asker: &str) -> Result<Card, Error> {
        let tx = self.conn.transaction()?;
        let card = own_open(&tx, id, asker)?;
        withdraw_in(&tx, &card, now_ms(), "")?;
        tx.commit()?;
        tx_card(&self.conn, id)
    }

    /// The session `from` ended and its work goes on in `to`: what is still open, or answered and not finished, is `to`'s from now on, so that the answer reaches the one that does the work. How many cards.
    pub fn hand_over(&mut self, from: &str, to: &str) -> Result<usize, Error> {
        let tx = self.conn.transaction()?;
        let live = "asker = ?1 AND (state = 'open' OR id IN (SELECT card FROM deliveries WHERE lineage = ?1 AND state <> 'done'))";
        let ids = tx.prepare(&format!("SELECT id FROM cards WHERE {live}"))?.query_map([from], |r| r.get(0))?.collect::<Result<Vec<i64>, _>>()?;
        let now = now_ms();
        for id in &ids {
            tx.execute("UPDATE cards SET asker = ?1 WHERE id = ?2", params![to, id])?;
            tx.execute("UPDATE deliveries SET lineage = ?1 WHERE card = ?2", params![to, id])?;
            log(&tx, now, "card.handed_over", Some(*id), to, from)?;
        }
        tx.commit()?;
        Ok(ids.len())
    }

    /// The cards of one asker (`Some`) or of every asker, of one state or of all, in the order they were made, at most `limit` (1..=200).
    pub fn cards_of(&self, asker: Option<&str>, state: Option<&str>, limit: i64) -> Result<Vec<Card>, Error> {
        let mut stmt = self.conn.prepare(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE (?1 IS NULL OR asker = ?1) AND (?2 IS NULL OR state = ?2) ORDER BY id DESC LIMIT ?3"))?;
        let mut rows = stmt.query_map(params![asker, state, limit.clamp(1, 200)], card_of)?.collect::<Result<Vec<_>, _>>()?;
        rows.reverse();
        Ok(rows)
    }
}

fn tx_card(conn: &rusqlite::Connection, id: i64) -> Result<Card, Error> {
    Ok(conn.query_row(&format!("SELECT {CARD_COLUMNS} FROM cards WHERE id = ?"), [id], card_of)?)
}
