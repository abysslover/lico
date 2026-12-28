"""Protocol v1 schemas, a small validator and the operation inventory.

Transport: one JSON object per line over an owner-only local socket. Every message
carries ``v`` (1). A request carries ``op`` and may carry ``id`` (a client string
of at most 64 characters that the reply echoes). A reply carries ``ok`` (1 or 0).
Events carry ``ev`` and no ``ok``. Unknown fields are rejected in requests and are
a conformance failure in replies. ``ok`` stays an integer so the earlier
prototype clients keep working.
"""

from __future__ import annotations

from .codex_mapping import shows_nothing
from .v1_base import BOOL, COMMON_REPLY_OPTIONAL, INT, MAX_PATH, PROTOCOL, STR, _COMMON_REQ, _OK, _V, _obj
from .v1_bots import BOT_INVENTORY, BOT_REPLIES, BOT_REQUESTS, bot_pin_shape
from .v1_provider import PROVIDER_INVENTORY, PROVIDER_REPLIES, PROVIDER_REQUESTS, PROVIDERS_INSTALLED
MAX_INPUT_TEXT = 64 * 1024     # bytes of one `input`: newline and tab allowed, no other control character
MAX_NAME = 60                  # characters of a session name
MAX_REQUEST = 4 * MAX_INPUT_TEXT     # the text JSON-escaped (up to 3 times its size) and the rest of the line
ERRORS = ("bad_request", "unknown_op", "unknown_session", "stale_generation", "version_unsupported", "too_large",
          "session_exited", "session_disconnected", "unknown_request", "unknown_approval", "unknown_view", "busy",
          "unknown_account", "credential_store_unavailable", "build_changed", "stopping",
          "folder_not_absolute", "folder_missing", "folder_not_directory", "folder_unreadable", "folder_not_answering", "folder_protected", "option_unavailable",
          "no_conversation_yet", "expired", "record_not_found", "record_ambiguous", "record_format", "unknown_record_version", "record_compressed", "record_unreadable", "settings_failed",
          "xvfb_unavailable", "no_display",
          "worktree_needs_folder", "not_git_repo", "invalid_branch", "branch_exists", "worktree_failed", "worktree_dirty",
          "file_missing", "file_not_regular", "file_unreadable", "ssh_unreachable", "remote_python_missing", "remote_timeout", "remote_output_too_large", "remote_failed", "remote_full", "record_held", "unknown_call", "read_only",
          "unknown_bot", "bot_exists", "not_in_folder")

# Every operation of the protocol and where it is implemented. "oracle" operations
# exist in the reference prototype and in every conformance candidate; "host"
# operations are implemented by the owned host only; the others arrive in later
# steps of the phase.
INVENTORY = {
    "hello": {"state": "oracle", "mutates": False},
    "capabilities": {"state": "host", "mutates": False},
    "status": {"state": "oracle", "mutates": False},
    "snapshot": {"state": "oracle", "mutates": False},
    "subscribe": {"state": "oracle", "mutates": True},
    "unsubscribe": {"state": "oracle", "mutates": True},
    "session.create": {"state": "host", "mutates": True},
    "session.list": {"state": "host", "mutates": False},
    "session.resume": {"state": "host", "mutates": True},
    "session.purge": {"state": "host", "mutates": True},
    "input": {"state": "host", "mutates": True},
    "input.status": {"state": "host", "mutates": False},
    "approval.answer": {"state": "host", "mutates": True},
    "approval.text": {"state": "host", "mutates": False},
    "view.attach": {"state": "host", "mutates": True},
    "view.detach": {"state": "host", "mutates": True},
    "resources": {"state": "host", "mutates": False},
    "account.create": {"state": "host", "mutates": True},
    "account.rename": {"state": "host", "mutates": True},
    "account.list": {"state": "host", "mutates": False},
    "account.default": {"state": "host", "mutates": True},
    "session.rebind": {"state": "host", "mutates": True},
    "session.mode": {"state": "host", "mutates": True},
    "session.interrupt": {"state": "host", "mutates": True},
    "session.renew": {"state": "host", "mutates": True},
    "session.choices": {"state": "host", "mutates": False},
    "session.choose": {"state": "host", "mutates": True},
    "session.continue": {"state": "host", "mutates": True},
    **BOT_INVENTORY, **PROVIDER_INVENTORY,
    "account.credential": {"state": "host", "mutates": True},
    "account.affected": {"state": "host", "mutates": False},
    "account.remove": {"state": "host", "mutates": True},
    "history": {"state": "host", "mutates": False},
    "stamps": {"state": "host", "mutates": False},
    "host.stop": {"state": "host", "mutates": True},
    "host.renew": {"state": "host", "mutates": True},    # the host becomes another build of its program and what it runs goes on (M31-P12)
    "session.options": {"state": "host", "mutates": False},
    "session.rename": {"state": "host", "mutates": True},
    "session.place": {"state": "host", "mutates": True},
    "session.archive": {"state": "host", "mutates": True},
    "session.close": {"state": "host", "mutates": True},
    "transfer.send": {"state": "host", "mutates": True},
    "settings.set": {"state": "host", "mutates": True},
    "folder.git": {"state": "host", "mutates": False},
    "folder.list": {"state": "host", "mutates": False},
    "folder.read": {"state": "host", "mutates": False},
    "files.place": {"state": "host", "mutates": True},
    "ssh.hosts": {"state": "host", "mutates": False},
    "ssh.check": {"state": "host", "mutates": False},
    "llm.discover": {"state": "host", "mutates": False},
    "session.search": {"state": "host", "mutates": False},
    "session.chats": {"state": "host", "mutates": False},
    "display.ensure": {"state": "host", "mutates": True},
    "display.status": {"state": "host", "mutates": False},
    "display.stop": {"state": "host", "mutates": True},
    "real_screen.stop": {"state": "host", "mutates": True},
    "call.list": {"state": "host", "mutates": False},
    "call.get": {"state": "host", "mutates": False},
    "call.start": {"state": "host", "mutates": True},
    "call.say": {"state": "host", "mutates": True},
    "call.hangup": {"state": "host", "mutates": True},
    "call.close": {"state": "host", "mutates": True},
}
ORACLE_OPS = tuple(op for op, meta in INVENTORY.items() if meta["state"] == "oracle")

# what an agent and all its descendants hold of their own (RssAnon + RssShmem), their VmRSS, and how many processes that is; kB
MEMORY = {"type": "object", "required": {"private_kb": {"type": INT, "minimum": 0}, "rss_kb": {"type": INT, "minimum": 0}, "processes": {"type": INT, "minimum": 1}},
          "optional": {"max_rss_kb": {"type": INT, "minimum": 0}, "main_rss_kb": {"type": INT, "minimum": 0}}}

TOKENS = _obj({"input": {"type": INT, "minimum": 0}, "output": {"type": INT, "minimum": 0}})
CONTEXT = _obj({"used": {"type": INT, "minimum": 0}, "size": {"type": [INT, "null"], "minimum": 1}}, {"compacts_at": {"type": INT, "minimum": 1}, "compacts_awaited": {"type": BOOL}})   # how full the conversation is: the tokens of its last request, and what the model holds (null: not told)
HELPER = _obj({"name": {"type": STR, "max_length": 48}, "what": {"type": STR, "enum": ["swarm", "sub-agent"]}, "state": {"type": STR, "enum": ["works", "waits", "done"]}, "at": {"type": INT, "minimum": 0}, "text": {"type": STR, "max_length": 200}})   # one helper of an agy conversation (M31-P07z)

BACKGROUND_TASK = _obj({"what": {"type": STR, "max_length": 240}, "kind": {"type": STR, "enum": ["command", "agent", "tool", "task"]}, "since": {"type": INT, "minimum": 0}}, {"ended": {"type": INT, "minimum": 0}})   # what runs beside the turns, and the last ones that ended (M31-P16)

USAGE = {
    "type": "object",
    "required": {"updated_at": {"type": INT, "minimum": 0}},
    "optional": {
        "weekly_remaining_pct": {"type": INT, "minimum": 0, "maximum": 100},
        "weekly_resets_at": {"type": INT, "minimum": 0},
        "short_remaining_pct": {"type": INT, "minimum": 0, "maximum": 100},
        "short_resets_at": {"type": INT, "minimum": 0},
    },
}
USAGE_OR_NULL = {**USAGE, "type": ["object", "null"]}
LIMIT = _obj({"provider": {"type": STR, "enum": ["claude", "codex", "agy"]}, "usage": USAGE_OR_NULL}, {"account": {"type": STR}, "label": {"type": STR, "max_length": 200}})   # the last line of the window (M31-P16)


MAX_DIR_NAV = 48

DIR_HISTORY_ITEM = _obj(
    {
        "cwd": {"type": STR, "max_length": MAX_PATH, "no_control": True, "no_hidden": True},
        "global": {"type": BOOL},
        "page": {"type": INT, "minimum": 0, "maximum": 10000},
    },
    {
        "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"},
    },
)

DIR_BOOKMARK_ITEM = _obj(
    {
        "cwd": {"type": STR, "max_length": MAX_PATH, "no_control": True, "no_hidden": True},
        "global": {"type": BOOL},
        "page": {"type": INT, "minimum": 0, "maximum": 10000},
        "label": {"type": STR, "min_length": 1, "max_length": 80, "no_control": True, "no_hidden": True, "no_blank": True},
    },
    {
        "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"},
    },
)

SETTINGS_BODY = _obj(
    {"clipboard_write": {"type": BOOL}, "notifications": {"type": BOOL}, "group_by": {"type": STR, "enum": ["account", "workspace"]}, "font_px": {"type": INT, "minimum": 12, "maximum": 20}},
    {
        "last_cwd": {"type": STR, "min_length": 1, "max_length": MAX_PATH, "no_control": True, "no_hidden": True},
        "last_view": {"type": STR, "enum": ["start", "files", "session"]},
        "last_session": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"},
        "show_hidden": {"type": BOOL},
        "fold_answers": {"type": BOOL},    # whether the transcript begins an agent answer and a peer text folded (M25-P09, default false since M29-P10): off by default, the host says it only when it is on
        "call_tab": {"type": BOOL},    # false: the person hid the Call tab (M33-P15); shown by default, the host says it only when it is not
        "claude_chrome": {"type": BOOL},    # true: sessions of Claude are connected to the Chrome of the person (M33-P16); off by default, the host says it only when it is on
        "goes_on": {"type": BOOL},    # false: a long conversation is left to the compaction of its program (M33-P17); on by default, the host says it only when it is not
        "agent_panes": {"type": BOOL},    # whether an agent is offered the `pane` tool (M24-P05b): on by default, the host always says; false while paused (M24-P07) too
        "agent_talk": {"type": BOOL},    # false: a send to and a read of another session ask the person (M31-P07j); allowed by default, the host says it only when it is not
        "agent_panes_paused": {"type": INT, "minimum": 1, "maximum": 300},    # only while the person has paused it (the stop key, M24-P07): the seconds left
        "language": {"type": STR, "enum": ["ko"]},    # the language of the window's words (M33-P06): English by default, the host says it only when it is another
        "native_claude": {"type": STR, "enum": ["on", "off"]},
        "native_codex": {"type": STR, "enum": ["on", "off"]},
        "dir_history": {"type": "array", "max_items": MAX_DIR_NAV, "items": DIR_HISTORY_ITEM},
        "dir_history_idx": {"type": INT, "minimum": 0, "maximum": MAX_DIR_NAV - 1},
        "dir_bookmarks": {"type": "array", "max_items": MAX_DIR_NAV, "items": DIR_BOOKMARK_ITEM},
    },
)

SNAPSHOT_BODY = {
    "type": "object",
    "required": {"session": {"type": STR}, "generation": {"type": INT, "minimum": 1}, "seq": {"type": INT, "minimum": -1},
                 "lines": {"type": "array", "items": {"type": "array", "length": 2}}},
    "optional": {"text": {"type": BOOL}},
}

CALL_ENTRY_BODY = _obj({
    "seq": {"type": INT, "minimum": 1},
    "ts": {"type": INT, "minimum": 0},
    "hhmm": {"type": STR, "min_length": 5, "max_length": 5},
    "speaker": {"type": STR, "min_length": 1, "max_length": 64},
    "speaker_label": {"type": STR, "min_length": 1, "max_length": MAX_NAME},
    "provider": {"type": STR, "enum": ["codex", "claude", "owner", "host", "synthetic"]},
    "kind": {"type": STR, "min_length": 1, "max_length": 24},
    "round": {"type": INT, "minimum": 0},
    "text": {"type": STR, "max_bytes": MAX_INPUT_TEXT},
})

CALL_SUMMARY_BODY = _obj({
    "call_id": {"type": STR, "min_length": 5, "max_length": 64, "charset": "id"},
    "title": {"type": STR, "min_length": 1, "max_length": 140},
    "session_a": {"type": STR, "max_length": 64},
    "label_a": {"type": STR, "max_length": MAX_NAME},
    "provider_a": {"type": STR, "enum": ["codex", "claude", "owner", "host", "synthetic"]},
    "session_b": {"type": STR, "max_length": 64},
    "label_b": {"type": STR, "max_length": MAX_NAME},
    "provider_b": {"type": STR, "enum": ["codex", "claude", "owner", "host", "synthetic"]},
    "status": {"type": STR, "enum": ["active", "idle", "paused", "closed"]},
    "active": {"type": BOOL},
    "paused": {"type": BOOL},
    "round": {"type": INT, "minimum": 0},
    "owner_authorized": {"type": BOOL},
    "entry_count": {"type": INT, "minimum": 0},
    "updated_at": {"type": INT, "minimum": 0},
    "last_preview": {"type": STR, "max_length": 180},
})

CALL_DETAIL_BODY = _obj({
    **CALL_SUMMARY_BODY["required"],
    "entries": {"type": "array", "items": CALL_ENTRY_BODY},
})

_CHOICE_MODEL = _obj({"id": {"type": STR, "min_length": 1, "max_length": 60, "charset": "model"}, "name": {"type": STR, "max_length": 60},
                     "efforts": {"type": "array", "max_items": 8, "items": {"type": STR, "min_length": 1, "max_length": 16, "charset": "lower"}}})
# the two roles of agy's Orchestrator (M31-P07), in the reply of an agy session only: what the settings of the session's home name now (null: the role's own default; the program
# itself writes a label there, so the text is one to show, not an id) and what a role may be set to (ids of the program, `<model>-<level>`)
_ROLE_NOW = {"type": [STR, "null"], "max_length": 60}
_CHOICE_ROLES = _obj({"planner": _ROLE_NOW, "executor": _ROLE_NOW, "values": {"type": "array", "max_items": 520, "items": {"type": STR, "min_length": 1, "max_length": 60, "charset": "model"}}})
# what was chosen while a turn runs and is used when it ends (M33-P05), by the names of the request; not there when nothing waits
_CHOSEN_NEXT = _obj({}, {"model": {"type": STR, "min_length": 1, "max_length": 60, "charset": "model"}, "effort": {"type": STR, "min_length": 1, "max_length": 16, "charset": "lower"}, "ultracode": {"type": BOOL},
                         "planner": {"type": STR, "min_length": 1, "max_length": 60, "charset": "model"}, "executor": {"type": STR, "min_length": 1, "max_length": 60, "charset": "model"}})
# what a session runs on and what its program offers (`session.choices`), and the same after a switch (`session.choose`)
_CHOICES_REPLY = _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}, "provider": {"type": STR, "enum": ["claude", "codex", "agy", "local"]},
                       "ready": {"type": BOOL}, "source": {"type": STR, "enum": ["program", "asked", "help", "none"]}, "busy": {"type": BOOL}, "model": {"type": [STR, "null"], "max_length": 60}, "effort": {"type": [STR, "null"], "max_length": 16},
                       "models": {"type": "array", "max_items": 64, "items": _CHOICE_MODEL},
                       "efforts": {"type": "array", "max_items": 8, "items": {"type": STR, "min_length": 1, "max_length": 16, "charset": "lower"}}},
                      {**COMMON_REPLY_OPTIONAL, "chosen_next": _CHOSEN_NEXT, "roles": _CHOICE_ROLES, "ultracode": {"type": BOOL},   # Claude's orchestration, on or off; not there: the program does not offer it
                       "commands": {"type": "array", "max_items": 200, "items": _obj({"insert": {"type": STR, "max_length": 80}, "about": {"type": STR, "max_length": 120}, "hint": {"type": STR, "max_length": 40}})}})

REPLIES = {
    "hello": _obj({"v": _V, "ok": _OK, "protocol": {"type": INT, "enum": [PROTOCOL]}, "host": {"type": STR},
                   "max_request": {"type": INT}, "retain": {"type": INT, "minimum": 1},
                   "ops": {"type": "array", "items": {"type": STR}}}, COMMON_REPLY_OPTIONAL),
    "capabilities": _obj({
        "v": _V,
        "ok": _OK,
        "protocol": {"type": INT, "enum": [PROTOCOL]},
        "version": {"type": STR, "min_length": 1},
        "commit": {"type": STR, "min_length": 1},
        "build": {"type": STR, "min_length": 1},
        "ops": {"type": "array", "items": {"type": STR}},
        "socket_only_ops": {"type": "array", "items": {"type": STR}},
        "http_routes": {"type": "array", "items": {"type": STR}},
        "mcp_tools": {"type": "array", "items": {"type": STR}},
        "limits": _obj({
            "max_request": {"type": INT, "minimum": 1},
            "max_input_text": {"type": INT, "minimum": 1},
            "max_sessions": {"type": INT, "minimum": 1},
            "retain": {"type": INT, "minimum": 1},
            "font_px_min": {"type": INT, "minimum": 1},
            "font_px_max": {"type": INT, "minimum": 1},
        }),
    }, COMMON_REPLY_OPTIONAL),
    "status": _obj({"v": _V, "ok": _OK, "pid": {"type": INT}, "sessions": {"type": "array", "items": {
        "type": "object",
        "required": {"session": {"type": STR}, "generation": {"type": INT, "minimum": 1}, "seq": {"type": INT, "minimum": -1},
                     "producing": {"type": BOOL}, "subscribers": {"type": INT, "minimum": 0},
                     "bytes_total": {"type": INT, "minimum": 0}},
        "optional": {"oldest": {"type": INT, "minimum": 0}, "state": {"type": STR, "enum": ["running", "exited", "disconnected"]},
                     "account": {"type": STR}, "ssh_host": {"type": STR, "min_length": 1, "max_length": 128, "charset": "model"},
                     "local_endpoint": {"type": STR, "max_length": 64},
                     "pane_host": {"type": STR, "enum": ["auto", "local", "ssh"]},
                     "local_vision": {"type": BOOL},
                     "local_thinking": {"type": BOOL},
                     "local_response_format": {"type": STR, "enum": ["text", "json_object"]},
                     "provider": {"type": STR, "enum": ["codex", "claude", "agy", "local"]}, "model": {"type": STR, "max_length": 60}, "mode": {"type": STR, "enum": ["auto", "default"]}, "activity": {"type": STR, "enum": ["working", "idle"]}, "account_issue": {"type": STR}, "state_at": {"type": INT, "minimum": 0}, "busy_since": {"type": INT, "minimum": 0}, "background": {"type": INT, "minimum": 1}, "background_tasks": {"type": "array", "items": BACKGROUND_TASK}, "waiting": {"type": BOOL}, "helpers": {"type": "array", "items": HELPER}, "compaction": {"type": STR, "enum": ["waits", "runs"]}, "chosen_next": _CHOSEN_NEXT, "last_event_at": {"type": INT, "minimum": 0}, "stalled": {"type": BOOL}, "credential_generation": {"type": INT, "minimum": 1},
                     "scratch": {"type": BOOL}, "cwd": {"type": STR, "max_length": MAX_PATH}, "workspace": {"type": STR, "max_length": 4096 + 130}, "name": {"type": STR, "max_length": MAX_NAME},
                     "auto_title": {"type": STR, "max_length": MAX_NAME}, "last_active_at": {"type": INT, "minimum": 0}, "tab_closed": {"type": BOOL}, "closed_by": {"type": STR, "max_length": 10}, "bot": {"type": STR, "min_length": 12, "max_length": 12}, "bot_pinned_at": {"type": INT, "minimum": 0}, "bot_dir_missing": {"type": BOOL}, "native": {"type": STR, "max_length": 200},
                     "account_usage": USAGE, "tokens": TOKENS, "context": CONTEXT,
                     "finished_seq": {"type": INT, "minimum": -1},
                     "worktree": _obj({"repo": {"type": STR, "max_length": MAX_PATH}, "branch": {"type": STR, "max_length": 80}, "exists": {"type": BOOL}}),
                     "archived": {"type": BOOL},   # the person put the conversation away: the session is read-only (M31-P07o)
                     "goal": _obj({"state": {"type": STR, "enum": ["active", "paused", "blocked", "usage", "budget"]}, "objective": {"type": STR, "max_length": 200}}),   # of a Codex conversation, while it is not reached (M31-P13)
                     "held_by": _obj({"name": {"type": STR, "max_length": 32}, "pid": {"type": INT, "minimum": 1}}),   # another process drives the conversation of this session: the session is read-only (M25-P30)
                     "memory": MEMORY,   # of a running session, from the second status call on
                     "virtual_display": {"type": STR, "max_length": 16},
                     "chosen_model": {"type": STR, "max_length": 60}, "chosen_effort": {"type": STR, "max_length": 16}, "effort": {"type": STR, "max_length": 16},
                     "approvals": {"type": "array", "items": {"type": "object", "required": {
                         "approval_id": {"type": INT, "minimum": 1}, "prompt": {"type": STR, "max_length": 200}},
                         "optional": {"tool": {"type": STR, "enum": ["send", "create", "history", "capture", "clipboard_read", "clipboard_write", "computer"]}}}},    # a question the host asks for an agent's request; the program's own has none
                     "allowed": {"type": "array", "items": {"type": "object", "required": {"tool": {"type": STR, "enum": ["send", "history"]}, "to": {"type": STR, "max_length": 64}}}}}}}},    # what the person said yes to for as long as the session lives
                  {**COMMON_REPLY_OPTIONAL, "build": {"type": STR, "max_length": 32}, "renews": {"type": INT, "enum": [1]}, "logins_running": {"type": INT, "minimum": 0}, "host_memory": MEMORY, "machine_memory": {"type": "object", "required": {"available_kb": {"type": INT, "minimum": 0}, "total_kb": {"type": INT, "minimum": 1}}}, "context_limits": {"type": "object", "required": {"warn": {"type": INT, "minimum": 1}, "limit": {"type": INT, "minimum": 2}}}, "memory_limits": {"type": "object", "required": {"warn_mb": {"type": INT, "minimum": 1}, "limit_mb": {"type": INT, "minimum": 2}}, "optional": {"stall_s": {"type": INT, "minimum": 0}}},
                   "calls": {"type": "array", "items": CALL_SUMMARY_BODY},
                   "settings": SETTINGS_BODY, "limits": {"type": "array", "items": LIMIT},
                   "opened": _obj({"session": {"type": STR, "max_length": 64}, "at": {"type": INT, "minimum": 0}}, {"view": {"type": STR, "max_length": 64}}),   # the session of the last system notice the person clicked (M31-P07x)
                   "real_screen": {"type": "array", "items": _obj({"session": {"type": STR}, "name": {"type": STR, "max_length": MAX_NAME}, "seconds_left": {"type": INT, "minimum": 1}})},
                   "decisions": {"type": "array", "items": _obj({"dir": {"type": STR, "max_length": MAX_PATH}, "card": {"type": INT, "minimum": 1}, "title": {"type": STR, "max_length": 800}, "asker": {"type": STR, "max_length": 64}})},    # the open cards of every project: the window brings them up (M31-P07m)
                   "pane_cues": {"type": "array", "items": _obj({"tab": {"type": STR, "max_length": 16}, "by": {"type": STR, "max_length": MAX_NAME}, "did": {"type": STR, "max_length": 32}, "ms": {"type": INT, "minimum": 0}})}, "providers_installed": PROVIDERS_INSTALLED}),
    "session.create": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}},
                           {**COMMON_REPLY_OPTIONAL, "resumed": {"type": BOOL}, "already_open": {"type": BOOL}, "name_kept": {"type": BOOL}, "note": {"type": STR, "max_length": 400},
                            "others": {"type": "object", "required": {"total": {"type": INT, "minimum": 0}, "by_account": {"type": "array", "items": {"type": "object",
         "required": {"account": {"type": [STR, "null"]}, "label": {"type": STR, "max_length": 200}, "chats": {"type": INT, "minimum": 0}}, "optional": {}}}}, "optional": {}},
                            "resumed_chat": _obj({"provider_session": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"},
                                                  "title": {"type": STR, "min_length": 1, "max_length": MAX_NAME},
                                                  "turns": {"type": [INT, "null"], "minimum": 0},
                                                  "updated_at": {"type": INT, "minimum": 0}})}),
    "session.rename": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "name": {"type": [STR, "null"], "max_length": MAX_NAME}}, COMMON_REPLY_OPTIONAL),
    "session.place": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "place": {"type": INT, "minimum": 0}}, COMMON_REPLY_OPTIONAL),
    "session.archive": _obj({"v": _V, "ok": _OK, "provider": {"type": STR}, "provider_session": {"type": STR}, "archived": {"type": BOOL}}, COMMON_REPLY_OPTIONAL),
    "session.options": _obj({"v": _V, "ok": _OK, "models": {"type": "array", "items": {"type": STR}}, "efforts": {"type": "array", "items": {"type": STR}},
                             "issue": {"type": [STR, "null"]}, "recent": {"type": "array", "items": {"type": STR, "max_length": MAX_PATH}}},
                            {**COMMON_REPLY_OPTIONAL, "codex": _obj({"models": {"type": "array", "items": {"type": STR}}, "efforts": {"type": "array", "items": {"type": STR}}}), "last": {"type": "object", "required": {}, "optional": {   # how the last session was started; an older host has none
                                "kind": {"type": STR, "enum": ["codex", "claude"]}, "account": {"type": STR, "max_length": 64},
                                "mode": {"type": STR, "enum": ["auto", "default"]}, "cwd": {"type": STR, "max_length": MAX_PATH},
                                "model": {"type": STR, "max_length": 60}, "effort": {"type": STR, "max_length": 16}}}}),
    "input": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "request_id": {"type": STR},
                   "state": {"type": STR, "enum": ["accepted", "submitted", "observed", "failed"]}, "duplicate": {"type": BOOL}},
                  COMMON_REPLY_OPTIONAL),
    "input.status": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "request_id": {"type": STR},
                          "state": {"type": STR, "enum": ["accepted", "submitted", "observed", "failed"]}}, COMMON_REPLY_OPTIONAL),
    "approval.answer": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "approval_id": {"type": INT, "minimum": 1},
                             "state": {"type": STR, "enum": ["answered"]}},
                            {**COMMON_REPLY_OPTIONAL, "outcome": {"type": STR, "enum": ["done", "declined", "not_done"]},   # only of an agent's request: what the answer led to
                             "reason": {"type": STR, "max_length": 64}}),                                                    # why it was not done: the name of the refusal
    "approval.text": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "approval_id": {"type": INT, "minimum": 1}, "text": {"type": STR, "max_length": 16384},
                           "offset": {"type": INT, "minimum": 0}, "next": {"type": [INT, "null"], "minimum": 1}, "total": {"type": INT, "minimum": 0}}, COMMON_REPLY_OPTIONAL),
    "view.attach": _obj({"v": _V, "ok": _OK, "view": {"type": STR}, "session": {"type": STR},
                         "generation": {"type": INT, "minimum": 1}, "gap": {"type": BOOL}, "from": {"type": INT, "minimum": 0},
                         "snapshot": SNAPSHOT_BODY}, {**COMMON_REPLY_OPTIONAL, "missed": {"type": [INT, "null"]}}),
    "view.detach": _obj({"v": _V, "ok": _OK, "view": {"type": STR}, "session": {"type": STR},
                         "seq": {"type": INT, "minimum": -1}}, COMMON_REPLY_OPTIONAL),
    "resources": _obj({"v": _V, "ok": _OK, "pid": {"type": INT}, "uptime_s": {"type": INT, "minimum": 0},
                       "rss_kb": {"type": INT, "minimum": 0}, "pss_kb": {"type": INT, "minimum": 0},
                       "threads": {"type": INT, "minimum": 1}, "sessions": {"type": INT, "minimum": 0},
                       "running_sessions": {"type": INT, "minimum": 0}, "subscribers": {"type": INT, "minimum": 0},
                       "views": {"type": INT, "minimum": 0}, "log_bytes": {"type": INT, "minimum": 0},
                       "agents": {"type": "array", "items": {"type": "object", "required": {
                           "session": {"type": STR}, "pid": {"type": INT}, "rss_kb": {"type": INT, "minimum": 0}},
                           "optional": {}}}}, COMMON_REPLY_OPTIONAL),
    "session.list": _obj({"v": _V, "ok": _OK, "sessions": {"type": "array", "items": {
        "type": "object",
        "required": {"session": {"type": STR}, "generation": {"type": INT, "minimum": 1},
                     "state": {"type": STR, "enum": ["running", "exited", "disconnected"]}, "seq": {"type": INT, "minimum": -1}},
        "optional": {}}}}, COMMON_REPLY_OPTIONAL),
    "session.resume": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}},
                           COMMON_REPLY_OPTIONAL),
    "session.purge": _obj({"v": _V, "ok": _OK, "session": {"type": STR}},
                          {**COMMON_REPLY_OPTIONAL, "kept_there": {"type": "object", "required": {   # the session is deleted here and its record stays on its computer, which could not be asked
                              "ssh_host": {"type": STR, "min_length": 1, "max_length": 128, "charset": "model"}, "error": {"type": STR, "max_length": 64}}}}),
    "session.close": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}}, COMMON_REPLY_OPTIONAL),
    "session.rebind": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}},
                           COMMON_REPLY_OPTIONAL),
    "session.renew": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}, "path": {"type": STR}, "kind": {"type": STR}}, {**COMMON_REPLY_OPTIONAL, "name": {"type": STR}}),    # the session goes on in an empty context (M31-P07v); `path`: the whole record
    "session.interrupt": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}, "state": {"type": STR, "enum": ["stopping", "idle"]}}, COMMON_REPLY_OPTIONAL),
    "session.mode": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1},
                          "mode": {"type": STR, "enum": ["auto", "default"]}},
                         COMMON_REPLY_OPTIONAL),
    "session.choices": _CHOICES_REPLY,
    "session.choose": _CHOICES_REPLY,
    # a conversation goes on in a new session of another program from Lico's own record (M25-P19): the new session's number and generation, the file the host made for it (`path`), how many records are in it
    # and how many older ones were left out, `pending` (the verdict is a line of the new session's own record, `[continued yes]` or `[continued no]`, written when its first answer is seen) and whether it was sent again
    "session.continue": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}, "from": {"type": STR}, "kind": {"type": STR, "enum": ["claude", "codex", "agy"]},
                              "path": {"type": STR}, "records": {"type": INT, "minimum": 1}, "left_out": {"type": INT, "minimum": 0}, "pending": {"type": BOOL}, "again": {"type": BOOL}},
                             {**COMMON_REPLY_OPTIONAL, "outside": {"type": BOOL}}),
    **BOT_REPLIES, **PROVIDER_REPLIES,
    "transfer.send": _obj({"v": _V, "ok": _OK, "to": {"type": STR}, "request_id": {"type": STR}, "kind": {"type": STR, "enum": ["text", "lines", "conversation"]},
                           "delivery": {"type": STR, "enum": ["inline", "file"]}, "size": {"type": INT, "minimum": 1},
                           "receiver": {"type": STR, "enum": ["idle", "busy", "waiting_for_approval"]}, "hops": {"type": INT, "minimum": 0}},
                          COMMON_REPLY_OPTIONAL),
    "account.create": _obj({"v": _V, "ok": _OK, "account": {"type": STR}, "provider": {"type": STR, "enum": ["codex", "claude", "agy"]},
                            "label": {"type": STR, "max_length": 40}},
                           {**COMMON_REPLY_OPTIONAL, "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"}}),
    "account.rename": _obj({"v": _V, "ok": _OK, "account": {"type": STR}, "provider": {"type": STR, "enum": ["codex", "claude", "agy"]},
                            "label": {"type": STR, "max_length": 40}},
                           {**COMMON_REPLY_OPTIONAL, "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"}}),
    "account.list": _obj({"v": _V, "ok": _OK, "accounts": {"type": "array", "items": {
        "type": "object",
        "required": {"account": {"type": STR}, "provider": {"type": STR, "enum": ["codex", "claude", "agy"]},
                     "label": {"type": STR, "max_length": 40}, "default": {"type": BOOL},
                     "credential_generation": {"type": INT, "minimum": 1}, "has_credential": {"type": BOOL},
                     "usage": USAGE_OR_NULL, "signed_in": {"type": [BOOL, "null"]}},
        "optional": {"ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"},
                     "issue": {"type": STR}, "issue_sessions": {"type": "array", "items": {"type": STR}}}}},
        "native": {"type": "array", "items": {
            "type": "object",
            "required": {"account": {"type": STR, "enum": ["native-claude", "native-codex"]}, "provider": {"type": STR, "enum": ["codex", "claude"]},
                         "label": {"type": STR, "max_length": 200}, "state": {"type": STR, "enum": ["on", "off", "ask"]},
                         "chosen": {"type": [STR, "null"], "enum": ["on", "off", None]}, "chats": {"type": [INT, "null"], "minimum": 0}},
            "optional": {}}}}, COMMON_REPLY_OPTIONAL),
    "account.affected": _obj({"v": _V, "ok": _OK, "account": {"type": STR}, "sessions": {"type": "array", "items": {
        "type": "object", "required": {"session": {"type": STR}, "state": {"type": STR, "enum": ["running", "exited", "disconnected"]}},
        "optional": {}}}}, COMMON_REPLY_OPTIONAL),
    "account.remove": _obj({"v": _V, "ok": _OK, "account": {"type": STR}, "metadata_removed": {"type": BOOL},
                            "credential": {"type": STR, "enum": ["removed", "none"]}, "remote_revocation": {"type": STR, "enum": ["not_performed"]},
                            "home": {"type": STR, "enum": ["kept", "removed", "none"]}, "affected": {"type": "array", "items": {"type": STR}}},
                           COMMON_REPLY_OPTIONAL),
    "account.default": _obj({"v": _V, "ok": _OK, "account": {"type": STR}}, COMMON_REPLY_OPTIONAL),
    "history": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "lines": {"type": "array", "items": {"type": "array", "length": 2}},
                     "oldest": {"type": INT, "minimum": 0}}, {"before": {"type": INT}, **COMMON_REPLY_OPTIONAL}),
    "stamps": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "stamps": {"type": "array", "max_items": 2048, "items": {"type": "array", "length": 2}},   # [first sequence, unix seconds] of a run
                    "approx": {"type": "array", "max_items": 2048, "items": {"type": "array", "length": 2}},   # M25-P10: runs estimated from the log files' times, below exact_from
                    "exact_from": {"type": [INT, "null"], "minimum": 0},                                       # the first recorded run's sequence, null when none was recorded
                    "from": {"type": INT, "minimum": 0}, "until": {"type": INT, "minimum": 0}}, COMMON_REPLY_OPTIONAL),
    "account.credential": _obj({"v": _V, "ok": _OK, "account": {"type": STR}}, COMMON_REPLY_OPTIONAL),
    "snapshot": _obj({"v": _V, "ok": _OK, **SNAPSHOT_BODY["required"]}, COMMON_REPLY_OPTIONAL),
    "subscribe": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "generation": {"type": INT, "minimum": 1},
                       "gap": {"type": BOOL}, "from": {"type": INT, "minimum": 0}},
                      {**COMMON_REPLY_OPTIONAL, "snapshot": SNAPSHOT_BODY, "missed": {"type": [INT, "null"]}}),
    "unsubscribe": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "seq": {"type": INT, "minimum": -1}},
                        COMMON_REPLY_OPTIONAL),
    "settings.set": _obj({"v": _V, "ok": _OK, "settings": SETTINGS_BODY},
                         COMMON_REPLY_OPTIONAL),
    "folder.git": _obj({"v": _V, "ok": _OK, "is_git": {"type": BOOL}, "repo": {"type": [STR, "null"], "max_length": MAX_PATH}},
                       {**COMMON_REPLY_OPTIONAL, "reason": {"type": STR, "max_length": 32}, "project": {"type": STR, "min_length": 1, "max_length": 60},
                        "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"}}),
    "folder.list": _obj({"v": _V, "ok": _OK, "cwd": {"type": STR, "max_length": MAX_PATH}, "parent": {"type": [STR, "null"], "max_length": MAX_PATH},
                         "entries": {"type": "array", "items": _obj({"name": {"type": STR, "min_length": 1, "max_length": 255},
                                                                     "kind": {"type": STR, "enum": ["dir", "file", "link"]},
                                                                     "size": {"type": INT, "minimum": 0}, "is_html": {"type": BOOL},
                                                                     "external": {"type": BOOL}}, {"modified": {"type": INT, "minimum": 0}})},
                         "truncated": {"type": BOOL}, "show_hidden": {"type": BOOL}},
                        {**COMMON_REPLY_OPTIONAL, "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"}, "workspace": {"type": STR, "max_length": 4096 + 130}}),
    "files.place": _obj({"v": _V, "ok": _OK, "paths": {"type": "array", "items": {"type": STR, "max_length": MAX_PATH}}}, {**COMMON_REPLY_OPTIONAL, "ssh_host": {"type": STR, "min_length": 1, "max_length": 128, "charset": "model"}}),
    "folder.read": _obj({"v": _V, "ok": _OK, "path": {"type": STR, "max_length": MAX_PATH}, "cwd": {"type": STR, "max_length": MAX_PATH},
                         "name": {"type": STR, "min_length": 1, "max_length": 255}, "size": {"type": INT, "minimum": 0},
                         "binary": {"type": BOOL}, "truncated": {"type": BOOL}, "text": {"type": STR, "max_bytes": MAX_INPUT_TEXT}},
                        {**COMMON_REPLY_OPTIONAL, "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"}}),
    "ssh.hosts": _obj({"v": _V, "ok": _OK, "hosts": {"type": "array", "items": _obj({
        "host": {"type": STR, "min_length": 1, "max_length": 128, "charset": "model"},
        "hostname": {"type": [STR, "null"], "max_length": 255},
        "user": {"type": [STR, "null"], "max_length": 128},
        "port": {"type": [INT, "null"], "minimum": 1, "maximum": 65535},
    })}}, COMMON_REPLY_OPTIONAL),
    "llm.discover": _obj({"v": _V, "ok": _OK, "host": {"type": [STR, "null"], "max_length": 128}, "os": {"type": STR, "max_length": 32},
                          "scope": {"type": STR, "enum": ["same_user", "all_users"]}, "supported": {"type": BOOL}, "source": {"type": STR, "enum": ["proc", "remote_script"]},
                          "listening": {"type": INT, "minimum": 0}, "probed": {"type": INT, "minimum": 0}, "skipped": {"type": INT, "minimum": 0},
                          "elapsed_ms": {"type": INT, "minimum": 0}, "endpoints": {"type": "array", "items": {"type": "object", "required": {
        "port": {"type": INT, "minimum": 1, "maximum": 65535}, "bind": {"type": STR, "enum": ["loopback", "all", "address"]}, "address": {"type": STR, "max_length": 64},
        "kind": {"type": STR, "enum": ["openai", "ollama", "http-other", "not-http", "unknown"]},
        "apis": {"type": "array", "items": {"type": STR, "enum": ["openai", "ollama"]}},
        "auth": {"type": STR, "enum": ["none_needed", "key_needed", "unknown"]},
        "models": {"type": "array", "items": {"type": STR, "max_length": 120}}, "models_total": {"type": INT, "minimum": 0}, "models_truncated": {"type": BOOL},
        "process": {"type": [STR, "null"], "max_length": 32}, "probe_ms": {"type": INT, "minimum": 0}, "detail": {"type": [STR, "null"], "max_length": 32}}, "optional": {}}}},
                         {**COMMON_REPLY_OPTIONAL, "reason": {"type": STR, "max_length": 64}}),
    "ssh.check": _obj({"v": _V, "ok": _OK, "host": {"type": STR, "min_length": 1, "max_length": 128, "charset": "model"},
                       "reachable": {"type": BOOL}, "providers": {"type": "array", "items": {"type": STR, "enum": ["codex", "claude"]}},
                       "home": {"type": [STR, "null"], "max_length": MAX_PATH},
                       "error": {"type": [STR, "null"], "max_length": 240}}, COMMON_REPLY_OPTIONAL),
    "session.search": _obj({"v": _V, "ok": _OK, "query": {"type": STR, "max_length": 256}, "scope": {"type": STR, "enum": ["session", "all"]},
                            "matches": {"type": "array", "items": _obj({"session": {"type": STR}, "name": {"type": STR, "max_length": MAX_NAME},
                                                                        "seq": {"type": INT, "minimum": 0}, "text": {"type": STR, "max_length": 240}})},
                            "total": {"type": INT, "minimum": 0}, "truncated": {"type": BOOL}},
                           COMMON_REPLY_OPTIONAL),
    "session.chats": _obj({
        "v": _V,
        "ok": _OK,
        "scope": {"type": STR, "enum": ["folder", "global", "all"]},
        "cwd": {"type": [STR, "null"], "max_length": MAX_PATH},
        "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"},
        "total": {"type": INT, "minimum": 0},
        "offset": {"type": INT, "minimum": 0},
        "limit": {"type": INT, "minimum": 1, "maximum": 100},
        "has_more": {"type": BOOL},
        "items": {"type": "array", "items": _obj({
            "provider": {"type": STR, "enum": ["codex", "claude", "browser", "agy", "local"]},
            "provider_session": {"type": STR, "min_length": 1, "max_length": 2048},
            "account": {"type": [STR, "null"], "max_length": 64},
            "account_label": {"type": [STR, "null"], "max_length": 40},
            "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"},
            "cwd": {"type": [STR, "null"], "max_length": MAX_PATH},
            "global": {"type": BOOL},
            "title": {"type": STR, "min_length": 1, "max_length": MAX_NAME},
            "updated_at": {"type": INT, "minimum": 0},
            "open_session": {"type": [STR, "null"], "max_length": 64},
            "open_state": {"type": [STR, "null"], "enum": ["running", "disconnected", "exited", None]},
            "turns": {"type": [INT, "null"], "minimum": 0},
            "running_elsewhere": {"type": BOOL},
            "live_reason": {"type": [STR, "null"], "enum": ["recent_write", "process_has_session", "process_in_folder", None]},
        }, {"subagents": {"type": INT, "minimum": 0}, "deleted": {"type": BOOL}, "archived": {"type": BOOL}})},   # M25-P27: how many sub-agents the conversation had (every provider, 0 where none or not told); a card of sub-agents whose parent's record is gone
    }, {**COMMON_REPLY_OPTIONAL, "truncated": {"type": BOOL}, "others": {"type": "object", "required": {"total": {"type": INT, "minimum": 0}, "by_account": {"type": "array", "items": {"type": "object",
         "required": {"account": {"type": [STR, "null"]}, "label": {"type": STR, "max_length": 200}, "chats": {"type": INT, "minimum": 0}}, "optional": {}}}}, "optional": {}}}),
    "display.ensure": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "display": {"type": STR, "max_length": 16}, "geometry": {"type": STR, "max_length": 32}},
                           COMMON_REPLY_OPTIONAL),
    "display.status": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "running": {"type": BOOL}, "display": {"type": [STR, "null"], "max_length": 16}},
                           {**COMMON_REPLY_OPTIONAL, "geometry": {"type": STR, "max_length": 32}, "memory": MEMORY}),
    "display.stop": _obj({"v": _V, "ok": _OK, "session": {"type": STR}, "stopped": {"type": BOOL}}, COMMON_REPLY_OPTIONAL),
    "real_screen.stop": _obj({"v": _V, "ok": _OK, "stopped": {"type": INT, "minimum": 0}}, COMMON_REPLY_OPTIONAL),
    "call.list": _obj({"v": _V, "ok": _OK, "calls": {"type": "array", "items": CALL_SUMMARY_BODY}}, COMMON_REPLY_OPTIONAL),
    "call.get": _obj({"v": _V, "ok": _OK, "call": CALL_DETAIL_BODY}, COMMON_REPLY_OPTIONAL),
    "call.start": _obj({"v": _V, "ok": _OK, "call": CALL_DETAIL_BODY}, COMMON_REPLY_OPTIONAL),
    "call.say": _obj({"v": _V, "ok": _OK, "call": CALL_DETAIL_BODY, "dispatched": {"type": "array", "items": {"type": STR, "max_length": 64}}}, COMMON_REPLY_OPTIONAL),
    "call.hangup": _obj({"v": _V, "ok": _OK, "call": CALL_SUMMARY_BODY}, COMMON_REPLY_OPTIONAL),
    "call.close": _obj({"v": _V, "ok": _OK, "call_id": {"type": STR, "max_length": 64}, "closed": {"type": BOOL}}, COMMON_REPLY_OPTIONAL),
}
ERROR_REPLY = _obj({"v": _V, "ok": {"type": INT, "enum": [0]}, "error": {"type": STR, "enum": list(ERRORS)}},
                   COMMON_REPLY_OPTIONAL)
EVENTS = {
    "rec": _obj({"v": _V, "ev": {"type": STR, "enum": ["rec"]}, "session": {"type": STR},
                 "generation": {"type": INT, "minimum": 1}, "seq": {"type": INT, "minimum": 0}, "data": {"type": STR}},
                {"text": {"type": STR}}),
    "overflow": _obj({"v": _V, "ev": {"type": STR, "enum": ["overflow"]}, "session": {"type": STR}}),
    "input": _obj({"v": _V, "ev": {"type": STR, "enum": ["input"]}, "session": {"type": STR},
                   "request_id": {"type": STR}, "state": {"type": STR, "enum": ["submitted", "observed", "failed"]}}),
    "approval": _obj({"v": _V, "ev": {"type": STR, "enum": ["approval"]}, "session": {"type": STR},
                      "approval_id": {"type": INT, "minimum": 1}, "prompt": {"type": STR, "max_length": 200}}, {"tool": {"type": STR, "enum": ["send", "create", "history", "capture", "clipboard_read", "clipboard_write", "computer"]}}),
}

REQUESTS = {
    "hello": _obj({}, _COMMON_REQ),
    "status": _obj({}, _COMMON_REQ),
    "snapshot": _obj({"session": {"type": STR, "max_length": 64}},
                     {**_COMMON_REQ, "generation": {"type": INT, "minimum": 1}}),
    "subscribe": _obj({"session": {"type": STR, "max_length": 64}, "after": {"type": INT, "minimum": -1}},
                      {**_COMMON_REQ, "generation": {"type": INT, "minimum": 1}, "snapshot": {"type": BOOL}}),
    "unsubscribe": _obj({"session": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "session.resume": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1}}, {**_COMMON_REQ, "carry_on": {"type": BOOL}, "via": {"type": STR, "enum": ["gui:card", "gui:search", "gui:ctrl_r", "gui:menu", "gui:enter", "gui:auto", "cli", "http"]}}),  # `carry_on`: its turn was cut by a new version of the host, and it is told to go on (M31-P07l)
    "session.purge": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1}},
                          {**_COMMON_REQ, "worktree": {"type": STR, "enum": ["keep", "remove"]}, "force_dirty": {"type": BOOL}}),
    "session.close": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1}},
                          {**_COMMON_REQ, "worktree": {"type": STR, "enum": ["keep", "remove"]}, "force_dirty": {"type": BOOL}, "hide_tab": {"type": BOOL}}),
    "session.create": _obj({"kind": {"type": STR, "enum": ["synthetic", "codex", "claude"]}},
                           {**_COMMON_REQ, "mode": {"type": STR, "enum": ["auto", "default"]}, "rate": {"type": INT, "minimum": 0, "maximum": 10000},
                            "history": {"type": INT, "minimum": 0, "maximum": 100000},
                            "payload": {"type": INT, "minimum": 1, "maximum": 4096},
                            "account": {"type": STR, "max_length": 64},
                            "cwd": {"type": STR, "min_length": 1, "max_length": MAX_PATH, "no_control": True, "no_hidden": True},
                            "worktree_branch": {"type": STR, "min_length": 1, "max_length": 80, "no_control": True, "no_hidden": True},
                            "name": {"type": STR, "max_length": MAX_NAME, "no_control": True, "no_hidden": True, "no_blank": "trimmed"},
                            "model": {"type": STR, "min_length": 1, "max_length": 60, "charset": "model"},
                            "effort": {"type": STR, "min_length": 1, "max_length": 16, "charset": "lower"},
                            "resume_id": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"},
                            "resume_latest": {"type": BOOL},
                            "start": {"type": BOOL}, "keep_name": {"type": BOOL}, "via": {"type": STR, "enum": ["gui:card", "gui:search", "gui:ctrl_r", "gui:menu", "gui:enter", "gui:auto", "cli", "http"]}}),
    "session.rename": _obj({"session": {"type": STR, "max_length": 64}, "name": {"type": STR, "max_length": MAX_NAME, "no_control": True, "no_hidden": True, "no_blank": "trimmed"}}, _COMMON_REQ),
    "session.place": _obj({"session": {"type": STR, "max_length": 64}}, {**_COMMON_REQ, "before": {"type": STR, "max_length": 64}}),
    "session.archive": _obj({"provider": {"type": STR, "enum": ["claude", "codex", "agy"]}, "provider_session": {"type": STR, "max_length": 64}, "archived": {"type": BOOL}}, _COMMON_REQ),
    "session.options": _obj({}, _COMMON_REQ),
    "session.choices": _obj({"session": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "session.choose": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1}},
                           {**_COMMON_REQ, "model": {"type": STR, "min_length": 1, "max_length": 60, "charset": "model"},
                            "effort": {"type": STR, "min_length": 1, "max_length": 16, "charset": "lower"}, "ultracode": {"type": BOOL},
                            # an agy session, in a call of their own (never with `model` or `effort`): a value of the reply's `roles.values`, or `default`
                            "planner": {"type": STR, "min_length": 1, "max_length": 60, "charset": "model"},
                            "executor": {"type": STR, "min_length": 1, "max_length": 60, "charset": "model"}}),
    # a Lico `session` (with `again`) or a `conversation` that began outside Lico (M25-P20), exactly one of the two; the host refuses both or neither as `bad_request`
    "session.continue": _obj({"kind": {"type": STR, "enum": ["claude", "codex", "agy"]}},
                             {**_COMMON_REQ, "session": {"type": STR, "max_length": 64}, "again": {"type": STR, "max_length": 64},
                              "conversation": {"type": "object", "required": {"program": {"type": STR, "enum": ["claude", "codex", "agy"]}, "id": {"type": STR, "min_length": 1, "max_length": 64}},
                                               "optional": {"account": {"type": STR, "max_length": 64}, "folder": {"type": STR, "max_length": MAX_PATH}, "name": {"type": STR, "max_length": MAX_NAME}}}}),
    **BOT_REQUESTS, **PROVIDER_REQUESTS,
    "session.rebind": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1},
                            "account": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "session.renew": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1}},  # `kind`: in a new session of that program, and this one ends (M33-P09); the rest: the server and the model of a local one
                          {**_COMMON_REQ, "kind": {"type": STR, "enum": ["claude", "codex", "agy", "local"]}, "endpoint": {"type": STR, "min_length": 1, "max_length": 256}, "api": {"type": STR, "max_length": 32},
                           "model": {"type": STR, "min_length": 1, "max_length": 200}, "context_tokens": {"type": INT, "minimum": 0}, "ssh_host": {"type": STR, "max_length": 256}}),
    "session.interrupt": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1}}, _COMMON_REQ),
    "session.mode": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1},
                          "mode": {"type": STR, "enum": ["auto", "default"]}}, _COMMON_REQ),
    "account.create": _obj({"provider": {"type": STR, "enum": ["codex", "claude", "agy"]},
                            "label": {"type": STR, "min_length": 1, "max_length": 40, "no_control": True, "no_hidden": True, "no_blank": True}},
                           {**_COMMON_REQ, "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"}}),
    "account.rename": _obj({"account": {"type": STR, "max_length": 64},
                            "label": {"type": STR, "min_length": 1, "max_length": 40, "no_control": True, "no_hidden": True, "no_blank": True}}, _COMMON_REQ),
    "account.list": _obj({}, _COMMON_REQ),
    "history": _obj({"session": {"type": STR, "max_length": 64}, "before": {"type": INT, "minimum": 0}, "limit": {"type": INT, "minimum": 1, "maximum": 200}}, _COMMON_REQ),
    "stamps": _obj({"session": {"type": STR, "max_length": 64}, "from": {"type": INT, "minimum": 0}, "until": {"type": INT, "minimum": 0}}, _COMMON_REQ),
    "account.affected": _obj({"account": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "account.remove": _obj({"account": {"type": STR, "max_length": 64}, "sessions": {"type": STR, "enum": ["detach", "end"]}}, _COMMON_REQ),
    "account.credential": _obj({"account": {"type": STR, "max_length": 64}, "credential_ref": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "account.default": _obj({"account": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "session.list": _obj({}, _COMMON_REQ),
    # `text` is required for text and lines and absent for a conversation, which takes `from` instead (the rule is `_transfer_shape`)
    "transfer.send": _obj({"to": {"type": STR, "max_length": 64}, "kind": {"type": STR, "enum": ["text", "lines", "conversation"]}},
                          {**_COMMON_REQ, "from": {"type": STR, "max_length": 64},
                           "text": {"type": STR, "min_length": 1, "max_bytes": MAX_INPUT_TEXT, "no_control": True, "allow": "\n\t"}}),
    "input": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1},
                   "request_id": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"},
                   "text": {"type": STR, "min_length": 1, "max_bytes": MAX_INPUT_TEXT, "no_control": True, "allow": "\n\t"}}, _COMMON_REQ),
    "input.status": _obj({"session": {"type": STR, "max_length": 64},
                          "request_id": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"}},
                         _COMMON_REQ),
    "approval.answer": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1},
                             "approval_id": {"type": INT, "minimum": 1}, "answer": {"type": STR, "enum": ["allow", "deny"]}},
                            {**_COMMON_REQ, "keep": {"type": BOOL}}),    # with an allow of an agent's request: no more questions for this kind of request while the session lives
    "approval.text": _obj({"session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1}, "approval_id": {"type": INT, "minimum": 1}},
                          {**_COMMON_REQ, "offset": {"type": INT, "minimum": 0}, "limit": {"type": INT, "minimum": 4, "maximum": 16384}}),    # one page of the text that waits behind an agent's request
    "view.attach": _obj({"session": {"type": STR, "max_length": 64}, "kind": {"type": STR, "enum": ["gui", "cli"]}},
                        {**_COMMON_REQ, "generation": {"type": INT, "minimum": 1}, "after": {"type": INT, "minimum": -1}}),
    "view.detach": _obj({"view": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "resources": _obj({}, _COMMON_REQ),
    "settings.set": _obj(
        {},
        {
            **_COMMON_REQ,
            "clipboard_write": {"type": BOOL},
            "agent_panes": {"type": BOOL},
            "agent_talk": {"type": BOOL},
            "agent_panes_pause": {"type": BOOL},   # true: pause the control of the panes for five minutes (the window's stop key, M24-P07); false: end a pause
            "notifications": {"type": BOOL},
            "group_by": {"type": STR, "enum": ["account", "workspace"]},
            "language": {"type": STR, "enum": ["en", "ko"]},
            "native_claude": {"type": STR, "enum": ["on", "off", "ask"]},
            "native_codex": {"type": STR, "enum": ["on", "off", "ask"]},
            "font_px": {"type": INT, "minimum": 12, "maximum": 20},
            "last_cwd": {"type": STR, "max_length": MAX_PATH, "no_control": True, "no_hidden": True},
            "last_view": {"type": STR, "enum": ["start", "files", "session"]},
            "last_session": {"type": STR, "max_length": 64, "charset": "id"},
            "show_hidden": {"type": BOOL},
            "fold_answers": {"type": BOOL},
            "call_tab": {"type": BOOL}, "claude_chrome": {"type": BOOL}, "goes_on": {"type": BOOL},
            "dir_history": {"type": "array", "max_items": MAX_DIR_NAV, "items": DIR_HISTORY_ITEM},
            "dir_history_idx": {"type": INT, "minimum": 0, "maximum": MAX_DIR_NAV - 1},
            "dir_bookmarks": {"type": "array", "max_items": MAX_DIR_NAV, "items": DIR_BOOKMARK_ITEM},
        },
    ),
    "folder.git": _obj({"cwd": {"type": STR, "min_length": 1, "max_length": MAX_PATH, "no_control": True}},
                       {**_COMMON_REQ, "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"}}),
    "folder.list": _obj({"cwd": {"type": STR, "min_length": 1, "max_length": MAX_PATH, "no_control": True, "no_hidden": True}},
                        {**_COMMON_REQ, "show_hidden": {"type": BOOL},
                         "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"}}),
    "folder.read": _obj({"path": {"type": STR, "min_length": 1, "max_length": MAX_PATH, "no_control": True, "no_hidden": True}},
                        {**_COMMON_REQ, "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"}}),
    "files.place": _obj({"session": {"type": STR, "max_length": 64}, "paths": {"type": "array", "min_items": 1, "max_items": 32, "items": {"type": STR, "min_length": 1, "max_length": MAX_PATH, "no_control": True, "no_hidden": True}}}, _COMMON_REQ),
    "ssh.hosts": _obj({}, _COMMON_REQ),
    "ssh.check": _obj({"host": {"type": STR, "min_length": 1, "max_length": 128, "charset": "model"}}, _COMMON_REQ),
    "llm.discover": _obj({}, {**_COMMON_REQ, "ssh_host": {"type": STR, "min_length": 1, "max_length": 128, "charset": "model"}, "all_users": {"type": BOOL}}),
    "session.search": _obj({"query": {"type": STR, "min_length": 1, "max_length": 256, "no_control": True, "no_hidden": True}},
                           {**_COMMON_REQ, "session": {"type": STR, "max_length": 64}, "limit": {"type": INT, "minimum": 1, "maximum": 500}}),
    "session.chats": _obj({}, {
        **_COMMON_REQ,
        "cwd": {"type": STR, "min_length": 1, "max_length": MAX_PATH, "no_control": True, "no_hidden": True},
        "global": {"type": BOOL},
        "all": {"type": BOOL},
        "ssh_host": {"type": [STR, "null"], "min_length": 1, "max_length": 128, "charset": "model"},
        "account": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"},
        "query": {"type": STR, "max_length": 256, "no_control": True, "no_hidden": True},
        "recorded": {"type": BOOL},
        "others": {"type": BOOL},
        "pages": {"type": BOOL},
        "agy": {"type": BOOL},
        "offset": {"type": INT, "minimum": 0, "maximum": 1000000},
        "limit": {"type": INT, "minimum": 1, "maximum": 100},
    }),
    "display.ensure": _obj({"session": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "display.status": _obj({"session": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "display.stop": _obj({"session": {"type": STR, "max_length": 64}}, _COMMON_REQ),
    "real_screen.stop": _obj({}, {**_COMMON_REQ, "session": {"type": STR, "max_length": 64}}),
    "call.list": _obj({}, {**_COMMON_REQ, "include_closed": {"type": BOOL}}),
    "call.get": _obj({"call": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"}}, _COMMON_REQ),
    "call.start": _obj({"from": {"type": STR, "max_length": 64}, "to": {"type": STR, "max_length": 64}},
                       {**_COMMON_REQ, "text": {"type": STR, "min_length": 1, "max_bytes": MAX_INPUT_TEXT, "no_control": True, "allow": "\n\t"}}),
    "call.say": _obj({"call": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"},
                      "text": {"type": STR, "min_length": 1, "max_bytes": MAX_INPUT_TEXT, "no_control": True, "allow": "\n\t"}},
                     {**_COMMON_REQ, "to": {"type": STR, "max_length": 64}}),
    "call.hangup": _obj({"call": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"}}, _COMMON_REQ),
    "call.close": _obj({"call": {"type": STR, "min_length": 1, "max_length": 64, "charset": "id"}}, _COMMON_REQ),
    "capabilities": _obj({}, _COMMON_REQ),
}


def _is(value, kind) -> bool:
    if kind == "null":
        return value is None
    if kind == INT:
        return isinstance(value, int) and not isinstance(value, bool)
    if kind == STR:
        return isinstance(value, str)
    if kind == BOOL:
        return isinstance(value, bool)
    if kind == "array":
        return isinstance(value, list)
    if kind == "object":
        return isinstance(value, dict)
    return False


def _is_hidden(char: str) -> bool:
    """A character that draws nothing or reorders text; the list of `dropped` in hostd/src/codex.rs.
    U+200C and U+200D are not on it (Persian and Indic scripts, emoji sequences)."""
    code = ord(char)
    return (code in (0x061C, 0x200B, 0x200E, 0x200F, 0x2028, 0x2029, 0xFEFF) or 0x202A <= code <= 0x202E
            or 0x2060 <= code <= 0x2064 or 0x2066 <= code <= 0x2069 or 0xE0000 <= code <= 0xE007F)


def _check(value, spec: dict, path: str, errors: list[str]) -> None:
    kinds = spec["type"] if isinstance(spec["type"], list) else [spec["type"]]
    if not any(_is(value, k) for k in kinds):
        errors.append(f"{path}: expected {kinds}")
        return
    if "enum" in spec and value not in spec["enum"]:
        errors.append(f"{path}: not one of {spec['enum']}")
    if isinstance(value, int) and not isinstance(value, bool) and "minimum" in spec and value < spec["minimum"]:
        errors.append(f"{path}: below {spec['minimum']}")
    if isinstance(value, int) and not isinstance(value, bool) and "maximum" in spec and value > spec["maximum"]:
        errors.append(f"{path}: above {spec['maximum']}")
    if isinstance(value, str) and "max_length" in spec and len(value) > spec["max_length"]:
        errors.append(f"{path}: longer than {spec['max_length']}")
    if isinstance(value, str) and "max_bytes" in spec and len(value.encode()) > spec["max_bytes"]:
        errors.append(f"{path}: longer than {spec['max_bytes']} bytes")
    if isinstance(value, str) and spec.get("min_length", 0) > len(value):
        errors.append(f"{path}: shorter than {spec['min_length']}")
    if isinstance(value, str) and spec.get("charset") == "id" and not all(c.isascii() and (c.isalnum() or c in "-_") for c in value):
        errors.append(f"{path}: only letters, digits, dash and underscore")
    if isinstance(value, str) and spec.get("charset") == "model" and not (value[:1].isalnum() and all(c.isascii() and (c.isalnum() or c in "._-") for c in value)):
        errors.append(f"{path}: only letters, digits, dot, dash and underscore, starting with a letter or digit")
    if isinstance(value, str) and spec.get("charset") == "lower" and not all("a" <= c <= "z" for c in value):
        errors.append(f"{path}: only lowercase letters")
    if isinstance(value, str) and spec.get("no_control") and any((ord(c) < 32 or 127 <= ord(c) <= 159) and c not in spec.get("allow", "") for c in value):
        errors.append(f"{path}: control characters")
    if isinstance(value, str) and spec.get("no_hidden") and any(_is_hidden(c) for c in value):
        errors.append(f"{path}: control characters")
    if isinstance(value, str) and spec.get("no_blank") and shows_nothing(value, trimmed=spec["no_blank"] == "trimmed"):
        errors.append(f"{path}: shows nothing")
    if isinstance(value, list):
        if "length" in spec and len(value) != spec["length"]:
            errors.append(f"{path}: length {len(value)}")
        if len(value) < spec.get("min_items", 0):
            errors.append(f"{path}: fewer than {spec['min_items']} items")
        if "max_items" in spec and len(value) > spec["max_items"]:
            errors.append(f"{path}: more than {spec['max_items']} items")
        for index, item in enumerate(value):
            if "items" in spec:
                _check(item, spec["items"], f"{path}[{index}]", errors)
    if isinstance(value, dict) and "object" in kinds:
        validate_object(value, spec, path, errors)


def validate_object(value: dict, spec: dict, path: str, errors: list[str]) -> None:
    required, optional = spec.get("required", {}), spec.get("optional", {})
    for key, sub in required.items():
        if key not in value:
            errors.append(f"{path}.{key}: missing")
        else:
            _check(value[key], sub, f"{path}.{key}", errors)
    for key, item in value.items():
        if key in required:
            continue
        if key in optional:
            _check(item, optional[key], f"{path}.{key}", errors)
        else:
            errors.append(f"{path}.{key}: unknown field")


def _transfer_shape(body: dict) -> list[str]:
    """A conversation is the whole conversation of the session `from`: no text. Text and lines are text."""
    if body.get("kind") == "conversation":
        return ["$.from: missing"] * ("from" not in body) + ["$.text: not allowed for a conversation"] * ("text" in body)
    return ["$.text: missing"] * ("text" not in body)


def validate_request(op: str, message: dict) -> list[str]:
    errors: list[str] = []
    body = {k: v for k, v in message.items() if k != "op"}
    validate_object(body, REQUESTS[op], "$", errors)
    if op == "transfer.send":
        errors += _transfer_shape(body)
    if op == "bot.pin":
        errors += bot_pin_shape(body)
    if op == "settings.set" and not any(
        k in body
        for k in (
            "clipboard_write",
            "agent_panes",
            "agent_panes_pause",
            "agent_talk",
            "notifications",
            "language",
            "group_by",
            "native_claude",
            "native_codex",
            "font_px",
            "last_cwd",
            "last_view",
            "last_session",
            "show_hidden",
            "fold_answers",
            "call_tab", "claude_chrome", "goes_on",
            "dir_history",
            "dir_history_idx",
            "dir_bookmarks",
        )
    ):
        errors.append("$.settings.set: at least one setting field required")
    if op == "session.chats" and "cwd" in body and body.get("global") is True:
        errors.append("$.session.chats: cwd and global=true are mutually exclusive")
    return errors


def validate_response(op: str, message: dict) -> list[str]:
    errors: list[str] = []
    validate_object(message, REPLIES[op], "$", errors)
    return errors


def validate_error(message: dict) -> list[str]:
    errors: list[str] = []
    validate_object(message, ERROR_REPLY, "$", errors)
    return errors


def validate_event(message: dict) -> list[str]:
    kind = message.get("ev")
    if kind not in EVENTS:
        return [f"$.ev: unknown event {kind!r}"]
    errors: list[str] = []
    validate_object(message, EVENTS[kind], "$", errors)
    return errors
