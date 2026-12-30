//! The operations of the board (M27-P01), in a module of their own so that the board itself stays a leaf the tools can use without joining the cycle of the hubs (M27-P02): `project.show`, `project.move`, `board.show`, `.cards`, `.card.get`, `.card.put`, `.card.withdraw`, `.note.get`, `.note.put`, `.search`, `.check`, `.aside` and
//! `.purge`. They plug in through the driver port (`lico_driver::register_ops`), like the terminal's, and are socket-only (`admin::SOCKET_ONLY_OPS`): what a board holds is private, and `POST /v1` does not read it.
//!
//! `decision.list`, `decision.get`, `decision.answer` and `decision.change` are the person's side of the cards of P02 (the change of an answer is M27-P04). **Only `decision.answer` and `decision.change` write a person's answer**, and the command that calls them
//! (`lico decision answer|change`) asks the person to type the card number at a terminal; the tool of an agent has no such action, because a Lico session's shell carries nothing that tells the host
//! who runs it. A script on the socket can still send the operation: that is stated in the plan (C3) and left to the trust of the socket (P10). The `asker` a caller of the board gives is what the
//! caller says it is; the tool `decision` takes it from the session the host knows.
//!
//! `decision.auto` (M33-P48) is the switch beside the Call tab: while it is on the host answers open cards with what their asker recommends (`lico_board::auto`). It is the person's like the two above, and
//! no tool of an agent offers it.

mod decisions;
#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/board_ops/list_tests.rs"]
mod list_tests;
#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/board_ops/tests.rs"]
mod tests;

use lico_board::store::{Card, NewCard, MAX_BODY, MAX_NOTE, MAX_OPTIONS, MAX_TITLE};
use lico_board::tabs::{Cursor, Tab};
use lico_board::{project, Boards, Error};
use lico_driver::{Opaque, Ops};
use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::{Arc, OnceLock};

pub const NAMES: [&str; 18] = [
    "project.show", "project.move", "board.show", "board.cards", "board.card.get", "board.card.put", "board.card.withdraw", "board.note.get", "board.note.put", "board.search", "board.check", "board.aside", "board.purge",
    "decision.list", "decision.get", "decision.answer", "decision.change", "decision.auto",
];

/// The longest a `decision.list` may be held while it waits for a change of the board (the window asks again when it is over).
pub const MAX_HOLD_MS: u64 = 25_000;

type Reply = Result<Map<String, Value>, &'static str>;

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn text_field(v: &Value, longest: usize, may_be_empty: bool) -> bool {
    matches!(v, Value::String(s) if (may_be_empty || !s.is_empty()) && s.len() <= longest && !s.chars().any(|c| c.is_control() && c != '\n' && c != '\t'))
}

fn number(v: &Value, lo: u64, hi: u64) -> bool {
    v.as_u64().is_some_and(|n| (lo..=hi).contains(&n))
}

/// Whether the host accepts `request` as the operation `op`: the fields it may carry (unknown fields are refused) and the ones it must.
pub fn valid(op: &str, request: &Map<String, Value>) -> bool {
    let scope: &[&str] = &["op", "v", "id", "project", "dir"];
    let extra: &[&str] = match op {
        "project.show" => &[],
        "project.move" => &[],
        "board.show" | "board.check" => &[],
        "board.cards" => &["state", "after", "limit"],
        "board.card.get" => &["card"],
        "board.card.put" => &["card", "ver", "title", "body", "options", "asker"],
        "board.card.withdraw" => &["card", "ver", "asker"],
        "board.note.get" => &["key"],
        "board.note.put" => &["key", "text", "ver"],
        "board.search" => &["query", "limit"],
        "board.purge" | "board.aside" => &["confirm"],
        "decision.list" => &["state", "limit", "tab", "cursor", "after_rev", "hold_ms"],
        "decision.get" => &["card"],
        "decision.answer" => &["card", "option", "note", "via"],
        "decision.change" => &["card", "option", "note", "tell", "via"],
        "decision.auto" => &["on"],
        _ => return false,
    };
    let required: &[&str] = match op {
        "project.show" => &["dir"],
        "board.card.get" | "decision.get" => &["card"],
        "decision.answer" | "decision.change" => &["card", "option"],
        "decision.auto" => &["on"],
        "board.card.put" => &["title"],
        "board.card.withdraw" => &["card", "ver"],
        "board.note.get" => &["key"],
        "board.note.put" => &["key", "text"],
        "board.search" => &["query"],
        "board.purge" | "board.aside" => &["project", "confirm"],
        _ => &[],
    };
    let fields = request.iter().all(|(k, v)| {
        (scope.contains(&k.as_str()) || extra.contains(&k.as_str()))
            && match k.as_str() {
                "op" => true,
                "v" => v.as_i64() == Some(1),
                "id" => text_field(v, 64, false),
                "project" => matches!(v, Value::String(s) if project::valid_id(s)),
                "dir" => matches!(v, Value::String(s) if lico_util::shape::valid_path_shape(s)),
                "state" => matches!(v.as_str(), Some("open" | "answered" | "done" | "withdrawn")),
                "after" => number(v, 0, i64::MAX as u64),
                "limit" => number(v, 1, 500),
                "tab" => v.as_str().is_some_and(|t| Tab::parse(t).is_some()),
                "cursor" => v.as_str().is_some_and(|c| Cursor::parse(c).is_some()),
                "after_rev" => number(v, 0, u64::MAX),
                "hold_ms" => number(v, 0, MAX_HOLD_MS),
                "card" => number(v, 1, i64::MAX as u64),
                "ver" => number(v, 1, i64::MAX as u64),
                "title" => text_field(v, MAX_TITLE, false) && !v.as_str().is_some_and(|s| s.contains('\n')),
                "body" => text_field(v, MAX_BODY, true),
                "options" => matches!(v, Value::Array(a) if a.len() <= 12 && v.to_string().len() <= MAX_OPTIONS),
                "asker" => text_field(v, 64, true) && !v.as_str().is_some_and(|s| s.contains('\n')),
                "key" => matches!(v, Value::String(s) if !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))),
                "text" => text_field(v, MAX_NOTE, true),
                "query" => text_field(v, 200, false),
                "option" => text_field(v, 64, false) && !v.as_str().is_some_and(|s| s.contains('\n')),
                "note" => text_field(v, MAX_BODY, true),
                "tell" | "on" => v.is_boolean(),
                "via" => matches!(v.as_str(), Some("window" | "terminal")),
                "confirm" => matches!(v, Value::String(s) if project::valid_id(s)),
                _ => false,
            }
    });
    // the scope of an operation: a folder for `project.show`, both for `project.move`, a project (and its id once more as the confirmation) for `purge`, else a project or a folder and never both
    let has = |key: &str| request.contains_key(key);
    let scoped = match op {
        "project.show" => !has("project"),
        "decision.auto" => !has("project") && !has("dir"), // the person is away from all of them
        "project.move" => has("project") && has("dir"),
        "board.purge" | "board.aside" => !has("dir") && request.get("confirm") == request.get("project"),
        _ => has("project") != has("dir"),
    };
    // the card and its version go together: a change of a card names the version it read
    let change_ok = op != "board.card.put" || has("card") == has("ver");
    // a tab, a cursor, a revision and a hold belong to the list by tabs: the list of before takes none of them but a state and a limit
    let tabbed = op != "decision.list" || (has("tab") || !(has("cursor") || has("after_rev") || has("hold_ms"))) && !(has("tab") && has("state")) && (has("after_rev") || !has("hold_ms"));
    fields && scoped && change_ok && tabbed && required.iter().all(|k| has(k))
}

fn code(error: Error) -> &'static str {
    match error {
        Error::NotFound => "unknown_project_or_card",
        other => other.code(),
    }
}

fn card_json(card: &Card) -> Value {
    lico_board::view::card_json(card)
}

fn dir_missing(p: &project::Project) -> bool {
    lico_reach::is_dir(Path::new(&p.dir), lico_reach::PATIENCE) == Some(false) // one that does not answer is not known to be gone
}

/// The project a request names, or the one of the folder it names.
fn project_of(boards: &Boards, request: &Map<String, Value>) -> Result<String, Error> {
    match request.get("project").and_then(Value::as_str) {
        Some(id) => project::get(boards.state(), id).map(|_| id.to_string()),
        None => project::for_folder(boards.state(), Path::new(request.get("dir").and_then(Value::as_str).unwrap_or_default())).map(|p| p.id),
    }
}

/// The operations of the board over the boards of one state folder.
pub fn run(boards: &Boards, op: &str, request: &Map<String, Value>) -> Reply {
    let state = boards.state();
    let text = |key: &str| request.get(key).and_then(Value::as_str).unwrap_or_default();
    match op {
        "project.show" => {
            let p = project::for_folder(state, Path::new(text("dir"))).map_err(code)?;
            Ok(obj(p.json(dir_missing(&p))))
        }
        "project.move" => {
            let before = project::get(state, text("project")).map_err(code)?;
            let moved = project::move_to(state, text("project"), Path::new(text("dir"))).map_err(code)?;
            let now = moved.clone().unwrap_or_else(|| before.clone());
            let mut reply = obj(now.json(dir_missing(&now)));
            reply.insert("already".into(), json!(moved.is_none()));
            reply.insert("from".into(), json!(before.dir));
            Ok(reply)
        }
        "decision.auto" => {
            let on = request.get("on").and_then(Value::as_bool).unwrap_or(false);
            let before = lico_board::auto::since(state);
            lico_board::auto::set(state, on, lico_board::now_ms()).map_err(|_| "settings_failed")?;
            let since = lico_board::auto::since(state);
            let decided_since: u64 = match (on, before, since) {
                (true, Some(_), Some(ms)) => lico_board::project::load(state)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|p| boards.path(&p.id).exists())
                    .map(|p| boards.with(&p.id, |b| b.auto_count_since(ms)).unwrap_or(0))
                    .sum(),
                _ => 0,
            };
            Ok(obj(json!({"on": on, "since": since, "decided_since": decided_since})))
        }
        "board.purge" => {
            boards.purge(text("project")).map_err(code)?;
            Ok(obj(json!({"project": text("project"), "purged": true})))
        }
        "board.aside" => {
            boards.aside(text("project")).map_err(code)?;
            Ok(obj(json!({"project": text("project"), "aside": true})))
        }
        _ => {
            let id = project_of(boards, request).map_err(code)?;
            // the list by tabs is the one operation that waits: for the board to be other than the window last saw it, and without holding the board while it waits
            if op == "decision.list" && request.contains_key("tab") {
                let rev = match request.get("after_rev").and_then(Value::as_u64) {
                    Some(seen) => {
                        let hold = request.get("hold_ms").and_then(Value::as_u64).unwrap_or(0);
                        let now = boards.wait_change(&id, seen, std::time::Duration::from_millis(hold));
                        if now == seen {
                            return Ok(obj(json!({"project": id, "unchanged": true, "rev": now})));
                        }
                        now
                    }
                    None => boards.rev(&id),
                };
                // the number is read before the board is: a change made while it is read shows as a newer number at the next ask
                let mut reply = boards.with(&id, |board| board_op(board, &id, op, request)).map_err(code)?;
                reply.insert("rev".into(), json!(rev));
                return Ok(reply);
            }
            boards.with(&id, |board| board_op(board, &id, op, request)).map_err(code)
        }
    }
}

fn board_op(board: &mut lico_board::Board, id: &str, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, Error> {
    let text = |key: &str| request.get(key).and_then(Value::as_str).unwrap_or_default();
    let int = |key: &str| request.get(key).and_then(Value::as_i64);
    match op {
        "board.show" => {
            let counts = board.counts()?;
            Ok(obj(json!({"project": id, "cards": counts.cards, "open": counts.open, "answers": counts.answers, "events": counts.events, "notes": counts.notes})))
        }
        "board.cards" => {
            let limit = int("limit").unwrap_or(100);
            let rows = board.card_list(request.get("state").and_then(Value::as_str), int("after").unwrap_or(0), limit)?;
            let next = if rows.len() as i64 >= limit.clamp(1, 500) { rows.last().map(|c| c.id) } else { None };
            Ok(obj(json!({"project": id, "cards": rows.iter().map(card_json).collect::<Vec<_>>(), "next": next})))
        }
        "board.card.get" => Ok(obj(card_json(&board.card_get(int("card").unwrap_or(0))?))),
        "board.card.put" => {
            let options = request.get("options").map(Value::to_string).unwrap_or_else(|| "[]".to_string());
            let card = board.card_put(&NewCard { id: int("card"), expect_ver: int("ver"), title: text("title"), body: text("body"), options: &options, asker: text("asker") })?;
            Ok(obj(card_json(&card)))
        }
        "board.card.withdraw" => Ok(obj(card_json(&board.card_withdraw(int("card").unwrap_or(0), int("ver").unwrap_or(0), text("asker"))?))),
        "board.note.get" => {
            let note = board.note_get(text("key"))?;
            Ok(obj(json!({"key": note.key, "ver": note.ver, "text": note.text, "updated_at": note.updated_at})))
        }
        "board.note.put" => {
            let note = board.note_put(text("key"), text("text"), int("ver"))?;
            Ok(obj(json!({"key": note.key, "ver": note.ver, "text": note.text, "updated_at": note.updated_at})))
        }
        "board.search" => {
            let hits = board.search(text("query"), int("limit").unwrap_or(20))?;
            let rows: Vec<Value> = hits.iter().map(|h| json!({"kind": h.kind, "reference": h.reference, "snippet": h.snippet})).collect();
            Ok(obj(json!({"project": id, "hits": rows})))
        }
        "board.check" => Ok(obj(json!({"project": id, "result": board.check()?}))),
        "decision.list" | "decision.get" | "decision.answer" | "decision.change" => decisions::run(board, id, op, request),
        _ => Err(Error::Refused("bad_request")),
    }
}

/// The adapter: the operations over the boards of the state folder the host runs with.
#[derive(Default)]
pub struct BoardOps;

impl BoardOps {
    pub fn new() -> Arc<BoardOps> {
        Arc::new(BoardOps)
    }
}

/// Who hears that the person answered a card or changed the answer (the project, the card, the option): the yes to a session that asked for the person's own screen. The root says who it is (`parts`).
pub(crate) type Answered = fn(&Arc<crate::core::Shared>, &str, i64, &str);
pub(crate) static ANSWERED: OnceLock<Answered> = OnceLock::new();

impl Ops for BoardOps {
    fn names(&self) -> &'static [&'static str] {
        &NAMES
    }
    fn valid(&self, op: &str, request: &Map<String, Value>) -> bool {
        valid(op, request)
    }
    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Reply {
        let shared = shared.clone().downcast::<crate::core::Shared>().map_err(|_| "board_failed")?;
        let state = shared.cfg.registry_dir.parent().ok_or("settings_failed")?;
        let boards = lico_board::boards_for(state);
        let done = run(&boards, op, request)?;
        if let ("decision.answer" | "decision.change", Some(card), Some(option)) = (op, request.get("card").and_then(Value::as_i64), request.get("option").and_then(Value::as_str)) {
            if let (Ok(project), Some(hear)) = (project_of(&boards, request), ANSWERED.get()) {
                hear(&shared, &project, card, option);
            }
        }
        Ok(done)
    }
    fn stop(&self) {
        lico_board::release_all(); // the connections close; what was written is on disk
    }
}

/// Registers the operations of the board with the host (called once, from the root); nothing is opened until a board is asked for.
pub fn register() {
    lico_driver::register_ops(BoardOps::new());
}
