//! The tool `decision` of an agent (M27-P02): ask the person a decision as a card on the board of the project, read the cards, acknowledge an answer, withdraw, replace or amend a card. A leaf: it names
//! the board and nothing of the host (the caller, the project and the board arrive as arguments), so that the cycle of the hubs does not grow.
//!
//! **There is no action that answers.** The person's answer is written by the host after the person gave it (the window, the terminal command, later a checked chat quote), and is **told** to the asker:
//! an agent never polls. `ack` is the asker's own word that it saw the answer, started on it, or finished it; only the asker's own cards can be acknowledged, withdrawn, replaced or amended. **`ack` is only a note for the board** (M27-P04): an answer is told once and a delivery counts as read; `amend` takes an answered card back for a correction (the person answers again, and the change is told to the asker as one line).

use crate::cards::Ask;
use crate::answer::Answer;
use crate::auto::AUTO;
use crate::store::Card;
use crate::{Board, Error};
use serde_json::{json, Map, Value};

/// The most cards `list` gives: the newest ones.
pub const LIST_LIMIT: i64 = 20;

fn arg<'a>(arguments: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(""),
        Some(Value::String(s)) => Ok(s),
        Some(_) => Err(format!("{key} must be text")),
    }
}

fn card_number(arguments: &Map<String, Value>) -> Result<i64, String> {
    arg(arguments, "card")?.trim().parse::<i64>().ok().filter(|n| *n >= 1).ok_or_else(|| "card: the number of the card".to_string())
}

/// What a refusal of the board says to the agent, in words it can act on.
fn why(error: Error) -> String {
    match error {
        Error::NotFound => "no such card in this project".into(),
        Error::Refused("not_asker") => "that card is not yours: only the session that asked it can do this".into(),
        Error::Refused("not_open") => "the card is not open any more (it was answered, withdrawn or replaced): `list` shows what became of it; for another question use `ask`".into(),
        Error::Refused("not_answered") => "the card has no answer yet".into(),
        Error::Refused("not_amendable") => "only an answered card can be amended, not a closed one".into(),
        Error::Refused("bad_note") => "note: what was wrong, 1 to 500 bytes".into(),
        Error::Refused("too_many_open") => "you have too many open cards: withdraw one first".into(),
        Error::Refused("bad_card") => "the card is not valid: title one line <=200, body <=64 KiB, options a JSON list of at most 12 {id (1-3 letters or digits), text, pro, con}, request_id plain letters and digits".into(),
        Error::Refused(other) => other.to_string(),
        other => other.code().to_string(),
    }
}

/// Whether a field of the form says something: a dash, a dot or blanks alone are a field left empty.
fn filled(field: &Value) -> bool {
    field.as_str().unwrap_or_default().chars().any(char::is_alphanumeric)
}

/// A card reaches the person only with its form filled in (the owner's words of 2026-12-28: when what speaks for and against is not filled in, do not send it): options to choose from, for **every** one of
/// them both what speaks for it and what speaks against it, and which one the asker would take. Options that are no valid list are left to the board, which says so.
fn weighed(options: &str, recommend: &str) -> Result<(), String> {
    let list: Vec<Value> = match serde_json::from_str::<Value>(options) {
        Ok(Value::Array(list)) => list,
        _ => return Ok(()),
    };
    if list.is_empty() {
        return Err("options: the card was not sent: give the options to choose from, each with what speaks for it (`pro`) and against it (`con`); the person can always answer in their own words beside them".into());
    }
    let ids: Vec<&str> = list.iter().filter_map(|o| o["id"].as_str()).filter(|id| !id.is_empty()).collect();
    if ids.len() < list.len() {
        return Ok(());
    }
    let empty: Vec<String> = list.iter().flat_map(|o| ["pro", "con"].into_iter().filter(|k| !filled(&o[*k])).map(|k| format!("{} has no `{k}`", o["id"].as_str().unwrap_or_default()))).collect();
    if !empty.is_empty() {
        return Err(format!("options: the card was not sent: say for every option what speaks for it (`pro`) and against it (`con`): {}", empty.join(", ")));
    }
    let named = |id: &&str| recommend.get(..id.len()).is_some_and(|head| head.eq_ignore_ascii_case(id)) && !recommend[id.len()..].starts_with(|c: char| c.is_ascii_alphanumeric());
    if !ids.iter().any(named) {
        return Err(format!("recommend: begin with the id of the option you would take ({}) and say why, as in `{}. it is the smallest change`", ids.join(", "), ids[0]));
    }
    Ok(())
}

/// What the arguments ask, with the form checked last: an argument of the wrong kind is named before a field that is empty.
fn ask_of<'a>(arguments: &'a Map<String, Value>, asker: &'a str) -> Result<Ask<'a>, String> {
    let options = arg(arguments, "options")?;
    let ask = Ask {
        title: arg(arguments, "title")?,
        body: arg(arguments, "body")?,
        options: if options.is_empty() { "[]" } else { options },
        recommendation: arg(arguments, "recommend")?,
        if_undecided: arg(arguments, "if_undecided")?,
        not_approved: arg(arguments, "not_approved")?,
        asker,
        req: arg(arguments, "request_id")?,
    };
    weighed(ask.options, ask.recommendation)?;
    Ok(ask)
}

/// An answer as its asker reads it. It says when nobody but the host gave it (`auto.rs`).
fn answer_said(answer: &Answer) -> Value {
    let mut said = json!({"option": answer.option, "note": answer.note});
    if answer.by == AUTO {
        said["automatic"] = json!(true);
    }
    said
}

/// One card as a line of `list`: its number, title and state; for the asker's own answered card also the answer and where the telling stands.
fn row(board: &Board, card: &Card, lineage: &str) -> Value {
    let mut row = json!({"card": card.id, "title": card.title, "state": card.state});
    if card.asker == lineage {
        row["mine"] = json!(true);
        if let Ok(answer) = board.answer_get(card.id) {
            row["answer"] = answer_said(&answer);
            if let Ok(d) = board.delivery_get(card.id) {
                row["delivery"] = json!(d.state);
            }
        }
    }
    row
}

/// Perform `arguments` of the tool for the session whose lineage is `lineage` on the board of its project. The answer is a short JSON text.
pub fn run(board: &mut Board, lineage: &str, arguments: &Map<String, Value>) -> Result<String, String> {
    let action = arg(arguments, "action")?;
    match action {
        "ask" => {
            let (card, made) = board.ask(&ask_of(arguments, lineage)?).map_err(why)?;
            Ok(json!({"card": card.id, "state": card.state, "new": made, "note": "the answer is told to you here; do not poll; then ack it"}).to_string())
        }
        "replace" => {
            let old = card_number(arguments)?;
            if board.card_get(old).map_err(why)?.asker != lineage {
                return Err(why(Error::Refused("not_asker")));
            }
            let (card, made) = board.replace(old, &ask_of(arguments, lineage)?).map_err(why)?;
            Ok(json!({"card": card.id, "replaces": old, "state": card.state, "new": made}).to_string())
        }
        "withdraw" => {
            let card = board.withdraw_own(card_number(arguments)?, lineage).map_err(why)?;
            Ok(json!({"card": card.id, "state": card.state}).to_string())
        }
        "ack" => {
            let kind = match arg(arguments, "kind")? {
                "" => "seen",
                other => other,
            };
            let d = board.ack(card_number(arguments)?, lineage, kind).map_err(|e| if e == Error::Refused("bad_ack") { "kind: seen, started or done".to_string() } else { why(e) })?;
            Ok(json!({"card": d.card, "delivery": d.state}).to_string())
        }
        "get" => {
            let card = board.card_get(card_number(arguments)?).map_err(why)?;
            let options: Value = serde_json::from_str(&card.options).unwrap_or_else(|_| json!([]));
            let mut got = json!({"card": card.id, "title": card.title, "body": card.body, "options": options, "recommendation": card.recommendation, "if_undecided": card.if_undecided, "not_approved": card.not_approved, "state": card.state});
            if card.asker == lineage {
                got["mine"] = json!(true);
                if let Ok(answer) = board.answer_get(card.id) {
                    got["answer"] = answer_said(&answer);
                }
                if !card.amend_note.is_empty() {
                    got["amended"] = json!(card.amend_note);
                }
                if let Ok(d) = board.delivery_get(card.id) {
                    got["delivery"] = json!(d.state);
                }
            }
            Ok(got.to_string())
        }
        "amend" => {
            let card = board.amend(card_number(arguments)?, lineage, arg(arguments, "note")?).map_err(why)?;
            Ok(json!({"card": card.id, "state": card.state, "note": "the person answers again; you are told the change as one line"}).to_string())
        }
        "list" => {
            let mine = !matches!(arg(arguments, "scope")?, "all");
            // the cards that wait for an answer or for the asker's ack, newest last; a card that is closed is not listed
            let mut rows = Vec::new();
            for card in board.cards_of(mine.then_some(lineage), None, 200).map_err(why)?.iter().rev().filter(|c| c.state == "open" || (c.state == "answered" && c.asker == lineage)).take(LIST_LIMIT as usize) {
                rows.push(row(board, card, lineage));
            }
            rows.reverse();
            Ok(json!({"cards": rows}).to_string())
        }
        _ => Err("action: ask, list, get, ack, withdraw, replace or amend".into()),
    }
}

#[cfg(test)]
#[path = "../../../../tests/components/board/unit/tools_decision/tests.rs"]
mod tests;
