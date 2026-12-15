"""Process rig: private X server, synthetic host and a candidate client."""

from __future__ import annotations

import atexit
import json
import os
import queue
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
FONT_PRIMARY = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
FONT_FALLBACK = "/usr/share/fonts/truetype/nanum/NanumSquare_acR.ttf"


def build_profile() -> str:
    value = os.environ.get("LICO_BUILD_PROFILE") or "release"
    if value not in ("gate", "release"):
        raise ValueError(f"unknown LICO_BUILD_PROFILE: {value!r}")
    return value


def candidate_command(name: str, sock: str) -> list[str]:
    build = Path(os.environ.get("LICO_BUILD_ROOT", REPO / "private" / "build"))
    if name == "a2":                                    # the product under its old name (`lico-candidate-a2` is a link to `lico`)
        return [str(build / "host_hostd" / build_profile() / "lico-candidate-a2"), "--socket", sock]
    raise ValueError(name)


def short_base(sub: str) -> Path:
    """An owner-only 0700 folder short enough for AF_UNIX sockets even when REPO is nested deeply."""
    candidate = REPO / "private" / sub
    if len(str(candidate)) <= 62:
        candidate.mkdir(mode=0o700, parents=True, exist_ok=True)
        return candidate
    uid_run = Path(f"/run/user/{os.getuid()}")
    root = (uid_run if uid_run.is_dir() else Path.home() / ".cache") / "lico-p"
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    os.chmod(root, 0o700)
    target = root / sub
    target.mkdir(mode=0o700, parents=True, exist_ok=True)
    return target


def _client_home() -> Path:
    """A private, persistent home for client processes (font caches survive between runs). The parallel runner gives each worker its own."""
    home = short_base("scratch") / ("clienthome" + (f"-{os.environ['LICO_WORKER']}" if os.environ.get("LICO_WORKER") else ""))
    for sub in ("", "config", "cache", "data", "run"):
        (home / sub).mkdir(mode=0o700, parents=True, exist_ok=True)
    os.chmod(home / "run", 0o700)
    return home


def session_rgb(session_id: str) -> int:
    return int(session_id[1:7], 16)


class Xvfb:
    """A private virtual X server (no compositor, software rendering)."""

    def __init__(self, geometry: str = "1200x800x24") -> None:
        read_end, write_end = os.pipe()
        self.proc = subprocess.Popen(
            ["Xvfb", "-displayfd", str(write_end), "-screen", "0", geometry, "-nolisten", "tcp", "-noreset"],
            pass_fds=(write_end,), stderr=subprocess.DEVNULL,
        )
        os.close(write_end)
        with os.fdopen(read_end) as handle:
            self.display = ":" + handle.readline().strip()
        atexit.register(self.stop)      # a run that dies still takes its own display with it

    def stop(self) -> None:
        if self.proc.poll() is None:
            self.proc.kill()
        self.proc.wait()


_POOL_LOCK = threading.Lock()
_POOLED_XVFB: Xvfb | None = None
_POOLED_BUSY = False
_POOL_ATEXIT = False


def _stop_pooled_xvfb() -> None:
    global _POOLED_XVFB, _POOLED_BUSY
    with _POOL_LOCK:
        xvfb = _POOLED_XVFB
        _POOLED_XVFB = None
        _POOLED_BUSY = False
    if xvfb is not None:
        xvfb.stop()


def acquire_xvfb(geometry: str = "1200x800x24") -> tuple[Xvfb, bool]:
    """Borrow the worker-local reusable Xvfb for standard 1200x800x24 runs, or start a dedicated one."""
    global _POOLED_XVFB, _POOLED_BUSY, _POOL_ATEXIT
    if geometry != "1200x800x24":
        return Xvfb(geometry), False
    with _POOL_LOCK:
        if _POOLED_BUSY:
            return Xvfb(geometry), False
        if _POOLED_XVFB is not None and _POOLED_XVFB.proc.poll() is None:
            _POOLED_BUSY = True
            return _POOLED_XVFB, True
        xvfb = Xvfb(geometry)
        _POOLED_XVFB = xvfb
        _POOLED_BUSY = True
        if not _POOL_ATEXIT:
            atexit.register(_stop_pooled_xvfb)
            _POOL_ATEXIT = True
        return xvfb, True


def release_xvfb(xvfb: Xvfb, pooled: bool, discard: bool = False) -> None:
    """Return a pooled Xvfb after cleaning X11 state, or stop it when unpooled/discarded."""
    global _POOLED_XVFB, _POOLED_BUSY
    if not pooled:
        xvfb.stop()
        return
    if discard or xvfb.proc.poll() is not None:
        with _POOL_LOCK:
            if _POOLED_XVFB is xvfb:
                _POOLED_XVFB = None
                _POOLED_BUSY = False
        xvfb.stop()
        return
    try:
        from .xpixel import cleanup_display

        cleanup_display(xvfb.display)
    except Exception:
        with _POOL_LOCK:
            if _POOLED_XVFB is xvfb:
                _POOLED_XVFB = None
                _POOLED_BUSY = False
        xvfb.stop()
        return
    with _POOL_LOCK:
        _POOLED_BUSY = False


HOST_BUILD = {"hostd": f"host_hostd/{build_profile()}/lico-host"}


def _host_rel(impl: str) -> str:
    return f"host_hostd/{build_profile()}/lico-host" if impl == "hostd" else HOST_BUILD[impl]


def _host_command(impl: str) -> list[str]:
    if impl == "oracle":
        return [sys.executable, "-B", "-m", "lico_host"]
    build = Path(os.environ.get("LICO_BUILD_ROOT", REPO / "private" / "build"))
    return [str(build / _host_rel(impl))]


def host_impls() -> list[str]:
    """The reference oracle plus every conformance candidate that has been built."""
    build = Path(os.environ.get("LICO_BUILD_ROOT", REPO / "private" / "build"))
    return ["oracle"] + [name for name in HOST_BUILD if (build / _host_rel(name)).exists()]


# When set, synthetic sessions produce UTF-8 text lines shaped like agent output (mixed scripts,
# ~110 bytes) and every transcript of 100 records or more becomes `history` lines long.
TEXT_WORKLOAD: dict | None = None


# When set, every measured host gets this many accounts (provider "claude") before the measurement starts.
ACCOUNTS = 0
# Extra command-line arguments for a client, by name (the shipped primary client runs its first view with --ui).
CLIENT_ARGS: dict[str, list[str]] = {}
# The display scale of the measured clients: the X screen is this many times larger and the toolkit is told the factor.
DISPLAY_SCALE = 1


def effective_history(history: int) -> int:
    return TEXT_WORKLOAD["history"] if TEXT_WORKLOAD and history >= 100 else history


def mixed_script_text() -> bool:
    """The standard --text workload: most of its lines hold a right-to-left word or a combining accent, which take the exact (old) font path."""
    return bool(TEXT_WORKLOAD) and TEXT_WORKLOAD.get("flag") is None


def output_kind() -> str:
    if not TEXT_WORKLOAD:
        return "synthetic bytes shown as hex"
    if mixed_script_text():
        return ("agent-shaped UTF-8 text lines, mixed-script (right-to-left words and combining accents on most lines: those lines take the exact font path; "
                "the noisy case is reported with this text and has no limit)")
    return "agent-shaped UTF-8 text lines, realistic (English, Korean, ideographs, symbols, emoji, code; no right-to-left or combining characters)"


# What a host started by a rig is told of the machine's memory (`LICO_MEMINFO`): half of 16 GiB is available. A host under test must not take the memory of the machine the tests run on for
# the memory of the machine it serves: under 20 percent available a window says so in its strip and in its list, and a test that reads them then fails for what other work on the machine
# does (M28-P09-S6c: two commits were refused for it). A test of the low-memory words names a file of its own.
MACHINE_TOTAL_KB = 16 * 1024 * 1024
MACHINE_AVAILABLE_KB = 8 * 1024 * 1024


def machine_memory_file(directory: str | Path) -> str:
    """Writes the file of the two figures above into `directory` and returns its path."""
    path = Path(directory) / "meminfo"
    path.write_text(f"MemTotal:       {MACHINE_TOTAL_KB} kB\nMemAvailable:   {MACHINE_AVAILABLE_KB} kB\n")
    return str(path)


class Host:
    def __init__(self, directory: str, sessions: int, producing: int, rate: float = 100.0,
                 history: int = 5000, retain: int = 2048, impl: str | None = None,
                 extra_args: list[str] | None = None, env_overrides: dict | None = None) -> None:
        impl = impl or os.environ.get("LICO_HOST_IMPL") or ("hostd" if "hostd" in host_impls() else "oracle")
        self.socket = os.path.join(directory, "host.sock")
        self.directory = directory
        env = dict(os.environ, PYTHONPATH=str(REPO / "src"), PYTHONDONTWRITEBYTECODE="1", LICO_NOTIFY_BIN="")
        # a test host never sees the real default homes of the provider programs (`~/.claude`, `~/.codex`): its own HOME is a private folder, and a test that wants
        # other homes says so in `env_overrides`
        env["HOME"] = str(Path(directory) / "home")
        env["LICO_MEMINFO"] = machine_memory_file(directory)        # nor the memory of the real machine (a test that wants another says so in `env_overrides`)
        for variable in ("CLAUDE_CONFIG_DIR", "CODEX_HOME"):
            env.pop(variable, None)
        extra_args = list(extra_args or [])
        if TEXT_WORKLOAD:
            extra_args += [TEXT_WORKLOAD.get("flag", "--text"), "--payload", str(TEXT_WORKLOAD["payload"])]
            history = effective_history(history)
            retain = max(retain, TEXT_WORKLOAD["history"] + 2000)   # the durable log really keeps the long transcripts
        self.proc = subprocess.Popen(
            [*_host_command(impl), "--socket", self.socket, "--sessions", str(sessions),
             "--producing", str(producing), "--rate", str(rate), "--history", str(history),
             "--retain", str(retain), *extra_args],
            stdout=subprocess.PIPE, stderr=open(os.path.join(directory, "host.err"), "wb"), text=True,
            env={k: v for k, v in {**env, **(env_overrides or {})}.items() if k != "PYTHONHOME"},
        )
        self.ready_line = self.proc.stdout.readline()
        ready = json.loads(self.ready_line)
        self.pid = ready["pid"]
        self.sessions: list[str] = ready["sessions"]
        self.http_port: int | None = ready.get("http_port")                 # the loopback port the host took, when it was asked for one with `--http-port auto`

    def stop(self) -> None:
        self.proc.kill()
        self.proc.wait()


class HostConn:
    """A plain protocol client (no GUI) for status and replay checks."""

    def __init__(self, path: str) -> None:
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.connect(path)
        self.reader = self.sock.makefile("r")

    def call(self, **request) -> dict:
        self.sock.sendall((json.dumps(request) + "\n").encode())
        return json.loads(self.reader.readline())

    def next_event(self) -> dict:
        return json.loads(self.reader.readline())

    def close(self) -> None:
        self.sock.close()


class Client:
    """A candidate GUI process driven over stdin; its JSON lines are queued."""

    def __init__(self, name: str, host_socket: str, display: str, wait_ready: bool = True,
                 extra_env: dict | None = None, extra_args: list[str] | None = None) -> None:
        home = _client_home()
        # an explicit environment: no inherited session bus, themes, input-method or user settings
        env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "LANG": os.environ.get("LANG", "C.UTF-8"),
               "DISPLAY": display, "HOME": str(home), "XDG_CONFIG_HOME": str(home / "config"),
               "XDG_CACHE_HOME": str(home / "cache"), "XDG_DATA_HOME": str(home / "data"),
               "XDG_RUNTIME_DIR": str(home / "run"), "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "1",
               # the one place a rig asks the window to print the text it is given (the `ime` events); the product window prints none
               "LICO_GUI_EVENTS": "1",
               **(extra_env or {})}
        if DISPLAY_SCALE != 1:
            env["WINIT_X11_SCALE_FACTOR"] = str(DISPLAY_SCALE)
        self.proc = subprocess.Popen(
            [*candidate_command(name, host_socket), *CLIENT_ARGS.get(name, []), *(extra_args or [])], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            text=True, env=env,
        )
        self.lines: queue.Queue[dict] = queue.Queue()
        threading.Thread(target=self._read, daemon=True).start()
        if wait_ready:
            self.expect("ready")

    def _read(self) -> None:
        for line in self.proc.stdout:
            try:
                self.lines.put(json.loads(line))
            except ValueError:
                pass

    def send(self, command: str) -> None:
        self.proc.stdin.write(command + "\n")
        self.proc.stdin.flush()

    def expect(self, ev: str, why: str | None = None, timeout: float = 20.0) -> dict:
        deadline = time.monotonic() + timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"no {ev}/{why} from client")
            message = self.lines.get(timeout=remaining)
            if message.get("ev") == ev and (why is None or message.get("why") == why):
                return message

    def state(self) -> dict:
        self.send("status")
        return self.expect("state", "status")

    def kill(self) -> None:
        self.proc.kill()
        self.proc.wait()

    def quit(self) -> None:
        if self.proc.poll() is None:
            self.send("quit")
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.kill()


def open_answers(state_folder: str | Path) -> None:
    """Seed `settings.json` in a host's state folder with `fold_answers: false` (a value that is there is kept), so that the window the test starts shows every block open. Call it before
    the host starts: a host reads its settings file once, at its start. (M25-P09: with the default the answers of agents and peers begin as pills, which a test of the text itself must not meet.)"""
    path = Path(state_folder) / "settings.json"
    try:
        have = json.loads(path.read_text()) if path.exists() else {}
    except ValueError:
        have = {}
    have.setdefault("fold_answers", False)
    path.write_text(json.dumps(have) + "\n")
    path.chmod(0o600)


def private_dir() -> tempfile.TemporaryDirectory:
    """A 0700 run directory short enough for AF_UNIX sockets."""
    base = short_base("runs")
    return tempfile.TemporaryDirectory(dir=base, prefix="run-")


def finished_lines(path: Path) -> list[str]:
    """The lines a simulator has finished writing to a file it is still writing: a long one is half there for a moment and is not yet a line, and the half
    can end inside a character, so the file is read as bytes and each finished line is decoded alone."""
    return [line.decode() for line in path.read_bytes().split(b"\n")[:-1]] if path.exists() else []


def files_under(*roots: Path) -> list[tuple[Path, bytes]]:
    """Every regular file below the roots (a root that is a file is read itself) with what it holds, for a folder a host is still writing into: the host writes its
    registry through a temporary file and renames it, so a file the walk lists can be gone at the read, and a file that is gone is not there to be read."""
    found = []
    for root in roots:
        for path in [Path(root), *Path(root).rglob("*")]:
            try:
                if path.is_file():
                    found.append((path, path.read_bytes()))
            except FileNotFoundError:
                pass
    return found
