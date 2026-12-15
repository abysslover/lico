"""Shared non-test account, credential, and recovery helpers."""

from __future__ import annotations

import json
import re
import signal
import subprocess
from pathlib import Path

from lico_measure.p02 import HOSTD_DIR
from lico_measure.rig import files_under
from tests.adapter_helpers import status_of, texts

CRED = HOSTD_DIR / "lico-cred"
CANARY = "canary-key-7f3e9a41c0d25b86"


def cred(env, data_dir, *args, stdin=None):
    return subprocess.run([str(CRED), "--data-dir", str(data_dir), *args], env=env, input=stdin, capture_output=True, text=True, timeout=30)


def tree_files(*roots):
    """Every file below the roots with what it holds; a keyring daemon writes into one of them while it is looked at."""
    return files_under(*roots)


def value(log, sid, name, after=0):
    lines = [t for t in texts(log, sid) if t.startswith(name + " ")]
    return lines[-1][len(name) + 1:] if len(lines) > after else None


def account(conn, label, provider="codex"):
    made = conn.call(op="account.create", provider=provider, label=label)
    assert made["ok"] == 1, made
    assert re.fullmatch(r"a[0-9a-f]{12}", made["account"])
    return made["account"]


def environ_of(host, conn, sid):
    pid = [a["pid"] for a in conn.call(op="resources")["agents"] if a["session"] == sid][0]
    return dict(item.split("=", 1) for item in Path(f"/proc/{pid}/environ").read_bytes().decode().split("\0") if "=" in item)


def add_credential(conn, keyring, directory, account_id, secret):
    """Store a canary key for the account in the throwaway keyring and attach it; returns its reference."""
    done = cred(keyring.env, Path(directory) / "credentials", "add", "--provider", "claude", "--account", account_id, "--kind", "api_key",
                "--label", "key ending " + secret[-4:], stdin=secret + "\n")
    assert done.returncode == 0, done.stderr
    reference = json.loads(done.stdout)["ref"]
    assert conn.call(op="account.credential", account=account_id, credential_ref=reference)["ok"] == 1
    return reference


def sessions(conn):
    return {s["session"]: s for s in conn.call(op="status")["sessions"]}


def registry_file(directory):
    return Path(directory) / "registry" / "sessions.json"


def registered(directory):
    try:
        return {e["session"]: e for e in json.loads(registry_file(directory).read_text())["sessions"]}
    except (OSError, ValueError, KeyError):
        return {}


def hard_stop(host):
    host.proc.send_signal(signal.SIGKILL)
    host.proc.wait()
