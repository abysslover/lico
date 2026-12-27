"""Shared non-test adapter, host-harness, and wait helpers."""

from __future__ import annotations

import contextlib
import json
import os
import sys
import time
from pathlib import Path

from lico_measure.p02 import HOSTD_DIR, ProtoConn as Conn, read_log, start
from lico_measure.rig import REPO, finished_lines

SIM = REPO / "src" / "host" / "adapters" / "codex" / "simulator.py"
FIXTURE = REPO / "tests" / "fixtures" / "codex_app_server" / "turn_with_approval.json"
CODEX_SIM = SIM
CODEX_FIXTURE = FIXTURE

CLAUDE_SIM = REPO / "src" / "host" / "adapters" / "claude" / "simulator.py"
CLAUDE_FIXTURE = REPO / "tests" / "fixtures" / "claude_stream" / "turn_with_permission.json"
CLAUDE_CAPABILITIES = REPO / "src" / "host" / "adapters" / "claude" / "capabilities.json"

FAKE = REPO / "tests" / "fixtures" / "login" / "fake_login.py"
URL = "https://login.example.invalid/authorize?state=CANARYURLSTATE7"


@contextlib.contextmanager
def usual_umask():
    """The host is started with the umask most people have, whatever the shell the tests run from: under 077 a folder or file the host made with a mode that is too
    wide would come out private all the same, and a test of its mode could not fail."""
    before = os.umask(0o022)
    try:
        yield
    finally:
        os.umask(before)


def codex_host(directory, sim_args=()):
    received = os.path.join(directory, "received.jsonl")
    extra = ["--codex", sys.executable, "--codex-arg", "-I", "--codex-arg", str(CODEX_SIM), "--codex-arg", "--received",
             "--codex-arg", received, "--codex-arg", "--fixture", "--codex-arg", str(CODEX_FIXTURE)]
    for arg in sim_args:
        extra += ["--codex-arg", str(arg)]
    with usual_umask():
        host, log = start(directory, extra=extra, sessions=0, producing=0, history=0)
    return host, log, Path(received)


def new_session(host, **extra):
    conn = Conn(host.socket)
    made = conn.call(op="session.create", kind="codex", **extra)
    assert made["ok"] == 1, made
    return conn, made["session"], made["generation"]


def sent(received):
    """Every message the provider received from the host, parsed."""
    return [json.loads(line) for line in finished_lines(received) if line.strip().startswith("{")]


def texts(log, sid):
    return [p.decode() for _, p in read_log(log, sid)]


def wait_for(check, timeout=10.0):
    end = time.monotonic() + timeout
    delays = [0.005, 0.01, 0.02, 0.05]
    step = 0
    while time.monotonic() < end:
        value = check()
        if value:
            return value
        time.sleep(delays[min(step, len(delays) - 1)])
        step += 1
    raise AssertionError("condition not reached")


def agent_pid(conn, sid):
    return {a["session"]: a["pid"] for a in conn.call(op="resources")["agents"]}[sid]


def let_the_old_helper_write(received, old_pid):
    """V1: lets the helper that `linger:300:inject` left behind write its forged lines and returns when the host has read them."""
    Path(f"{received}.go").touch()
    wait_for(lambda: Path(f"{received}.injected").exists())
    wait_for(lambda: not Path(f"/proc/{old_pid}").exists())


def claude_host(directory, env_overrides=None):
    received = Path(directory) / "claude_received.txt"
    extra = ["--claude", sys.executable, "--claude-arg", "-I", "--claude-arg", str(CLAUDE_SIM), "--claude-arg", "--received", "--claude-arg", str(received),
             "--claude-arg", "--fixture", "--claude-arg", str(CLAUDE_FIXTURE), "--cred-bin", str(HOSTD_DIR / "lico-cred"), "--cred-dir", str(Path(directory) / "credentials")]
    with usual_umask():
        host, log = start(directory, extra=extra, sessions=0, producing=0, history=0, retain=100000, env_overrides=env_overrides)
    return host, log, received


def lines_of(received):
    """The lines the provider has finished writing: a long one is half there for a moment, and is not yet a line."""
    return finished_lines(received)


def argv_of(received):
    return [json.loads(l[5:]) for l in lines_of(received) if l.startswith("ARGV ")]


def sent_users(received):
    """The user messages the provider received from the host, parsed."""
    out = []
    for line in lines_of(received):
        if line.startswith("{"):
            message = json.loads(line)
            if message.get("type") == "user":
                out.append(message)
    return out


def user_text(message):
    return "".join(b.get("text", "") for b in message["message"]["content"])


def records(log, sid):
    return [p.decode() for _, p in read_log(log, sid)]


def status_of(conn, sid):
    return [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]


def new_claude(conn, **extra):
    made = conn.call(op="session.create", kind="claude", **extra)
    assert made["ok"] == 1, made
    return made["session"], made["generation"]


def claude_args(directory):
    received = Path(directory) / "claude_received.txt"
    args = ["--claude", sys.executable, "--claude-arg", "-I", "--claude-arg", str(CLAUDE_SIM), "--claude-arg", "--received", "--claude-arg", str(received),
            "--claude-arg", "--fixture", "--claude-arg", str(CLAUDE_FIXTURE), "--cred-bin", str(HOSTD_DIR / "lico-cred"), "--cred-dir", str(Path(directory) / "credentials")]
    return args, received


def codex_args(directory):
    received = Path(directory) / "codex_received.jsonl"
    args = ["--codex", sys.executable, "--codex-arg", "-I", "--codex-arg", str(CODEX_SIM), "--codex-arg", "--received", "--codex-arg", str(received),
            "--codex-arg", "--fixture", "--codex-arg", str(CODEX_FIXTURE)]
    return args, received


def login_host(directory, mode, *more):
    extra = ["--login-bin", sys.executable, "--login-arg", "-I", "--login-arg", str(FAKE), "--login-arg", mode, *more]
    return start(directory, extra=extra, sessions=0, producing=0, history=0)


def login_status(conn, who, **more):
    return conn.call(op="account.login.status", account=who, **more)


def alive(pid):
    return Path(f"/proc/{pid}").exists() and (Path(f"/proc/{pid}/stat").read_text().split(") ")[1][:1] if Path(f"/proc/{pid}/stat").exists() else "Z") not in ("Z", "X")


def home_of(directory, who):
    return Path(directory) / "accounts" / who if (Path(directory) / "accounts" / who).exists() else next((Path(directory)).glob(f"**/accounts/{who}"))
