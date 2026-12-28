//! How a card, an answer and a delivery look in a reply (M27-P02; the changed answer and the history, M27-P04): the JSON that the socket operations and the tools of the agents both give. One place, so the two doors say the same.

use super::answer::{Answer, Delivery};
use super::store::Card;
use serde_json::{json, Value};

/// A card with every field the person's side shows. The tool of an agent builds its own smaller answers from the parts of a card; this is for the board and the person's command.
pub fn card_json(card: &Card) -> Value {
    let options: Value = serde_json::from_str(&card.options).unwrap_or_else(|_| json!([]));
    json!({
        "card": card.id, "ver": card.ver, "title": card.title, "body": card.body, "options": options, "state": card.state, "asker": card.asker,
        "created_at": card.created_at, "updated_at": card.updated_at,
        "recommendation": card.recommendation, "if_undecided": card.if_undecided, "not_approved": card.not_approved, "req": card.req, "replaces": card.replaces,
        "amended_by": card.amended_by, "amend_note": card.amend_note,
    })
}

pub fn answer_json(a: &Answer) -> Value {
    json!({"option": a.option, "note": a.note, "by": a.by, "at": a.at, "rev": a.rev, "tell": a.tell})
}

/// What the person's side shows of the answers of one card (M27-P04, D13): the answer that stands (null while the card is open, which an amended card is), the earlier ones as `{option, note, by, at, rev}` oldest first,
/// the revision (how many answers the card has had) and whether the newest answer is a change that the person chose not to tell the session of.
pub fn answers_view(all: &[Answer], card_open: bool) -> (Value, Vec<Value>, i64, bool) {
    let stands = if card_open { None } else { all.last() };
    let before = all.len() - usize::from(stands.is_some());
    let earlier = all[..before].iter().map(|a| json!({"option": a.option, "note": a.note, "by": a.by, "at": a.at, "rev": a.rev})).collect();
    let untold = stands.is_some_and(|a| a.rev > 1 && !a.tell);
    (stands.map_or(Value::Null, answer_json), earlier, all.len() as i64, untold)
}

/// Where the telling of an answer stands, and what it cost: `ack_ms` is the time from the answer to the first acknowledgement (null: none yet).
pub fn delivery_json(d: &Delivery) -> Value {
    json!({
        "state": d.state, "told": d.told, "last_told_at": d.last_told_at, "answered_at": d.answered_at,
        "ack_ms": if d.first_ack_at > 0 { json!(d.first_ack_at - d.answered_at) } else { Value::Null },
        "compacted": d.compacted, "turns_started": d.turns_started, "delivered": d.told > 0, "told_option": d.told_option, "change_due": d.change_due,
    })
}
