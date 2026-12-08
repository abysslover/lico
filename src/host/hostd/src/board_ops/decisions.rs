//! The operations of the cards that the person's side uses (M27-P02): `decision.list`, `decision.get` and `decision.answer`. The agent's side (ask, ack, withdraw, replace) is the tool
//! `decision`, which knows its caller; none of those is an operation here.

use super::{card_json, obj};
use crate::board::view::{answer_json, delivery_json};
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

pub fn run(board: &mut Board, project: &str, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, Error> {
    let int = |key: &str| request.get(key).and_then(Value::as_i64);
    let text = |key: &str| request.get(key).and_then(Value::as_str).unwrap_or_default();
    match op {
        "decision.list" => {
            let rows = board.cards_of(None, request.get("state").and_then(Value::as_str), int("limit").unwrap_or(50))?;
            let mut cards = Vec::with_capacity(rows.len());
            for card in &rows {
                let mut one = card_json(card);
                one["delivery"] = delivery_of(board, card.id)?;
                cards.push(one);
            }
            Ok(obj(json!({"project": project, "cards": cards})))
        }
        "decision.get" => {
            let id = int("card").unwrap_or(0);
            let mut card = card_json(&board.card_get(id)?);
            card["answer"] = board.answer_get(id).map(|a| answer_json(&a)).or_else(|e| if e == Error::NotFound { Ok(Value::Null) } else { Err(e) })?;
            card["delivery"] = delivery_of(board, id)?;
            Ok(obj(card))
        }
        "decision.answer" => {
            let id = int("card").unwrap_or(0);
            let answered = board.answer(id, text("option"), text("note"), "terminal")?;
            let mut card = card_json(&answered);
            card["delivery"] = delivery_of(board, id)?;
            Ok(obj(card))
        }
        _ => Err(Error::Refused("bad_request")),
    }
}
