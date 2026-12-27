"""What the tests share about the built program: where it is, a client of its socket, its durable log, and the two scenarios of a window that
dies and of a view that is switched in the middle of a Korean word."""

from __future__ import annotations

import json
import os
import socket
import struct
import subprocess
import time
from pathlib import Path

from .rig import REPO, Client, Host, Xvfb, private_dir


def build_profile() -> str:
    value = os.environ.get("LICO_BUILD_PROFILE") or "release"
    if value not in ("gate", "release"):
        raise ValueError(f"unknown LICO_BUILD_PROFILE: {value!r}")
    return value


BUILD = Path(os.environ.get("LICO_BUILD_ROOT", REPO / "private" / "build"))
HOSTD_DIR = BUILD / "host_hostd" / build_profile()
HOSTD = HOSTD_DIR / "lico-host"
LICO = HOSTD_DIR / "lico"
AGENT = HOSTD_DIR / "lico-synth-agent"


def link_roles() -> None:
    """The program is one file, `lico`; the measurement and test code starts a role by the name it is linked under
    (`lico-host`, `lico-cred`, `lico-candidate-a2`), which the program reads from its own argv[0]."""
    if not LICO.exists():
        return
    for role in ("lico-host", "lico-cred", "lico-candidate-a2"):
        path = HOSTD_DIR / role
        if path.is_symlink() and os.readlink(path) == "lico":
            continue
        path.unlink(missing_ok=True)
        path.symlink_to("lico")


link_roles()


class ProtoConn:
    """A v1 protocol client: replies are found among the events that may precede them."""

    def __init__(self, path: str, timeout: float = 10.0) -> None:
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.connect(path)
        self.sock.settimeout(timeout)
        self.buf = b""

    def send(self, **request) -> None:
        self.sock.sendall((json.dumps(request) + "\n").encode())

    def read(self) -> dict:
        while b"\n" not in self.buf:
            chunk = self.sock.recv(1 << 20)
            if not chunk:
                raise EOFError
            self.buf += chunk
        line, self.buf = self.buf.split(b"\n", 1)
        return json.loads(line)

    def call(self, **request) -> dict:
        self.send(**request)
        while True:
            message = self.read()
            if "ok" in message:
                return message

    def close(self) -> None:
        self.sock.close()


def start(directory: str, extra: list[str] | None = None, **kw) -> tuple[Host, Path]:
    """The owned host with its durable log in the run directory."""
    log = os.path.join(directory, "log")
    args = ["--log-dir", log, "--agent", str(AGENT)] + (extra or [])
    return Host(directory, extra_args=args, **kw), Path(log)


def read_log(log_dir: Path, session_id: str) -> list[tuple[int, bytes]]:
    """Parse one session's durable log straight from disk: (sequence, payload) in file order."""
    out = []
    for path in sorted(log_dir.glob(f"{session_id}.*.seg")):
        try:
            data = path.read_bytes()
        except FileNotFoundError:
            continue                                                    # the host dropped its oldest segment after the listing: the same as reading a moment later
        at = 0
        while at + 12 <= len(data):
            length, seq = struct.unpack_from("<IQ", data, at)
            if at + 12 + length > len(data):
                break
            out.append((seq, data[at + 12: at + 12 + length]))
            at += 12 + length
    return out


def echoes(log_dir: Path, session_id: str) -> list[str]:
    """Texts the synthetic agent echoed, read from the durable log (independent of the host)."""
    return [p[5:].decode() for _, p in read_log(log_dir, session_id) if p.startswith(b"echo ")]


def cli(host: Host, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run([str(LICO), "--socket", host.socket, *args], capture_output=True, text=True, timeout=20)


def _wait_until(check, timeout: float = 10.0, message: str = "condition not reached"):
    end = time.monotonic() + timeout
    delays = (0.005, 0.01, 0.02, 0.05)
    step = 0
    while time.monotonic() < end:
        value = check()
        if value:
            return value
        time.sleep(delays[min(step, len(delays) - 1)])
        step += 1
    raise TimeoutError(message)


# ------------------------------------------------------------------ scenarios
def gui_kill(name: str) -> dict:
    """A GUI killed with SIGKILL while the host works; then a new GUI attaches."""
    with private_dir() as directory:
        xvfb = Xvfb()
        host = None
        clients = []
        try:
            host, log = start(directory, sessions=1, producing=1, rate=100, history=0, retain=100000)
            sid = host.sessions[0]
            conn = ProtoConn(host.socket)
            agent_pid = conn.call(op="resources")["agents"][0]["pid"]
            first = Client(name, host.socket, xvfb.display)
            clients.append(first)
            first.send(f"show {sid}")
            first.expect("state", "subscribed")
            attached = _wait_until(
                lambda: (r := conn.call(op="resources")) and r["views"] == 1 and r["subscribers"] == 1 and first.state().get("view_resident") and r,
                timeout=10.0,
                message="first view did not attach",
            )
            before = conn.call(op="status")["sessions"][0]["seq"]
            first.kill()
            _wait_until(
                lambda: conn.call(op="resources")["views"] == 0 and conn.call(op="status")["sessions"][0]["seq"] - before >= 420,
                timeout=10.0,
                message="killed view did not detach and produce records",
            )
            detached = conn.call(op="resources")
            after = conn.call(op="status")["sessions"][0]["seq"]
            seqs = [s for s, _ in read_log(log, sid)]
            alive = True
            try:
                os.kill(agent_pid, 0)
            except OSError:
                alive = False
            second = Client(name, host.socket, xvfb.display)
            clients.append(second)
            second.send(f"show {sid}")
            second.expect("state", "subscribed")
            state = _wait_until(
                lambda: (st := second.state())
                and st.get("view_resident")
                and conn.call(op="resources")["views"] == 1
                and st["cursor"] >= conn.call(op="status")["sessions"][0]["seq"] - 3
                and st,
                timeout=10.0,
                message="restarted view did not become resident",
            )
            current = conn.call(op="status")["sessions"][0]["seq"]
            return {
                "views_attached": attached["views"], "subscribers_attached": attached["subscribers"],
                "views_after_kill": detached["views"], "subscribers_after_kill": detached["subscribers"],
                "agent_pid_unchanged": [a["pid"] for a in detached["agents"]] == [agent_pid],
                "agent_alive": alive, "records_while_gui_absent": after - before,
                "log_contiguous": seqs == list(range(len(seqs))), "log_records": len(seqs),
                "restarted_gaps": state["gaps"], "restarted_dups": state["dups"], "restarted_resyncs": state.get("resyncs", 0),
                "restarted_cursor": state["cursor"], "host_seq": current, "views_after_restart": conn.call(op="resources")["views"],
                "view_resident": state["view_resident"],
            }
        finally:
            for c in clients:
                if c.proc.poll() is None:
                    c.kill()
            if host:
                host.stop()
            xvfb.stop()


def view_switch(name: str) -> dict:
    """A view switched in the middle of a Korean composition, through a real input method."""
    from .ime import InputMethod, _focus_when_mapped

    def keys(display: str, *names: str) -> None:
        subprocess.run(["xdotool", "key", "--delay", "60", *names], env=dict(os.environ, DISPLAY=display), check=True)

    with private_dir() as directory:
        xvfb = Xvfb()
        host = method = client = None
        try:
            host, log = start(directory, sessions=2, producing=0, history=3)
            s1, s2 = host.sessions
            method = InputMethod(xvfb.display)
            client = Client(name, host.socket, xvfb.display, extra_env=method.client_env)
            client.send(f"show {s1}")
            client.expect("state", "subscribed")
            _wait_until(lambda: client.state().get("view_resident"), timeout=10.0, message="first view not resident")
            _focus_when_mapped(xvfb.display)
            time.sleep(0.15)
            keys(xvfb.display, "shift+space")
            time.sleep(0.15)
            keys(xvfb.display, "d", "k", "s", "s", "u", "d")      # 안 committed, 녕 composing
            time.sleep(0.2)
            client.send(f"show {s2}")                              # the switch, mid-composition
            client.expect("state", "subscribed")
            time.sleep(0.15)
            _focus_when_mapped(xvfb.display)
            time.sleep(0.15)
            keys(xvfb.display, "g", "k", "Return")                 # 하, sent from the second session
            _wait_until(lambda: echoes(log, s2) == ["하"], timeout=10.0, message="second session echo missing")
            client.send(f"show {s1}")
            client.expect("state", "subscribed")
            time.sleep(0.15)
            _focus_when_mapped(xvfb.display)
            time.sleep(0.15)
            keys(xvfb.display, "Return")                           # sends the restored draft of the first
            _wait_until(lambda: echoes(log, s1) == ["안녕"], timeout=10.0, message="first session echo missing")
            return {"first_session_inputs": echoes(log, s1), "second_session_inputs": echoes(log, s2),
                    "expected_first": ["안녕"], "expected_second": ["하"]}
        finally:
            if client and client.proc.poll() is None:
                client.kill()
            if method:
                method.stop()
            if host:
                host.stop()
            xvfb.stop()
