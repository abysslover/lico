"""The operations on a pinned Bot (M25-P28a to M25-P28d): their place in the inventory, the shape of their requests and replies, and the rule that a pin is of a new session or of one that is there.

They live in their own file so that `v1.py` stays under the size limit; `v1.py` merges them into `INVENTORY`, `REPLIES` and `REQUESTS` at the place they stood."""

from __future__ import annotations

from .v1_base import BOOL, COMMON_REPLY_OPTIONAL, INT, MAX_PATH, STR, _COMMON_REQ, _OK, _V, _obj

HISTORY = {"type": ["object", "null"], "required": {"state": {"type": STR, "enum": ["none", "building", "fresh", "partial"]}, "covered": {"type": INT, "minimum": 0}, "uncovered": {"type": INT, "minimum": 0}, "unread": {"type": INT, "minimum": 0}, "unusable": {"type": INT, "minimum": 0}, "late": {"type": INT, "minimum": 0}, "failed": {"type": [STR, "null"], "max_length": 32}}, "optional": {"ready": {"type": BOOL}}}  # how the index of the conversations stood: `bot.find` and `find.words` say it the same way
# another computer of the person, by the name of the person's ssh configuration (`find.words` there, M30-P03)
_SSH_HOST = {"type": STR, "min_length": 1, "max_length": 128, "charset": "model"}

COUNT = {"type": INT, "minimum": 0}
_DAY = {"type": STR, "min_length": 10, "max_length": 10}
_TOKENS = {"type": "array", "max_items": 3, "items": COUNT}

BOT_INVENTORY = {
    "bot.pin": {"state": "host", "mutates": True},
    "bot.unpin": {"state": "host", "mutates": True}, "bot.move": {"state": "host", "mutates": True},
    "bot.list": {"state": "host", "mutates": False},
    "bot.find": {"state": "host", "mutates": False}, "bot.session": {"state": "host", "mutates": False}, "bot.memory": {"state": "host", "mutates": False},
    "bot.refresh": {"state": "host", "mutates": True},
    "find.words": {"state": "host", "mutates": False},
    "numbers.read": {"state": "host", "mutates": False},
}

BOT_REPLIES = {
    # a pinned Bot (M25-P28a): the Bot of a work directory, its address (`lico://bot/` and 12 hex digits, made once and never changed), its session; `bot.list` adds the program that runs it, whether the person closed it
    # (`paused`: the host does not bring it back), whether its folder is gone, and the state of the session
    "bot.pin": _obj({"v": _V, "ok": _OK, "bot": {"type": STR, "min_length": 12, "max_length": 12}, "address": {"type": STR, "max_length": 32}, "dir": {"type": STR, "max_length": MAX_PATH},
                     "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}},
                    # a session that was there (M25-P37): `moved` (the pin put it in the folder), `origin` (where it was: "" the Bots place, none it did not move), `already` (it was a Bot's)
                    {**COMMON_REPLY_OPTIONAL, "moved": {"type": BOOL}, "origin": {"type": [STR, "null"], "max_length": MAX_PATH}, "already": {"type": BOOL}}),
    "bot.unpin": _obj({"v": _V, "ok": _OK, "bot": {"type": STR, "min_length": 12, "max_length": 12}, "session": {"type": STR}}, {**COMMON_REPLY_OPTIONAL, "moved": {"type": BOOL}, "dir": {"type": [STR, "null"], "max_length": MAX_PATH}}),
    # a Bot moved with its directory (M25-P28d): `dir` is its folder now, `from` the one it left, `moved` that the session was put in it (a session that was not running only has its new folder), `already` that it was in that folder
    "bot.move": _obj({"v": _V, "ok": _OK, "bot": {"type": STR, "min_length": 12, "max_length": 12}, "address": {"type": STR, "max_length": 32}, "dir": {"type": STR, "max_length": MAX_PATH}, "from": {"type": STR, "max_length": MAX_PATH},
                      "session": {"type": STR}, "generation": {"type": INT, "minimum": 1}, "moved": {"type": BOOL}}, {**COMMON_REPLY_OPTIONAL, "already": {"type": BOOL}}),
    "bot.list": _obj({"v": _V, "ok": _OK, "bots": {"type": "array", "items": {"type": "object", "required": {
        "bot": {"type": STR, "min_length": 12, "max_length": 12}, "address": {"type": STR, "max_length": 32}, "place": {"type": STR, "max_length": MAX_PATH + 12}, "dir": {"type": STR, "max_length": MAX_PATH}, "session": {"type": STR},
        "program": {"type": STR, "enum": ["claude", "codex", "agy"]}, "created_at": {"type": INT, "minimum": 0}, "paused": {"type": BOOL}, "dir_missing": {"type": BOOL},
        "pinned_at": {"type": INT, "minimum": 0}, "origin": {"type": [STR, "null"], "max_length": MAX_PATH},
        "former": {"type": "array", "max_items": 8, "items": {"type": STR, "max_length": MAX_PATH}}},
        "optional": {"state": {"type": STR, "enum": ["running", "exited", "disconnected"]}, "memory_bytes": {"type": INT, "minimum": 0}, "memory_at": {"type": INT, "minimum": 0}}}}}, COMMON_REPLY_OPTIONAL),
    # what a pinned Bot reads of its folder (M25-P28c): `bot.find` answers with the words it searched (`words`), what it looked at and was cut short by (`cut`, each a line such as `files: time`), the text a program reads,
    # and how many files, commits and conversations hold every word (`null` for a place that was not asked for; `commits` is 0 when git could not be run, e.g. a folder that is no git repository); `index` and `history` are how the index of the Bot's files and the index of the conversations stood (M25-P28c-4; `null` when that place was not asked for)
    "bot.find": _obj({"v": _V, "ok": _OK, "bot": {"type": STR, "min_length": 12, "max_length": 12}, "dir": {"type": STR, "max_length": MAX_PATH},
                      "words": {"type": "array", "max_items": 8, "items": {"type": STR, "min_length": 1, "max_length": 64}}, "cut": {"type": "array", "items": {"type": STR}}, "text": {"type": STR},
                      "files": {"type": [INT, "null"], "minimum": 0}, "commits": {"type": [INT, "null"], "minimum": 0}, "chats": {"type": [INT, "null"], "minimum": 0},
                      "index": {"type": ["object", "null"], "required": {"state": {"type": STR, "enum": ["none", "building", "fresh", "partial"]}, "covered": {"type": INT, "minimum": 0}, "uncovered": {"type": INT, "minimum": 0}, "unread": {"type": INT, "minimum": 0}, "unusable": {"type": INT, "minimum": 0}, "failed": {"type": [STR, "null"], "max_length": 32}}, "optional": {}}, "history": HISTORY}, COMMON_REPLY_OPTIONAL),
    # one page of a conversation, newest first: `before` is the number to ask again with for the page older than this one (`null`: nothing older is left)
    "bot.session": _obj({"v": _V, "ok": _OK, "bot": {"type": STR, "min_length": 12, "max_length": 12}, "chat": {"type": STR, "max_length": 160}, "records": {"type": INT, "minimum": 1},
                         "left_out": {"type": INT, "minimum": 0}, "before": {"type": [INT, "null"], "minimum": 0}, "text": {"type": STR}}, COMMON_REPLY_OPTIONAL),
    # the memory note of a Bot (M25-P28c-2): `text` is the note whole (empty, `bytes` 0 and `at` null when there is none yet), `previous` that it is the version before, `pinned` that the Bot is still pinned (a note outlives its Bot)
    "bot.memory": _obj({"v": _V, "ok": _OK, "bot": {"type": STR, "min_length": 12, "max_length": 12}, "address": {"type": STR, "max_length": 40}, "pinned": {"type": BOOL}, "previous": {"type": BOOL}, "text": {"type": STR}, "bytes": {"type": INT, "minimum": 0}, "at": {"type": [INT, "null"], "minimum": 0}}, COMMON_REPLY_OPTIONAL),
    "bot.refresh": _obj({"v": _V, "ok": _OK, "bot": {"type": STR, "min_length": 12, "max_length": 12}, "address": {"type": STR, "max_length": 32}, "asked": {"type": BOOL}, "wait": {"type": INT, "minimum": 0}}, COMMON_REPLY_OPTIONAL),
    # the word search of the window (M25-P28e): the conversations of this machine whose title, folder or one saying holds every word; `hits` newest first, `matched` how many held them in the part of the list looked at, `looked` how many were looked at,
    # `next` the name to send as `after` for the page that follows (null: no more), `cut` what ended the search early, `history` how the index stood (as in `bot.find`)
    "find.words": _obj({"v": _V, "ok": _OK, "words": {"type": "array", "max_items": 8, "items": {"type": STR, "min_length": 1, "max_length": 64}}, "cut": {"type": "array", "items": {"type": STR}}, "text": {"type": STR},
                        "hits": {"type": "array", "items": {"type": "object", "required": {"handle": {"type": STR, "max_length": 160}, "program": {"type": STR, "enum": ["claude", "codex", "agy", "local"]}, "at": {"type": INT, "minimum": 0}, "title": {"type": STR, "max_length": 200},
                                                                                        "folder": {"type": [STR, "null"], "max_length": MAX_PATH}, "account": {"type": [STR, "null"], "max_length": 64}, "session": {"type": [STR, "null"], "max_length": 64}, "said": {"type": [STR, "null"], "max_length": 400}}, "optional": {"ssh_host": _SSH_HOST}}},
                        "matched": {"type": INT, "minimum": 0}, "looked": {"type": INT, "minimum": 0}, "next": {"type": [STR, "null"], "max_length": 160}, "history": HISTORY}, {**COMMON_REPLY_OPTIONAL, "ssh_host": _SSH_HOST, "unreadable": COUNT}),
    # what the Dashboard says in numbers (M33-P21). `days`, the newest first (null: not counted yet): for each program `[read for the first time, read again from the cache, written]` in tokens; `counting`: the bytes read and to read of the count that runs;
    # `sessions` and `index` only in an answer to a request without `after_rev`: the conversations that are open (of them at work), ended and put away; and how many of the conversations of this machine the search index holds as they are now
    "numbers.read": _obj({"v": _V, "ok": _OK, "rev": COUNT}, {**COMMON_REPLY_OPTIONAL, "unchanged": {"type": BOOL}, "today": _DAY,
                          "days": {"type": ["array", "null"], "max_items": 190, "items": {"type": "object", "required": {"day": _DAY, "used": {"type": "object", "required": {}, "optional": {name: _TOKENS for name in ("claude", "codex", "agy", "local")}}}, "optional": {}}},
                          "counting": {"type": ["object", "null"], "required": {"read": COUNT, "of": COUNT}, "optional": {}},
                          "sessions": {"type": "object", "required": {"open": COUNT, "working": COUNT, "ended": COUNT, "archived": COUNT}, "optional": {}},
                          "index": {"type": "object", "required": {"building": {"type": BOOL}, "held": COUNT, "of": COUNT, "built": COUNT}, "optional": {}}}),
}


BOT_REQUESTS = {
    # a pinned Bot (M25-P28a): `dir` is an absolute folder, `kind` the program the person chose, `bot` an address (`lico://bot/<12 hex>`), the bare 12 hex digits or the place of the Bot (`lico://bots/<path>`)
    # a pin of a new session (`dir`, `kind`, `account`) or of one that is there (`session`, `generation`, `dir`; M25-P37), the rule is `_bot_pin_shape`
    "bot.pin": _obj({}, {**_COMMON_REQ, "dir": {"type": STR, "min_length": 1, "max_length": MAX_PATH}, "kind": {"type": STR, "enum": ["claude", "codex", "agy"]}, "account": {"type": STR, "max_length": 64},
                         "session": {"type": STR, "max_length": 64}, "generation": {"type": INT, "minimum": 1}}),
    "bot.unpin": _obj({"bot": {"type": STR, "min_length": 12, "max_length": MAX_PATH + 12}}, _COMMON_REQ),
    "bot.move": _obj({"bot": {"type": STR, "min_length": 12, "max_length": MAX_PATH + 12}, "dir": {"type": STR, "min_length": 1, "max_length": MAX_PATH}}, _COMMON_REQ),
    "bot.list": _obj({}, _COMMON_REQ),
    # what a pinned Bot reads of its folder (M25-P28c): `query` is one to eight words (at most 64 characters each, 200 in all), `kind` the place to look in (`all` or none: files, commits and conversations),
    # `limit` how many of each to show; `chat` is a name `bot.find` gave (`provider:id`, with `@account` for a conversation of an account of Lico), `before` the number the answer before gave, `bytes` the size of the page
    "bot.find": _obj({"bot": {"type": STR, "min_length": 12, "max_length": MAX_PATH + 12}, "query": {"type": STR, "min_length": 1, "max_length": 200}},
                     {**_COMMON_REQ, "kind": {"type": STR, "enum": ["all", "files", "commits", "chats"]}, "limit": {"type": INT, "minimum": 1, "maximum": 30}}),
    "bot.session": _obj({"bot": {"type": STR, "min_length": 12, "max_length": MAX_PATH + 12}, "chat": {"type": STR, "min_length": 1, "max_length": 160}},
                        {**_COMMON_REQ, "before": {"type": INT, "minimum": 0}, "bytes": {"type": INT, "minimum": 1, "maximum": 49152}}),
    "bot.memory": _obj({"bot": {"type": STR, "min_length": 12, "max_length": 40}}, {**_COMMON_REQ, "previous": {"type": BOOL}}),
    "bot.refresh": _obj({"bot": {"type": STR, "min_length": 12, "max_length": 40}}, _COMMON_REQ),
    # the word search (M25-P28e): `query` is one to eight words (at most 64 characters each, 200 in all), `limit` how many hits to show, `after` the name a reply gave as `next`
    "find.words": _obj({"query": {"type": STR, "min_length": 1, "max_length": 200}}, {**_COMMON_REQ, "limit": {"type": INT, "minimum": 1, "maximum": 30}, "after": {"type": STR, "min_length": 1, "max_length": 160}, "ssh_host": _SSH_HOST}),
    # `after_rev`: wait (at most `hold_ms`) for a number other than this one; a request without it also begins to count what was added since the last count
    "numbers.read": _obj({}, {**_COMMON_REQ, "after_rev": COUNT, "hold_ms": {"type": INT, "minimum": 0, "maximum": 20000}}),
}


def bot_pin_shape(body: dict) -> list[str]:
    """A pin is of a new session (`dir` and `kind`, perhaps an `account`) or of one that is there (`session`, perhaps a `generation` and a `dir`): never a mix."""
    if "session" in body:
        return [f"$.{key}: not allowed with a session" for key in ("kind", "account") if key in body]
    return [f"$.{key}: missing" for key in ("dir", "kind") if key not in body] + ["$.generation: only with a session"] * ("generation" in body)
