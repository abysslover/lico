"""On-demand user-space provider CLI auto-installer operations (M34-P09): inventory, requests, and replies.

Kept in its own module so `v1.py` remains within the 800-line size limit."""

from __future__ import annotations

from .v1_base import BOOL, COMMON_REPLY_OPTIONAL, MAX_PATH, STR, _COMMON_REQ, _OK, _V, _obj

_PROVIDER = {"type": STR, "enum": ["claude", "codex", "agy"]}
_INSTALL_STATE = {"type": STR, "enum": ["idle", "downloading", "running", "done", "cancelled", "failed"]}

PROVIDERS_INSTALLED = _obj({"claude": {"type": BOOL}, "codex": {"type": BOOL}, "agy": {"type": BOOL}})

_INSTALL_ENTRY = _obj({
    "provider": _PROVIDER,
    "state": _INSTALL_STATE,
    "url": {"type": STR, "max_length": 2048},
    "target_dir": {"type": STR, "max_length": MAX_PATH},
    "stage": {"type": STR, "max_length": 400},
    "detail": {"type": STR, "max_length": 400},
    "manual_cmd": {"type": STR, "max_length": 400},
    "installed": {"type": BOOL},
    "installed_path": {"type": [STR, "null"], "max_length": MAX_PATH},
})

PROVIDER_INVENTORY = {
    "provider.install": {"state": "host", "mutates": True},
    "provider.install.status": {"state": "host", "mutates": False},
    "provider.install.cancel": {"state": "host", "mutates": True},
}

PROVIDER_REPLIES = {
    "provider.install": _obj({
        "v": _V,
        "ok": _OK,
        "provider": _PROVIDER,
        "status": {"type": STR, "enum": ["already_installed", "installing"]},
        "url": {"type": STR, "max_length": 2048},
        "target_dir": {"type": STR, "max_length": MAX_PATH},
        "manual_cmd": {"type": STR, "max_length": 400},
        "installed": {"type": BOOL},
        "installed_path": {"type": [STR, "null"], "max_length": MAX_PATH},
    }, COMMON_REPLY_OPTIONAL),
    "provider.install.status": _obj(
        {"v": _V, "ok": _OK},
        {
            **COMMON_REPLY_OPTIONAL,
            "provider": _PROVIDER,
            "state": _INSTALL_STATE,
            "url": {"type": STR, "max_length": 2048},
            "target_dir": {"type": STR, "max_length": MAX_PATH},
            "stage": {"type": STR, "max_length": 400},
            "detail": {"type": STR, "max_length": 400},
            "manual_cmd": {"type": STR, "max_length": 400},
            "installed": {"type": [BOOL, "object"]},
            "installed_path": {"type": [STR, "null"], "max_length": MAX_PATH},
            "installs": _obj({"claude": _INSTALL_ENTRY, "codex": _INSTALL_ENTRY, "agy": _INSTALL_ENTRY}),
        },
    ),
    "provider.install.cancel": _obj({
        "v": _V,
        "ok": _OK,
        "provider": _PROVIDER,
        "state": _INSTALL_STATE,
        "url": {"type": STR, "max_length": 2048},
        "target_dir": {"type": STR, "max_length": MAX_PATH},
        "stage": {"type": STR, "max_length": 400},
        "detail": {"type": STR, "max_length": 400},
        "manual_cmd": {"type": STR, "max_length": 400},
        "installed": {"type": BOOL},
        "installed_path": {"type": [STR, "null"], "max_length": MAX_PATH},
    }, COMMON_REPLY_OPTIONAL),
}

PROVIDER_REQUESTS = {
    "provider.install": _obj({"provider": _PROVIDER}, _COMMON_REQ),
    "provider.install.status": _obj({}, {**_COMMON_REQ, "provider": _PROVIDER}),
    "provider.install.cancel": _obj({"provider": _PROVIDER}, _COMMON_REQ),
}
