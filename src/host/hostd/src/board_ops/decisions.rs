//! The operations of the cards that the person's side uses (M27-P02): `decision.list`, `decision.get` and `decision.answer`, and (M27-P04) `decision.change`: the person changes an answer, with `tell` saying whether the asker's session is told of it. The agent's side (ask, ack, withdraw, replace) is the tool
//! `decision`, which knows its caller; none of those is an operation here.

use super::{card_json, obj};
use crate::board::view::{answers_view, delivery_json};
use crate::board::{Board, Error};
use serde_json::{json, Map, Value};

/// The delivery of a card as the board says it, or null: a card that was never answered has none.
fn delivery_of(board: &Board, card: i64) -> Result<Value, Error> {
    match board.delivery_get(card) {
        Ok(d) => Ok(delivery_json(&d)),
        Err(Error::NotFound) => Ok(Value::Null),
        Err(other) => Err(other),
    }
}

/// Where the answer comes from: `window` or `terminal` (the default; the command line sends none).
fn via(request: &Map<String, Value>) -> &str {
    request.get("via").and_then(Value::as_str).unwrap_or("terminal")
}

/// What the person's side shows of a card beyond its columns, the same in a list, a get, an answer and a change: the answer that stands (null while the card is open), the earlier ones, the revision (how many
/// answers it has had), whether the newest answer is a change the person chose not to tell the session of, and the delivery.
fn dressed(board: &Board, id: i64, mut card: Value) -> Result<Value, Error> {
    let (stands, earlier, revision, untold) = answers_view(&board.answers_of(id)?, card["state"] == "open");
    card["answer"] = stands;
    card["earlier"] = json!(earlier);
    card["revision"] = json!(revision);
    card["changed_untold"] = json!(untold);
    card["delivery"] = delivery_of(board, id)?;
    Ok(card)
}

pub fn run(board: &mut Board, project: &str, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, Error> {
    let int = |key: &str| request.get(key).and_then(Value::as_i64);
    let text = |key: &str| request.get(key).and_then(Value::as_str).unwrap_or_default();
    match op {
        "decision.list" => {
            let rows = board.cards_of(None, request.get("state").and_then(Value::as_str), int("limit").unwrap_or(50))?;
            let mut cards = Vec::with_capacity(rows.len());
            for card in &rows {
                cards.push(dressed(board, card.id, card_json(card))?);
            }
            Ok(obj(json!({"project": project, "cards": cards})))
        }
        "decision.get" => {
            let id = int("card").unwrap_or(0);
            Ok(obj(dressed(board, id, card_json(&board.card_get(id)?))?))
        }
        "decision.answer" => {
            let id = int("card").unwrap_or(0);
            let answered = board.answer(id, text("option"), text("note"), via(request))?;
            Ok(obj(dressed(board, id, card_json(&answered))?))
        }
        "decision.change" => {
            let id = int("card").unwrap_or(0);
            let tell = request.get("tell").and_then(Value::as_bool).unwrap_or(true);
            let changed = board.change(id, text("option"), text("note"), tell, via(request))?;
            Ok(obj(dressed(board, id, card_json(&changed))?))
        }
        _ => Err(Error::Refused("bad_request")),
    }
}
