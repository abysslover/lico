//! Protocol v1 over the owner-only Unix socket: strict requests, one reply per
//! request, records and notices as events on the same connection.

use serde_json::{json, Map, Value};
use std::borrow::Cow;
use std::io::{Read, Write};
use lico_os::fd::AsRawFd;
use lico_os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use lico_procs::{Pass, DOORS};

use crate::core::{self, Shared, MAX_REQUEST, OPS};
use crate::session::{encode, obj, Sub};
use crate::wire::{int, peer_is_owner, text, valid_label, valid_request_id, valid_text, MAX_INPUT_TEXT};

pub(crate) use decision_tick::{automatic_json, open_questions}; // what the list of the sessions says of the open cards (M31-P07m)
mod decision_tick; // the host's telling of the person's answers, once a second (`ipc/decision_tick.rs`, M27-P02)
pub(crate) mod real_card; // the yes to the control of the person's own screen, a card of the Dashboard (`ipc/real_card.rs`, M31-P07x)
mod decisions; // the tool `decision` and the telling of the person's answers (`ipc/decisions.rs`, M27-P02): a part of this module too, so the cycle of the hubs does not grow
pub(crate) mod dashboard_words; // a question for the person left in the text is told to its agent once (`ipc/dashboard_words.rs`, M31-P15)
mod bots_ops; // `bot.pin`, `bot.unpin`, `bot.list` and the keep-alive of the pinned Bots (`ipc/bots_ops.rs`, M25-P28a): a part of this module too
mod bots_refresh; // the listener of slash commands that asks a pinned Bot to bring its note up to date, and `bot.refresh` (`ipc/bots_refresh.rs`, M25-P28c-3): a part of this module too
mod bots_chats; // the index of the conversations of this machine as the host uses it: the plan of a search and the build in the background (`ipc/bots_chats.rs`, M25-P28c-4b): a part of this module too
mod find_words; // `find.words`: the search of the conversations of this machine, for the window's word search and `lico find` (`ipc/find_words.rs`, M25-P28e)
mod find_contexts; // the number of the context that a found conversation is (M33-P59)
mod said_sources; // every record of a conversation of this machine, for the store of what was said (`ipc/said_sources.rs`, M33-P52)
pub(crate) mod said_live; // what is said in every conversation, kept in the store of `lico-said` while it is said (`ipc/said_live.rs`, M33-P52)
mod numbers; // `numbers.read`: the tokens of the days, the sessions and the search index in numbers, for the Dashboard (`ipc/numbers.rs`, M33-P21)
mod reports; // `reports.read`: Dashboard decision analytics and indexed conversation reports (`ipc/reports.rs`)
mod bots_read; // `bot.find` and `bot.session`: what a pinned Bot reads of its folder (`ipc/bots_read.rs`, M25-P28c): a part of this module too
mod bots_pieces; // the long records read in pieces as the host uses them: what the build reads of a record, what a search reads of the pieces the index names, and what that costs (`ipc/bots_pieces.rs`, M25-P28e): a part of this module too
pub(crate) use choices::turn_over as choice_after_turn; // what was chosen while a turn ran (M33-P05)
pub(crate) use bots_refresh::heard as slash_heard; // what `input::send` tells the listeners of a person's text once it was sent (M25-P28c-3)
pub(crate) use decisions::{offered as offers_the_decision_tool, tool as decision_tool, with_waiting_line}; // the tool `decision` of a session that runs in a folder (M27-P02)
pub(crate) use bots_ops::tool as bot_tool; // the tool `bot` of a program in the Bots place or a pinned Bot (M25-P37)
pub(crate) mod smooth; // a conversation near its limit goes on by itself (M33-P17)
mod renewed; // `session.renew`: a session goes on in an empty context
pub(crate) use renewed::{after_a_new_build, in_place, shorter, under_way as change_under_way}; // what a new build of the host waits for, and what it does with a change that was not over (M36-P01)
pub(crate) mod reopened; // a session that is off is opened again because another one asked for it by its name (M33-P51)
mod continued; // `session.continue` (`ipc/continued.rs`): a part of this module too
mod session_move; // `session.move`: move a session's working directory (`cwd`)
mod project_migrate; // `project.migrate`: automated end-to-end project migration
mod choices; // `session.choices` and `session.choose` (`ipc/choices.rs`): a part of this module, so the cycle of the hubs does not grow
pub(crate) mod roles; // the planner and the executor of agy's Orchestrator: the settings file of a home (`ipc/roles.rs`, `M31-P07`); the start of the host says the person's home

fn reply_fields(rid: &Option<Value>, mut body: Map<String, Value>) -> Map<String, Value> {
    let mut all = Map::new();
    all.insert("ok".into(), json!(1));
    if let Some(id) = rid {
        all.insert("id".into(), id.clone());
    }
    all.append(&mut body);
    all
}

fn fail(sub: &Arc<Sub>, code: &str, rid: Option<&Value>) {
    let mut body = Map::new();
    body.insert("ok".into(), json!(0));
    body.insert("error".into(), json!(code));
    if let Some(Value::String(s)) = rid {
        if s.chars().count() <= 64 {
            body.insert("id".into(), Value::String(s.clone()));
        }
    }
    sub.push(encode(body));
}

fn valid_str(value: &Value, max: usize) -> bool {
    matches!(value, Value::String(s) if s.chars().count() <= max)
}

fn in_range(value: &Value, min: i64, max: i64) -> bool {
    value.as_i64().map_or(false, |i| i >= min && i <= max)
}

/// Strict validation mirroring the v1 request schemas: unknown fields are refused.
pub fn valid_request(op: &str, request: &Map<String, Value>) -> bool {
    if op == "session.move" {
        return session_move::valid(request);
    }
    if op == "project.migrate" {
        return project_migrate::valid(request);
    }
    if let Some(served) = lico_driver::ops_valid(op, request) {
        return served; // an operation of an adapter (the browser): its own check, for both doors
    }
    let required: &[&str] = match op {
        "hello" | "capabilities" | "status" | "session.list" | "resources" | "account.list" | "host.stop" | "session.options" | "picture.slot" | "real_screen.stop" | "ssh.hosts" | "llm.discover" | "session.chats" | "call.list" | "bot.list" | "numbers.read" | "reports.read" => &[],
        "bot.pin" => &[], // two shapes, `bot_pin_shape`: a new session (`dir`, `kind`, `account`) or one that is there (`session`, `generation`, `dir`)
        "bot.unpin" => &["bot"],
        "bot.move" => &["bot", "dir"],
        "bot.find" => &["bot", "query"],
        "bot.session" => &["bot", "chat"],
        "bot.memory" | "bot.refresh" => &["bot"],
        "call.get" | "call.hangup" | "call.close" => &["call"],
        "call.start" => &["from", "to"],
        "call.say" => &["call", "text"],
        "ssh.check" => &["host"],
        "session.resume" | "session.purge" | "session.close" | "session.interrupt" | "session.renew" => &["session", "generation"],
        "session.rename" => &["session", "name"],
        "session.archive" => &["archived"], // and either (`provider`, `provider_session`) or `session`: see `archive_shape`
        "session.place" => &["session"], // and a `before`: the session it is put before (none: the last place)
        "session.focus" => &["session"],
        "session.mode" => &["session", "generation", "mode"],
        "session.choices" => &["session"],
        "session.continue" => &["kind"], // and a `session` (with `again`: the session an earlier request made, to be sent to once more) or a `conversation`: see `continue_shape`
        "session.choose" => &["session", "generation"], // and `model` and/or `effort` (`choices::choose` refuses a request with neither), or `planner` and/or `executor` of an agy session
        "session.rebind" => &["session", "generation", "account"],
        "account.create" => &["provider", "label"],
        "account.rename" => &["account", "label"],
        "account.default" => &["account"],
        "account.credential" => &["account", "credential_ref"],
        "account.affected" => &["account"],
        "history" => &["session", "before", "limit"],
        "stamps" => &["session", "from", "until"],
        "account.remove" => &["account", "sessions"],
        "account.login.start" | "account.login.cancel" | "account.login.status" => &["account"],
        "account.login.input" => &["account", "code"],
        "snapshot" | "unsubscribe" | "display.ensure" | "display.status" | "display.stop" => &["session"],
        "subscribe" => &["session", "after"],
        "session.create" => &["kind"],
        "input" => &["session", "generation", "request_id", "text"],
        "transfer.send" => &["to", "kind"], // and `text`, or for a conversation `from` instead: see `transfer_shape`
        "input.status" => &["session", "request_id"],
        "approval.answer" => &["session", "generation", "approval_id", "answer"],
        "approval.text" => &["session", "generation", "approval_id"],
        "view.attach" => &["session", "kind"],
        "clipboard.write" => &["kind"], // and `text`, or for a picture `path` instead: see `clipboard_shape`
        "clipboard.done" => &["req", "ok"],
        "settings.set" => &[],
        "folder.git" | "folder.list" => &["cwd"],
        "folder.read" => &["path"],
        "files.place" => &["session", "paths"],
        "session.search" | "find.words" => &["query"],
        _ => &["view"], // view.detach
    };
    for (key, value) in request {
        let ok = match (op, key.as_str()) {
            (_, "op") => true,
            (_, "v") => value.as_i64() == Some(1),
            (_, "id") => valid_str(value, 64),
            ("snapshot" | "subscribe" | "unsubscribe" | "input" | "input.status" | "approval.answer" | "approval.text" | "view.attach" | "session.resume" | "session.purge" | "session.close" | "session.rebind" | "session.mode" | "session.interrupt" | "session.renew" | "session.choices" | "session.choose" | "session.rename" | "session.place" | "session.focus" | "session.archive" | "session.continue" | "history" | "stamps" | "display.ensure" | "display.status" | "display.stop" | "real_screen.stop" | "session.search", "session") => valid_str(value, 64),
            ("subscribe" | "view.attach", "after") => in_range(value, -1, i64::MAX),
            ("session.place", "before") => valid_str(value, 64),
            ("session.archive", "provider") => matches!(value.as_str(), Some("claude" | "codex" | "agy")),
            ("session.archive", "provider_session") => matches!(value, Value::String(s) if lico_util::shape::valid_provider_session(s)),
            ("session.archive", "archived" | "force") | ("session.choose", "ultracode") | ("transfer.send", "full") => value.is_boolean(),
            ("snapshot" | "subscribe" | "input" | "approval.answer" | "approval.text" | "view.attach" | "session.resume" | "session.purge" | "session.close" | "session.rebind" | "session.mode" | "session.interrupt" | "session.renew" | "session.choose", "generation") => in_range(value, 1, i64::MAX),
            ("subscribe", "snapshot") => value.is_boolean(),
            ("session.create" | "session.mode", "mode") => matches!(value.as_str(), Some("auto" | "default")),
            ("session.create", "kind") => matches!(value.as_str(), Some("synthetic" | "codex" | "claude")) || value.as_str().is_some_and(|k| lico_driver::get(k).is_some()),
            ("session.continue", "kind") => matches!(value.as_str(), Some("claude" | "codex" | "agy")),
            ("session.renew", "kind") => matches!(value.as_str(), Some("claude" | "codex" | "agy" | "local")),
            ("session.continue", "again") => valid_str(value, 64),
            ("bot.pin", "kind") => matches!(value.as_str(), Some("claude" | "codex" | "agy")),
            ("bot.pin" | "bot.move", "dir") => matches!(value, Value::String(s) if lico_util::shape::valid_path_shape(s)),
            ("bot.pin", "account") => valid_str(value, 64),
            ("bot.pin", "session") => valid_str(value, 64),
            ("bot.pin", "generation") => in_range(value, 1, i64::MAX),
            ("bot.unpin" | "bot.move" | "bot.find" | "bot.session", "bot") => matches!(value, Value::String(s) if lico_bots::bots::valid_text(s)),
            ("bot.find", "query") => matches!(value, Value::String(s) if !s.is_empty() && s.chars().count() <= lico_search::bot_find::MAX_QUERY),
            ("bot.find", "kind") => bots_read::Kinds::parse(value.as_str()).is_some() && value.is_string(),
            ("bot.find", "limit") => in_range(value, 1, lico_search::bot_find::MAX_LIMIT as i64),
            ("numbers.read", "after_rev") => value.as_u64().is_some(),
            ("numbers.read", "hold_ms") => in_range(value, 0, numbers::HOLD_MAX_MS),
            ("reports.read", field) => reports::valid_field(field, value),
            ("find.words", "query") => matches!(value, Value::String(s) if !s.is_empty() && s.chars().count() <= lico_search::bot_find::MAX_QUERY),
            ("find.words", "limit") => in_range(value, 1, lico_search::bot_find::MAX_LIMIT as i64),
            ("find.words", "after") => matches!(value, Value::String(s) if !s.is_empty() && s.chars().count() <= 160),
            ("find.words", "sorts") => find_words::sorts_of(Some(value)).is_some() && !request.contains_key("ssh_host"), // (another computer does not know them)
            ("find.words", "ssh_host") => matches!(value, Value::String(s) if crate::ssh_port::valid_ssh_host(s)),
            ("bot.session", "chat") => valid_str(value, 160),
            ("bot.session", "before") => in_range(value, 0, i64::MAX),
            ("bot.session", "bytes") => in_range(value, 1, bots_read::PAGE_MAX as i64),
            ("bot.memory" | "bot.refresh", "bot") => matches!(value, Value::String(s) if lico_bots::bots::parse_memory_address(s).is_some()),
            ("bot.memory", "previous") => value.is_boolean(),
            ("session.continue", "conversation") => valid_conversation(value),
            ("session.create" | "session.renew", "endpoint") => matches!(value, Value::String(s) if lico_driver::parse_endpoint(s).is_some()),
            ("session.create" | "session.renew", "api") => matches!(value, Value::String(s) if lico_driver::parse_api(s).is_some()),
            ("session.create" | "session.renew", "context_tokens") => in_range(value, 512, 1_048_576),
            ("session.create" | "session.renew", "ssh_host") => matches!(value, Value::String(s) if crate::ssh_port::valid_ssh_host(s)),
            ("session.create", "pane_host") => value.as_str().is_some_and(|s| lico_driver::parse_pane_host(s).is_some()),
            ("session.create", "vision" | "enable_thinking") => value.is_boolean(),
            ("session.create", "response_format") => value.as_str().is_some_and(|s| lico_driver::parse_response_format(s).is_some()),
            ("session.create", "account") | ("session.rebind", "account") | ("account.rename", "account") | ("account.default", "account") | ("account.credential", "account") | ("account.credential", "credential_ref") | ("account.affected", "account") | ("account.remove", "account") => valid_str(value, 64),
            ("account.login.start", "account") | ("account.login.cancel", "account") | ("account.login.status", "account") | ("account.login.input", "account") => valid_str(value, 64),
            ("account.login.start", "method") => matches!(value.as_str(), Some("browser" | "device")),
            ("host.stop", "force") => value.is_boolean(),
            ("host.stop", "build") => valid_str(value, 32),
            ("account.login.status", "check") => value.is_boolean(),
            ("account.login.input", "code") => matches!(value, Value::String(s) if !s.is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control)),
            ("account.remove", "sessions") => matches!(value.as_str(), Some("detach" | "end")),
            ("account.create", "provider") => matches!(value.as_str(), Some("codex" | "claude" | "agy")),
            ("account.create", "ssh_host") => matches!(value, Value::Null) || matches!(value, Value::String(s) if crate::ssh_port::valid_ssh_host(s)),
            ("account.create" | "account.rename", "label") => valid_label(value),
            ("history", "before") => in_range(value, i64::MIN, i64::MAX), // below zero: a line of an agy conversation's own store (`M25-P26`)
            ("stamps", "from" | "until") => in_range(value, i64::MIN, i64::MAX),
            ("history", "limit") => in_range(value, 1, 200),
            ("session.create", "cwd") => matches!(value, Value::String(s) if lico_util::shape::valid_path_shape(s)),
            ("session.create", "worktree_branch") => matches!(value, Value::String(s) if crate::worktree::valid_branch_shape(s)),
            ("session.close" | "session.purge", "worktree") => matches!(value.as_str(), Some("keep" | "remove")),
            ("session.close" | "session.purge", "force_dirty") | ("session.resume", "carry_on") => value.is_boolean(),
            ("session.close", "hide_tab") => value.is_boolean(),
            ("session.close", "by") => matches!(value.as_str(), Some("person" | "guard")),
            ("session.create" | "session.rename", "name") => matches!(value, Value::String(s) if crate::wire::valid_name(s)),
            ("session.create" | "session.renew" | "session.choose", "model") | ("session.choose", "planner" | "executor") => matches!(value, Value::String(s) if crate::settings_record::valid_model(s)),
            ("session.create" | "session.choose", "effort") => matches!(value, Value::String(s) if crate::settings_record::valid_effort(s)),
            ("session.create", "resume_id") => valid_request_id(value),
            ("session.create", "resume_latest" | "start" | "keep_name") => value.is_boolean(),
            ("session.resume" | "session.create", "via") => matches!(
                value.as_str(),
                Some("gui:card" | "gui:search" | "gui:ctrl_r" | "gui:menu" | "gui:enter" | "gui:auto" | "cli" | "http")
            ),
            ("session.create", "rate") => in_range(value, 0, 10_000),
            ("session.create", "history") => in_range(value, 0, 100_000),
            ("session.create", "payload") => in_range(value, 1, 4096),
            ("input" | "input.status", "request_id") => valid_request_id(value),
            ("input", "attachment") => matches!(value, Value::String(s) if crate::pasted::valid_name(s)), // the NAME of a file in the pasted folder; the host builds the path
            ("input", "attachments") => matches!(value, Value::Array(arr) if !arr.is_empty() && arr.len() <= 4 && arr.iter().all(|v| matches!(v, Value::String(s) if crate::pasted::valid_name(s)))),
            ("input" | "transfer.send", "text") => valid_text(value),
            ("transfer.send", "from" | "to") => valid_str(value, 64),
            ("transfer.send", "kind") => matches!(value.as_str(), Some("text" | "lines" | "conversation")),
            ("approval.answer" | "approval.text", "approval_id") => in_range(value, 1, i64::MAX),
            ("approval.text", "offset") => in_range(value, 0, i64::MAX),
            ("approval.text", "limit") => in_range(value, 4, crate::pending::PAGE as i64),
            ("approval.answer", "answer") => matches!(value.as_str(), Some("allow" | "deny")),
            ("approval.answer", "keep") => value.is_boolean(),
            ("view.attach", "kind") => matches!(value.as_str(), Some("gui" | "cli")),
            ("view.detach", "view") => valid_str(value, 64),
            ("clipboard.write", "kind") => matches!(value.as_str(), Some("text" | "image")),
            ("clipboard.write", "text") => matches!(value, Value::String(s) if !s.is_empty() && s.len() <= MAX_INPUT_TEXT), // any character: a clipboard holds what it holds
            ("clipboard.write", "path") => matches!(value, Value::String(s) if lico_os::rooted(s) && lico_util::shape::valid_path_shape(s)),
            ("clipboard.write", "timeout_ms") => in_range(value, 1, crate::clipwrite::TIMEOUT_CEILING_MS),
            ("clipboard.done", "req") => valid_request_id(value),
            ("clipboard.done", "ok") => value.is_boolean(),
            ("clipboard.done", "kind") => matches!(value.as_str(), Some("text" | "image")),
            ("clipboard.done", "error") => valid_str(value, 32),
            ("clipboard.done", "bytes") => in_range(value, 0, i64::MAX),
            ("clipboard.done", "width" | "height") => in_range(value, 1, 8000),
            ("settings.set", "clipboard_write" | "agent_panes" | "agent_panes_pause" | "agent_talk" | "notifications" | "fold_answers" | "show_hidden" | "call_tab" | "claude_chrome" | "goes_on" | "global_rules" | "claude_ai") => value.is_boolean(),
            ("settings.set", "native_claude" | "native_codex") => matches!(value.as_str(), Some("on" | "off" | "ask")),
            ("settings.set", "group_by") => matches!(value.as_str(), Some("account" | "workspace")),
            ("settings.set", "theme") => matches!(value.as_str(), Some("dark" | "light" | "system")),
            ("settings.set", "language") => matches!(value.as_str(), Some("en" | "ko")),
            ("settings.set", "chat_verbosity") => matches!(value.as_str(), Some("chat" | "detail")),
            ("settings.set", "font_px") => in_range(value, crate::host_settings::MIN_FONT_PX, crate::host_settings::MAX_FONT_PX),
            ("settings.set", "last_cwd") => matches!(value, Value::String(s) if s.is_empty() || lico_util::shape::valid_path_shape(s)),
            ("settings.set", "last_view") => matches!(value.as_str(), Some("start" | "files" | "session")),
            ("settings.set", "last_session") => matches!(value, Value::String(s) if s.is_empty() || crate::host_settings::valid_session_ref(s)),
            ("settings.set", "dir_history") => crate::host_settings::valid_dir_history_array(value),
            ("settings.set", "dir_history_idx") => in_range(value, 0, crate::host_settings::MAX_DIR_NAV as i64 - 1),
            ("settings.set", "dir_bookmarks") => crate::host_settings::valid_dir_bookmarks_array(value),
            ("folder.git", "cwd") => valid_str(value, 1024),
            ("folder.list", "cwd") | ("folder.read", "path") => matches!(value, Value::String(s) if lico_util::shape::valid_path_shape(s)),
            ("folder.list", "show_hidden") => value.is_boolean(),
            ("files.place", "session") => valid_str(value, 64),
            ("files.place", "paths") => crate::file_place::valid_paths(value),
            ("folder.git" | "folder.list" | "folder.read", "ssh_host") => {
                matches!(value, Value::Null) || matches!(value, Value::String(s) if crate::ssh_port::valid_ssh_host(s))
            }
            ("llm.discover", "ssh_host") => matches!(value, Value::String(s) if crate::ssh_port::valid_ssh_host(s)),
            ("llm.discover", "all_users") => value.is_boolean(),
            ("ssh.check", "host") => matches!(value, Value::String(s) if crate::ssh_port::valid_ssh_host(s)),
            ("session.search", "query") => crate::search::valid_query(value),
            ("session.search", "limit") => in_range(value, 1, crate::search::MAX_LIMIT as i64),
            ("session.chats", "cwd") => matches!(value, Value::String(s) if lico_util::shape::valid_path_shape(s)),
            ("session.chats", "global" | "all") => value.is_boolean(),
            ("session.chats", "ssh_host") => matches!(value, Value::Null) || matches!(value, Value::String(s) if crate::ssh_port::valid_ssh_host(s)),
            ("session.chats", "account") => valid_request_id(value),
            ("session.chats", "query") => crate::chats::valid_query(value),
            ("session.chats", "said_of") => matches!(value, Value::String(s) if lico_util::shape::valid_provider_session(s)),
            ("session.chats", "recorded" | "others" | "pages" | "agy") => value.is_boolean(),
            ("session.chats", "offset") => in_range(value, 0, 1_000_000),
            ("session.chats", "limit") => in_range(value, 1, crate::chats::MAX_LIMIT as i64),
            ("call.list", "include_closed") => value.is_boolean(),
            ("call.get" | "call.say" | "call.hangup" | "call.close", "call") => valid_request_id(value),
            ("call.start", "from" | "to") | ("call.say", "to") => valid_str(value, 64),
            ("call.start" | "call.say", "text") => valid_text(value),
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    required.iter().all(|key| request.contains_key(*key))
        && (op != "transfer.send" || transfer_shape(request))
        && (op != "clipboard.write" || clipboard_shape(request))
        && (op != "bot.pin" || bot_pin_shape(request))
        && (op != "session.archive" || archive_shape(request))
        && (op != "session.continue" || request.contains_key("session") != request.contains_key("conversation") && !(request.contains_key("again") && request.contains_key("conversation")))
        && (op != "settings.set"
            || [
                "clipboard_write",
                "agent_panes",
                "agent_panes_pause",
                "agent_talk",
                "notifications",
                "fold_answers",
                "group_by",
                "theme",
                "language",
                "chat_verbosity",
                "call_tab",
                "claude_chrome",
                "goes_on",
                "global_rules", "claude_ai",
                "font_px",
                "last_cwd",
                "last_view",
                "last_session",
                "show_hidden",
                "dir_history",
                "dir_history_idx",
                "dir_bookmarks",
                "native_claude",
                "native_codex",
            ]
            .iter()
            .any(|k| request.contains_key(*k)))
        && !(op == "session.chats" && request.contains_key("cwd") && request.get("global") == Some(&Value::Bool(true)))
        && !(op == "session.chats"
            && request.get("all") == Some(&Value::Bool(true))
            && (request.contains_key("cwd") || request.get("global") == Some(&Value::Bool(true)) || matches!(request.get("ssh_host"), Some(Value::String(_)))))
        && (op != "session.create" || !request.contains_key("ssh_host") || request.get("kind").and_then(Value::as_str).is_some_and(lico_driver::local_kind))
        && (op != "session.create"
            || request.get("kind").and_then(Value::as_str).is_some_and(lico_driver::local_kind)
            || (!request.contains_key("pane_host") && !request.contains_key("vision") && !request.contains_key("enable_thinking") && !request.contains_key("response_format")))
        && (op != "session.create" || request.get("pane_host").and_then(Value::as_str) != Some("ssh") || request.contains_key("ssh_host"))
        && (op != "input" || !(request.contains_key("attachment") && request.contains_key("attachments")))
}

/// A text write has `text` and no `path`; a picture write has `path` and no `text`.
/// A conversation that began outside Lico (`session.continue`, `M25-P20`): the program and the program's own number of it, and optionally the account whose home holds it, the folder and the name
/// the new session takes. Anything else is refused.
fn valid_conversation(value: &Value) -> bool {
    let Value::Object(fields) = value else { return false };
    fields.iter().all(|(key, v)| match key.as_str() {
        "program" => matches!(v.as_str(), Some("claude" | "codex" | "agy")),
        "id" => matches!(v, Value::String(s) if lico_util::shape::valid_provider_session(s)),
        "account" => valid_request_id(v),
        "folder" => matches!(v, Value::String(s) if lico_util::shape::valid_path_shape(s) && std::path::Path::new(s).is_absolute()),
        "name" => matches!(v, Value::String(s) if !s.trim().is_empty() && crate::wire::valid_name(s)),
        _ => false,
    }) && fields.contains_key("program")
        && fields.contains_key("id")
}

/// `session.archive` names either `session` or (`provider` + `provider_session`), never both or neither.
fn archive_shape(request: &Map<String, Value>) -> bool {
    let by_session = request.contains_key("session");
    let by_conv = request.contains_key("provider") || request.contains_key("provider_session");
    by_session != by_conv && (!by_conv || (request.contains_key("provider") && request.contains_key("provider_session")))
}

/// A pin is of a new session (`dir` and `kind`, and perhaps an `account`) or of a session that is there (`session`, and perhaps a `generation` and a `dir`): never a mix of the two.
fn bot_pin_shape(request: &Map<String, Value>) -> bool {
    if request.contains_key("session") {
        !request.contains_key("kind") && !request.contains_key("account")
    } else {
        request.contains_key("dir") && request.contains_key("kind") && !request.contains_key("generation")
    }
}

fn clipboard_shape(request: &Map<String, Value>) -> bool {
    if request.get("kind").and_then(Value::as_str) == Some("image") {
        request.contains_key("path") && !request.contains_key("text")
    } else {
        request.contains_key("text") && !request.contains_key("path")
    }
}

/// A conversation is the whole conversation of the session `from`: it has no text. Text and lines are text, and `from` is the person's choice.
fn transfer_shape(request: &Map<String, Value>) -> bool {
    if request.get("kind").and_then(Value::as_str) == Some("conversation") {
        request.contains_key("from") && !request.contains_key("text")
    } else {
        request.contains_key("text") && !request.contains_key("full")
    }
}

/// A `session.create` as a part completed it: a conversation kept on another computer, named, is completed with what the note beside its record says (M30-P02).
/// Every other request is returned as it is. What a part gives is trusted no more than a request: it must name a model server and be a request the host takes, or
/// the record is of a `record_format` this Lico cannot open by its name alone. Both doors use this one function.
pub(crate) fn completed_create<'a>(shared: &Shared, request: &'a Map<String, Value>) -> Result<Cow<'a, Map<String, Value>>, &'static str> {
    let Some(whole) = crate::hooks::complete_create(shared, request).transpose()? else { return Ok(Cow::Borrowed(request)) };
    let mut checked = whole.clone();
    checked.insert("op".into(), json!("session.create"));
    if crate::folders::settings_of_request(&whole).target.is_none() || !valid_request("session.create", &checked) {
        return Err("record_format");
    }
    Ok(Cow::Owned(whole))
}

/// A window attached a view of the session `id`: its tab is looked at.
pub(crate) fn view_of(shared: &Arc<Shared>, id: &str) {
    if let Some(session) = core::find(shared, id) {
        crate::hooks::looked_at(shared, &session, &mut session.lock().unwrap());
    }
}

/// Shared non-streaming request dispatcher used by both the Unix socket (`via_http = false`) and `POST /v1` (`via_http = true`).
/// Returns `None` only for socket-bound operations (`SOCKET_ONLY_OPS`) when `via_http` is `false`.
pub(crate) fn dispatch_request(shared: &Arc<Shared>, op: &str, request: &Map<String, Value>, via_http: bool) -> Option<core::Reply> {
    if via_http && (crate::admin::SOCKET_ONLY_OPS.contains(&op) || (op == "input" && (request.contains_key("attachment") || request.contains_key("attachments")))) {
        return Some(Err("bad_request"));
    }
    if let Some(reply) = lico_driver::ops_call(&(shared.clone() as lico_driver::Opaque), op, request) {
        return Some(reply);
    }
    let session = text(request, "session");
    let generation = int(request, "generation");
    let result = match op {
        "hello" => core::hello(shared),
        "capabilities" => crate::admin::capabilities(shared),
        "status" => {
            let mut r = core::status(shared);
            if let Ok(reply) = &mut r {
                reply.insert("providers_installed".into(), crate::provider_install::providers_installed(shared));
                crate::lifecycle::guard_tick(shared, reply);
                if let Some(dir) = shared.cfg.registry_dir.parent() {
                    let l = crate::guard::limits(dir);
                    let c = crate::guard::context_limits(dir);
                    reply.insert("context_limits".into(), json!({"warn": c.warn, "limit": c.limit}));
                    reply.insert("memory_limits".into(), json!({"warn_mb": l.warn_mb, "limit_mb": l.limit_mb, "stall_s": crate::guard::stall_secs(dir)}));
                    if let Some(opened) = crate::notify::opened(shared) {
                        reply.insert("opened".into(), opened);
                    }
                    if let Some(focus) = crate::admin::current_focus(shared) {
                        reply.insert("focus".into(), focus);
                    }
                    if let Some((available, total)) = crate::guard::machine_memory() {
                        reply.insert("machine_memory".into(), json!({"available_kb": available, "total_kb": total}));
                    }
                }
            }
            r
        }
        "session.list" => core::session_list(shared),
        "resources" => core::resources(shared),
        "session.resume" => {
            let prov_sid = core::find(shared, session).and_then(|f| f.lock().unwrap().codex_thread.clone());
            let r = crate::held::refuse_resume(shared, session).and_then(|()| crate::put_away::refuse_resume(shared, session)).and_then(|()| core::session_resume_keeping(shared, session, generation.unwrap_or(0))); // a program is not started on a conversation another process drives (M25-P32)
            crate::lifecycle::log_resume("session.resume", session, prov_sid.as_deref(), false, via_http, request.get("via").and_then(Value::as_str), &r);
            if r.is_ok() {
                crate::guard::clear(session);
                bots_ops::resumed(shared, session); // a pinned Bot the person brought back is kept alive again
                if request.get("carry_on") == Some(&json!(true)) {
                    crate::input::again(shared, session); // what waited for the program goes first: the person's words, or a `/compact` (M31-P07x)
                    crate::input::carry_on(shared, session); // its turn was cut by the replacement of the host (M31-P07l) or by the person's choice in the question of memory (M31-P07p)
                } else {
                    crate::input::started(shared, session); // the person ended it and comes back later: what waited is in the record and not sent by itself
                }
            }
            r
        }
        "session.renew" => {
            let r = renewed::run(shared, session, generation.unwrap_or(0), request.get("kind").and_then(Value::as_str), crate::folders::settings_of_request(request));
            if r.as_ref().is_ok_and(|said| said["session"] == *session) {
                crate::guard::clear(session);
                bots_ops::resumed(shared, session);
            }
            r
        }
        "session.move" => session_move::run(shared, session, generation.unwrap_or(0), text(request, "dir"), request.get("mode").and_then(Value::as_str)),
        "project.migrate" => project_migrate::run(shared, request),
        "session.purge" => {
            let r = core::session_purge_with(shared, session, generation.unwrap_or(0), request.get("worktree").and_then(Value::as_str), request.get("force_dirty").and_then(Value::as_bool).unwrap_or(false));
            if r.is_ok() {
                bots_ops::purged(shared, session); // the address of a Bot whose session was deleted names nothing any more
            }
            r
        }
        "session.close" => {
            let r = crate::lifecycle::session_close_opts(
                shared,
                session,
                generation.unwrap_or(0),
                request.get("worktree").and_then(Value::as_str),
                request.get("force_dirty").and_then(Value::as_bool).unwrap_or(false),
                request.get("hide_tab").and_then(Value::as_bool).unwrap_or(false),
            );
            if r.is_ok() {
                crate::guard::record(session, request.get("by").and_then(Value::as_str));
                bots_ops::closed(shared, session, request.get("by").and_then(Value::as_str)); // a pinned Bot the person closed is not brought back by the host
            }
            r
        }
        "session.create" => {
            let r = completed_create(shared, request).and_then(|request| {
                crate::new_session::session_create(
                    shared,
                    text(&request, "kind"),
                    int(&request, "rate").unwrap_or(0) as u64,
                    int(&request, "history").unwrap_or(0) as u64,
                    int(&request, "payload").unwrap_or(shared.cfg.payload as i64) as usize,
                    request.get("account").and_then(Value::as_str),
                    text(&request, "mode"),
                    crate::folders::settings_of_request(&request),
                )
                .map(|made| crate::seat::kept(shared, request.get("keep_name") == Some(&json!(true)), made))
            });
            let rid = request.get("resume_id").and_then(Value::as_str);
            let latest = request.get("resume_latest").and_then(Value::as_bool).unwrap_or(false);
            if rid.is_some() || latest {
                crate::lifecycle::log_resume("session.create", "", rid, latest, via_http, request.get("via").and_then(Value::as_str), &r);
            }
            r
        }
        "session.rename" => crate::folders::rename(shared, session, text(request, "name")),
        "session.archive" if request.contains_key("session") => crate::put_away::archive_session(
            shared,
            session,
            request.get("archived") == Some(&json!(true)),
            request.get("force") == Some(&json!(true)),
        ),
        "session.archive" => crate::put_away::archive(
            shared,
            text(request, "provider"),
            text(request, "provider_session"),
            request.get("archived") == Some(&json!(true)),
            request.get("force") == Some(&json!(true)),
        ),
        "session.focus" => crate::admin::session_focus(shared, session),
        "session.place" => crate::place::place(shared, session, request.get("before").and_then(Value::as_str)),
        "session.interrupt" => crate::input::interrupt(shared, session, generation.unwrap_or(0)),
        "session.mode" => crate::admin::session_mode(shared, session, generation.unwrap_or(0), text(request, "mode")),
        "session.choices" => choices::choices(shared, session),
        // a role of agy's Orchestrator is a change of the settings of a home, and is asked for in a call of its own: with a model or an effort it would be half done when one is refused
        "session.choose" if request.contains_key("planner") || request.contains_key("executor") => match request.contains_key("model") || request.contains_key("effort") {
            true => Err("bad_request"),
            false => roles::set(shared, session, generation.unwrap_or(0), request.get("planner").and_then(Value::as_str), request.get("executor").and_then(Value::as_str)).and_then(|()| choices::choices(shared, session)),
        },
        "session.choose" => choices::choose(shared, session, generation.unwrap_or(0), request.get("model").and_then(Value::as_str), request.get("effort").and_then(Value::as_str), request.get("ultracode").and_then(Value::as_bool)),
        "bot.pin" if request.contains_key("session") => bots_ops::pin_session(shared, session, generation, request.get("dir").and_then(Value::as_str)), // a session that is there (M25-P37)
        "bot.pin" => bots_ops::pin(shared, text(request, "dir"), text(request, "kind"), request.get("account").and_then(Value::as_str)),
        "bot.unpin" => bots_ops::unpin(shared, text(request, "bot")),
        "bot.move" => bots_ops::move_bot(shared, text(request, "bot"), text(request, "dir")),
        "bot.list" => bots_ops::list(shared),
        "numbers.read" => numbers::read(shared, request.get("after_rev").and_then(Value::as_u64), Duration::from_millis(request.get("hold_ms").and_then(Value::as_u64).unwrap_or(0))),
        "reports.read" => reports::read(shared, request),
        "bot.find" => bots_read::bot_of(shared, text(request, "bot")).and_then(|bot| bots_read::find(shared, &bot, text(request, "query"), request.get("kind").and_then(Value::as_str), int(request, "limit").map(|n| n as usize))),
        "find.words" => match (request.get("ssh_host").and_then(Value::as_str), int(request, "limit").map(|n| n as usize), request.get("after").and_then(Value::as_str)) {
            (Some(host), limit, after) => find_words::there::find(shared, host, text(request, "query"), limit, after), // the chats kept on that computer (M30-P03)
            (None, limit, after) => find_words::sorts_of(request.get("sorts")).ok_or("bad_request").and_then(|sorts| find_words::find(shared, text(request, "query"), limit, after, sorts)),
        },
        "bot.memory" => bots_ops::memory(shared, text(request, "bot"), request.get("previous").and_then(Value::as_bool).unwrap_or(false)),
        "bot.refresh" => bots_refresh::refresh(shared, text(request, "bot")),
        "bot.session" => bots_read::bot_of(shared, text(request, "bot")).and_then(|bot| bots_read::session(shared, &bot, text(request, "chat"), int(request, "before"), int(request, "bytes").map(|n| n as usize))),
        "session.continue" => match request.get("conversation").and_then(Value::as_object) {
            Some(conversation) => continued::outside(shared, conversation, text(request, "kind")),
            None => continued::run(shared, session, text(request, "kind"), request.get("again").and_then(Value::as_str)),
        },
        "session.options" => crate::folders::options(shared),
        "session.rebind" => crate::admin::session_rebind(shared, session, generation.unwrap_or(0), text(request, "account")),
        "account.create" => crate::admin::account_create_with(shared, text(request, "provider"), text(request, "label"), request.get("ssh_host").and_then(Value::as_str)),
        "account.rename" => crate::admin::account_rename(shared, text(request, "account"), text(request, "label")),
        "account.list" => crate::admin::account_list(shared),
        "account.default" => crate::admin::account_default(shared, text(request, "account")),
        "history" => crate::readback::history(shared, session, int(request, "before").unwrap_or(0), int(request, "limit").unwrap_or(100), &crate::chats_port::HostAccountsPort),
        "stamps" => crate::readback::stamps(shared, session, int(request, "from").unwrap_or(0), int(request, "until").unwrap_or(0), &crate::chats_port::HostAccountsPort),
        "account.affected" => crate::admin::account_affected(shared, text(request, "account")),
        "account.login.start" => crate::login::start(shared, text(request, "account"), if text(request, "method").is_empty() { "browser" } else { text(request, "method") }),
        "account.login.input" => crate::login::input(shared, text(request, "account"), text(request, "code")),
        "account.login.status" => crate::login::status(shared, text(request, "account"), request.get("check").and_then(Value::as_bool).unwrap_or(false)),
        "host.stop" => core::host_stop(shared, request.get("force").and_then(Value::as_bool).unwrap_or(false), request.get("build").and_then(Value::as_str)),
        "account.login.cancel" => crate::login::cancel(shared, text(request, "account")),
        "account.remove" => crate::admin::account_remove(shared, text(request, "account"), text(request, "sessions")),
        "account.credential" => crate::admin::account_credential(shared, text(request, "account"), text(request, "credential_ref")),
        "snapshot" => core::snapshot(shared, session, generation),
        "input" => {
            crate::guard::note_input(session);
            let attachments: Vec<String> = if let Some(arr) = request.get("attachments").and_then(Value::as_array) {
                arr.iter().filter_map(Value::as_str).map(str::to_string).collect()
            } else {
                request.get("attachment").and_then(Value::as_str).map(str::to_string).into_iter().collect()
            };
            crate::pasted::with_cleanup_many(&shared.cfg.handoff_dir, &attachments, |atts| {
                crate::input::send_with_attachments(shared, session, Some(generation.unwrap_or(0)), text(request, "request_id"), text(request, "text"), crate::session::Origin::Person, atts)
            })
        }
        "transfer.send" if text(request, "kind") == "conversation" && request.get("full") == Some(&json!(true)) => crate::transfer::hand_over_full(shared, text(request, "from"), text(request, "to")),
        "transfer.send" if text(request, "kind") == "conversation" => crate::transfer::hand_over(shared, text(request, "from"), text(request, "to")),
        "transfer.send" => crate::transfer::send(shared, request.get("from").and_then(Value::as_str), text(request, "to"), text(request, "kind"), text(request, "text"), crate::transfer::By::Person),
        "input.status" => crate::input::status(shared, session, text(request, "request_id")),
        "approval.text" => crate::pending::text_page(shared, session, generation.unwrap_or(0), int(request, "approval_id").unwrap_or(0), int(request, "offset").unwrap_or(0) as usize, int(request, "limit").unwrap_or(crate::pending::PAGE as i64) as usize),
        "approval.answer" => crate::input::approval_answer(shared, session, generation.unwrap_or(0), int(request, "approval_id").unwrap_or(0), text(request, "answer"), request.get("keep").and_then(Value::as_bool).unwrap_or(false)),
        "settings.set" => {
            let reply = crate::admin::apply_settings(shared, crate::host_settings::Patch::of_map(request));
            if reply.is_ok() && (request.contains_key("native_claude") || request.contains_key("native_codex")) {
                crate::chats::prewarm(shared, std::sync::Arc::new(crate::chats_port::HostAccountsPort)); // a provider's own home was turned on: its index is built now, not by the first list that asks
            }
            reply
        }
        "folder.git" => match request.get("ssh_host").and_then(Value::as_str) {
            Some(host) => crate::ssh_port::folder_git(shared, host, text(request, "cwd")),
            None => crate::seat::folder_about(shared, text(request, "cwd")),
        },
        "folder.list" => {
            let show_hidden = request.get("show_hidden").and_then(Value::as_bool).unwrap_or(false);
            crate::workspace::folder_list(shared, request.get("ssh_host").and_then(Value::as_str), text(request, "cwd"), show_hidden) // with the folder whose tabs the window shows (M29-P19)
        }
        "folder.read" => match request.get("ssh_host").and_then(Value::as_str) {
            Some(host) => crate::ssh_port::folder_read(shared, host, text(request, "path"), &crate::ssh_port::RemoteHostPort),
            None => crate::fsview::folder_read(shared, text(request, "path")),
        },
        "files.place" => crate::file_place::place(shared, session, &request["paths"]),
        "ssh.hosts" => crate::ssh_port::ssh_hosts(shared),
        "ssh.check" => crate::ssh_port::ssh_check(shared, text(request, "host")),
        "llm.discover" => crate::llm::discover(shared, request),
        "session.search" => crate::search::search_op(shared, text(request, "query"), request.get("session").and_then(Value::as_str), int(request, "limit").unwrap_or(crate::search::DEFAULT_LIMIT as i64) as usize),
        "session.chats" => crate::chats::session_chats(shared, request, &crate::chats_port::HostAccountsPort),
        "display.ensure" => crate::vdisplay::ensure(shared, session),
        "display.status" => crate::vdisplay::status_op(shared, session),
        "display.stop" => crate::vdisplay::stop_op(shared, session),
        "real_screen.stop" => crate::computer::real::stop_op(shared, request.get("session").and_then(Value::as_str)),
        "call.list" | "call.get" | "call.start" | "call.say" | "call.hangup" | "call.close" => crate::call_room::dispatch_op(shared, op, request),
        "view.detach" => core::view_detach(shared, text(request, "view")),
        _ => return None,
    };
    Some(result)
}

fn handle(shared: &Arc<Shared>, sub: &Arc<Sub>, raw: &[u8], pass: &mut Option<Pass>) {
    let parsed: Option<Value> = serde_json::from_slice(raw).ok();
    let Some(Value::Object(request)) = parsed else { return fail(sub, "bad_request", None) };
    let rid = request.get("id").cloned();
    if let Some(v) = request.get("v").and_then(Value::as_i64) {
        if v != 1 {
            return fail(sub, "version_unsupported", rid.as_ref());
        }
    }
    let Some(Value::String(op)) = request.get("op").cloned() else { return fail(sub, "bad_request", rid.as_ref()) };
    if !OPS.contains(&op.as_str()) {
        return fail(sub, "unknown_op", rid.as_ref());
    }
    if !valid_request(&op, &request) {
        return fail(sub, "bad_request", rid.as_ref());
    }
    if op.ends_with(".watch") {
        *pass = None; // it waits until something happens: nobody waits for its end
    }
    let result = if let Some(reply) = dispatch_request(shared, &op, &request, false) {
        reply
    } else {
        match op.as_str() {
            "picture.slot" => crate::pasted::slot(shared),
            "view.attach" => match core::view_attach(shared, Some((sub, &rid)), text(&request, "session"), int(&request, "generation"), int(&request, "after").unwrap_or(-1)) {
                Ok(body) => {
                    if text(&request, "kind") == "gui" {
                        crate::clipwrite::mark_gui(shared, body.get("view").and_then(Value::as_str).unwrap_or_default());
                    }
                    view_of(shared, text(&request, "session"));
                    return; // the reply was queued under the session lock
                }
                Err(code) => Err(code),
            },
            "clipboard.write" => crate::clipwrite::write(shared, &request),
            "clipboard.done" => crate::clipwrite::done(shared, sub, &request),
            _ => return stream_op(shared, sub, &request, &op, &rid),
        }
    };
    match result {
        Ok(body) => sub.push(encode(reply_fields(&rid, body))),
        Err(code) => fail(sub, code, rid.as_ref()),
    }
}

/// `subscribe` and `unsubscribe` change what this connection receives.
fn stream_op(shared: &Arc<Shared>, sub: &Arc<Sub>, request: &Map<String, Value>, op: &str, rid: &Option<Value>) {
    let reply = |body: Value| sub.push(encode(reply_fields(rid, obj(body))));
    let Some(session) = core::find(shared, text(request, "session")) else { return fail(sub, "unknown_session", rid.as_ref()) };
    let mut guard = session.lock().unwrap();
    if let Some(g) = int(request, "generation") {
        if g != guard.generation as i64 {
            return fail(sub, "stale_generation", rid.as_ref());
        }
    }
    if op == "unsubscribe" {
        guard.subs.retain(|s| !Arc::ptr_eq(s, sub));
        sub.clear_overflow(&guard.id);
        return reply(json!({"session": guard.id, "seq": guard.last_seq()}));
    }
    crate::hooks::looked_at(shared, &session, &mut guard); // lines that are on another computer are read there while the tab is shown (M30-P06)
    let after = int(request, "after").unwrap_or(-1);
    let want_snapshot = request.get("snapshot").and_then(Value::as_bool) == Some(true);
    let (oldest, last) = (guard.oldest(), guard.last_seq());
    let id = guard.id.clone();
    let mut body = json!({"session": id, "generation": guard.generation});
    let valid = oldest <= after + 1 && after <= last;
    if want_snapshot || !valid {
        // the latest screen now, live records after it; a stale cursor is a gap
        body["gap"] = json!(!valid);
        body["snapshot"] = Value::Object(guard.snapshot());
        body["from"] = json!(last + 1);
        if want_snapshot {
            body["missed"] = if valid { json!(last - after) } else { Value::Null };
        }
        reply(body);
        sub.clear_overflow(&id);
        guard.add_sub(sub);
    } else {
        body["gap"] = json!(false);
        body["from"] = json!(after + 1);
        reply(body);
        sub.clear_overflow(&id);
        drop(guard);
        core::replay(&session, sub, &id, after);
    }
}

pub fn connection(stream: UnixStream, shared: Arc<Shared>) {
    if !peer_is_owner(&stream) {
        return;
    }
    let sub = Sub::new(shared.cfg.queue_bytes);
    let writer = {
        let sub = sub.clone();
        let mut out = stream.try_clone().expect("clone");
        let _ = out.set_write_timeout(Some(Duration::from_secs(30))); // a stalled peer is cut off
        thread::spawn(move || {
            while let Some(line) = sub.pop_wait() {
                if line.is_empty() {
                    continue;
                }
                if out.write_all(&line).is_err() {
                    break;
                }
            }
            sub.closed.store(true, Ordering::Relaxed);
            let _ = out.shutdown(std::net::Shutdown::Both); // ends the reader too
        })
    };
    let mut input = stream;
    let mut pending: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let too_large = |sub: &Arc<Sub>| {
        let mut body = Map::new();
        body.insert("ok".into(), json!(0));
        body.insert("error".into(), json!("too_large"));
        sub.push(encode(body));
    };
    'read: loop {
        let mut pass = Some(DOORS.next(input.as_raw_fd()).unwrap_or_else(|| lico_procs::rest())); // the host becomes another build: the connection ends with it
        let n = match input.read(&mut chunk) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        pending.extend_from_slice(&chunk[..n]);
        while let Some(pos) = pending.iter().position(|b| *b == b'\n') {
            let raw: Vec<u8> = pending.drain(..=pos).collect();
            if raw.len() > MAX_REQUEST {
                too_large(&sub);
                break 'read;
            }
            handle(&shared, &sub, &raw[..raw.len() - 1], &mut pass);
            if sub.closed.load(Ordering::Relaxed) {
                break 'read;
            }
        }
        if pending.len() > MAX_REQUEST {
            too_large(&sub);
            break;
        }
    }
    core::drop_connection(&shared, &sub);
    thread::sleep(Duration::from_millis(20)); // let the writer flush a final error line
    sub.closed.store(true, Ordering::Relaxed);
    let _ = input.shutdown(std::net::Shutdown::Both); // frees a writer stuck on a peer that never reads
    sub.wake.notify_one();
    let _ = writer.join();
}

/// The host's keep-alive of the pinned Bots (M25-P28a), called about once a second.
pub(crate) fn keep_bots_alive(shared: &Arc<Shared>) {
    bots_ops::keep_alive(shared);
    bots_refresh::deliver_later(shared); // the asks to a Bot that wait for its program to be idle (M25-P28c-3)
    decision_tick::tick(shared); // the person's answers to the cards of the sessions (M27-P02)
}

/// The switch "Long conversations go on by themselves". It is read here, where the settings are checked already, so that a change of them does not run the tests of every conversation.
fn goes_on_by_itself(shared: &Shared) -> bool {
    crate::host_settings::goes_on_by_itself(&crate::host_settings::settings_path(&shared.cfg.handoff_dir))
}

#[cfg(test)]
#[path = "ipc/shape_tests.rs"]
mod tests;
