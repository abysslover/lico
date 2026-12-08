//! The operations of the board (M27-P01): `project.show`, `project.move`, `board.show`, `.cards`, `.card.get`, `.card.put`, `.card.withdraw`, `.note.get`, `.note.put`, `.search`, `.check`, `.aside` and
//! `.purge`. They plug in through the driver port (`driver::register_ops`), like the terminal's, and are socket-only (`admin::SOCKET_ONLY_OPS`): what a board holds is private, and `POST /v1` does not read it.
//!
//! **No operation here answers a card.** `Board::answer` is the host's own function; the person's answer is written only by the window (P04) or by a host-checked chat quote (P05). A verb here would be callable
//! by the shell of any agent, because a Lico session's shell carries nothing that tells the host who runs it. The `asker` a caller gives is what the caller says it is (P03 makes the host name the session itself).

use super::store::{Card, NewCard, MAX_BODY, MAX_NOTE, MAX_OPTIONS, MAX_TITLE};
use super::{project, Boards, Error};
use crate::driver::{Opaque, Ops};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const NAMES: [&str; 13] = [
    "project.show", "project.move", "board.show", "board.cards", "board.card.get", "board.card.put", "board.card.withdraw", "board.note.get", "board.note.put", "board.search", "board.check", "board.aside", "board.purge",
];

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
        _ => return false,
    };
    let required: &[&str] = match op {
        "project.show" => &["dir"],
        "board.card.get" => &["card"],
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
                "dir" => matches!(v, Value::String(s) if crate::folders::valid_path_shape(s)),
                "state" => matches!(v.as_str(), Some("open" | "answered" | "done" | "withdrawn")),
                "after" => number(v, 0, i64::MAX as u64),
                "limit" => number(v, 1, 500),
                "card" => number(v, 1, i64::MAX as u64),
                "ver" => number(v, 1, i64::MAX as u64),
                "title" => text_field(v, MAX_TITLE, false) && !v.as_str().is_some_and(|s| s.contains('\n')),
                "body" => text_field(v, MAX_BODY, true),
                "options" => matches!(v, Value::Array(a) if a.len() <= 12 && v.to_string().len() <= MAX_OPTIONS),
                "asker" => text_field(v, 64, true) && !v.as_str().is_some_and(|s| s.contains('\n')),
                "key" => matches!(v, Value::String(s) if !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))),
                "text" => text_field(v, MAX_NOTE, true),
                "query" => text_field(v, 200, false),
                "confirm" => matches!(v, Value::String(s) if project::valid_id(s)),
                _ => false,
            }
    });
    // the scope of an operation: a folder for `project.show`, both for `project.move`, a project (and its id once more as the confirmation) for `purge`, else a project or a folder and never both
    let has = |key: &str| request.contains_key(key);
    let scoped = match op {
        "project.show" => !has("project"),
        "project.move" => has("project") && has("dir"),
        "board.purge" | "board.aside" => !has("dir") && request.get("confirm") == request.get("project"),
        _ => has("project") != has("dir"),
    };
    // the card and its version go together: a change of a card names the version it read
    let change_ok = op != "board.card.put" || has("card") == has("ver");
    fields && scoped && change_ok && required.iter().all(|k| has(k))
}

fn code(error: Error) -> &'static str {
    match error {
        Error::NotFound => "unknown_project_or_card",
        other => other.code(),
    }
}

fn card_json(card: &Card) -> Value {
    let options: Value = serde_json::from_str(&card.options).unwrap_or_else(|_| json!([]));
    json!({"card": card.id, "ver": card.ver, "title": card.title, "body": card.body, "options": options, "state": card.state, "asker": card.asker, "created_at": card.created_at, "updated_at": card.updated_at})
}

fn dir_missing(p: &project::Project) -> bool {
    !Path::new(&p.dir).is_dir()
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
        "board.purge" => {
            boards.purge(text("project")).map_err(code)?;
            Ok(obj(json!({"project": text("project"), "purged": true})))
        }
        "board.aside" => {
            boards.aside(text("project")).map_err(code)?;
            Ok(obj(json!({"project": text("project"), "aside": true})))
        }
        _ => {
            let id = match request.get("project").and_then(Value::as_str) {
                Some(id) => {
                    project::get(state, id).map_err(code)?;
                    id.to_string()
                }
                None => project::for_folder(state, Path::new(text("dir"))).map_err(code)?.id,
            };
            boards.with(&id, |board| board_op(board, &id, op, request)).map_err(code)
        }
    }
}

fn board_op(board: &mut super::Board, id: &str, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, Error> {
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
        _ => Err(Error::Refused("bad_request")),
    }
}

/// The adapter: one `Boards` for each state folder a host runs with (a host has one; the tests have one each).
#[derive(Default)]
pub struct BoardOps {
    by_state: Mutex<HashMap<PathBuf, Arc<Boards>>>,
}

impl BoardOps {
    pub fn new() -> Arc<BoardOps> {
        Arc::new(BoardOps::default())
    }

    fn boards(&self, state: &Path) -> Arc<Boards> {
        self.by_state.lock().unwrap_or_else(|e| e.into_inner()).entry(state.to_path_buf()).or_insert_with(|| Arc::new(Boards::new(state))).clone()
    }
}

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
        run(&self.boards(state), op, request)
    }
    fn stop(&self) {
        self.by_state.lock().unwrap_or_else(|e| e.into_inner()).clear(); // the connections close; what was written is on disk
    }
}
