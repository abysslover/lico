"""The pieces of the protocol schemas that `v1.py` and the files it is made of (`v1_bots.py`) both build from: the version, the type names, the object shape and the fields every request and reply may carry."""

from __future__ import annotations

PROTOCOL = 1
MAX_PATH = 1024                # characters of a folder path a session may be created in

INT, STR, BOOL = "integer", "string", "boolean"


def _obj(required: dict, optional: dict | None = None) -> dict:
    return {"type": "object", "required": required, "optional": optional or {}}


COMMON_REPLY_OPTIONAL = {"id": {"type": STR, "max_length": 64}}
_V = {"type": INT, "enum": [PROTOCOL]}
_OK = {"type": INT, "enum": [1]}
_COMMON_REQ = {"v": _V, "id": {"type": STR, "max_length": 64}}
