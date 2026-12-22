"""A product window (`lico gui`) on a private virtual display, looked at through its pixels.

Everything started here is stopped here and nothing else is touched: the host is found through the window's own socket and ended by its own
pid, never by name; the virtual display is stopped on every path.
"""

from __future__ import annotations

import json
import os
import queue
import shutil
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

from . import keyboard
from .p02 import LICO, ProtoConn
from .rig import REPO, Xvfb, acquire_xvfb, machine_memory_file, open_answers, private_dir, release_xvfb, short_base
from .xpixel import PixelReader

TEXT_X = 334          # the main area starts right of the session list (LIST_W 330 in gui/ui.rs)
GRAY_THRESHOLD = 140  # text is light on a near-black background
_POLL_DELAYS = (0.005, 0.01, 0.02, 0.03)
_ORIG_XVFB = Xvfb


def settled_account(ui, socket: str, upto: float = 10.0) -> dict:
    """The account of a window (`ui()` asks it) once what it has drawn is what the host at `socket` says now: every session it lists has the state,
    the activity and the time of the last activity that the host says at that moment, and no frame is owed for a list it took (a list that changes
    nothing leaves none). The place of a tab or of a row is read from this account and from no earlier one: a tab that is opened, closed or pinned
    moves the ones after it, and the window learns of it by a list that comes when it comes, so a place read before that list is the place of
    another tab after it (seen 8 times in 60 runs of one test, 2026-12-12, when the order still followed the activity). Since M29-P17 nothing a
    session says moves a tab."""
    conn = ProtoConn(socket, timeout=10)
    try:
        end = time.monotonic() + upto
        step = 0
        while True:
            said = {s["session"]: (s.get("state", ""), s.get("activity", ""), max(s.get("last_active_at", 0), s.get("state_at", 0)))
                    for s in conn.call(op="status")["sessions"] if isinstance(s.get("provider"), str)}
            account = ui()
            rows = {r["session"]: (r["state"], r["activity"], r["last_active_at"]) for r in account["rows"]}
            frame = account["frame"]
            if frame["listings"] > 0 and frame["listing_drawn"] >= frame["listing_wanted"] and rows == said:
                return account
            if time.monotonic() >= end:
                raise TimeoutError(f"the window did not draw what the host says: lists {frame['listings']}, a frame wanted for {frame['listing_wanted']}, drawn after {frame['listing_drawn']}, "
                                   f"differing {sorted(k for k in set(rows) | set(said) if rows.get(k) != said.get(k))}")
            time.sleep(_POLL_DELAYS[min(step, len(_POLL_DELAYS) - 1)])
            step += 1
    finally:
        conn.close()


def settled_tab(ui, socket: str, session: str, upto: float = 10.0) -> dict:
    """The tab of a session in the settled account of a window, waited for when it is not there yet."""
    end = time.monotonic() + upto
    step = 0
    while True:
        account = settled_account(ui, socket, upto)
        found = [t for t in account["tabs"]["items"] if t["session"] == session]
        if found:
            return found[0]
        if time.monotonic() >= end:
            raise TimeoutError(f"the settled window has no tab of {session}; the strip shows the tabs of {account['tabs'].get('folder', {}).get('workspace')!r}")
        time.sleep(_POLL_DELAYS[min(step, len(_POLL_DELAYS) - 1)])
        step += 1


def body_of(tab: dict) -> tuple[float, float]:
    """A point of a tab that selects it: between its left edge and its close button."""
    return (tab["rect"][0] + tab["close_rect"][0]) / 2.0, (tab["rect"][1] + tab["rect"][3]) / 2.0


class ProductWindow:
    def __init__(self, stdin_open: bool = True, ime: bool = False, host_binary: Path | None = None, host_sessions: int = 0,
                 path_prefix: str | None = None, before_window=None, env_extra: dict | None = None, host_args: list | None = None,
                 answers_folded: bool = False, geometry: str = "1200x800x24") -> None:
        # path_prefix: a directory put first on PATH of the host and the window (a stand-in for a provider program);
        # before_window(self): called once the first host is up and before the window starts; env_extra: more environment for both;
        # host_args: more arguments for the first host; answers_folded: keep the window's default (M25-P09: the answers of agents and peers begin folded) -- the tests of the other
        # features read the answers, so without `answers_folded=True` the host already starts expanded by default (`fold_answers: false`)
        self.answers_folded = answers_folded
        self.host_binary, self.host_sessions, self.old_host = host_binary, host_sessions, None
        self.path_prefix, self.before_window, self.env_extra, self.host_args = path_prefix, before_window, env_extra or {}, host_args or []
        self.stdin_open = stdin_open
        self.ime = ime
        self.geometry = geometry
        self._xvfb_pooled = False
        self._xvfb_released = False
        self._pixel_reader: PixelReader | None = None
        self._dir = self.xvfb = self.runtime = self.socket = self.method = self.proc = None   # what __enter__ has started so far: __exit__ ends that and nothing else

    def __enter__(self) -> "ProductWindow":
        try:
            self._start()
        except BaseException:             # a `with` does not call __exit__ when __enter__ raises: what was started is stopped here
            self.__exit__(*sys.exc_info())
            raise
        return self

    def _start(self) -> None:
        self._dir = private_dir()
        self.directory = self._dir.__enter__()
        if not self.ime and self.geometry == "1200x800x24" and Xvfb is _ORIG_XVFB:
            self.xvfb, self._xvfb_pooled = acquire_xvfb(self.geometry)
        else:
            self.xvfb, self._xvfb_pooled = Xvfb() if Xvfb is not _ORIG_XVFB else Xvfb(self.geometry), False
        self.runtime = short_base("rt") / Path(self.directory).name[-6:]   # a short path: a socket's path has a length limit
        self.runtime.mkdir(mode=0o700, parents=True, exist_ok=True)
        for name in ("home", "state"):
            (Path(self.directory) / name).mkdir(mode=0o700)
        self.env = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": str(Path(self.directory) / "home"), "XDG_RUNTIME_DIR": str(self.runtime),
                    "XDG_STATE_HOME": str(Path(self.directory) / "state"), "DISPLAY": self.xvfb.display,
                    "LICO_MEMINFO": machine_memory_file(self.directory),        # the host of this window is not told the memory of the real machine (`rig.machine_memory_file`)
                    **self.env_extra}
        if self.path_prefix:
            self.env["PATH"] = f"{self.path_prefix}:{self.env['PATH']}"
        self.socket = str(self.runtime / "lico" / "host.sock")
        self.old_pid = None
        if self.host_binary:              # a host started from another build, at the socket the window will look for
            self.start_host()
        if self.before_window:
            self.before_window(self)
        self.method = None
        if self.ime:                      # a private ibus with the Hangul engine, bound to this display
            from .ime import InputMethod

            self.method = InputMethod(self.xvfb.display)
            self.env = {**self.env, **self.method.client_env}
        self.proc = subprocess.Popen([str(LICO), "gui"], env=self.env, stdin=subprocess.PIPE if self.stdin_open else subprocess.DEVNULL,
                                     stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        self.events: queue.Queue = queue.Queue()
        threading.Thread(target=self._read, daemon=True).start()
        self._wait_ready()

    def start_host(self) -> None:
        """Starts the host of `host_binary` at the socket the window looks for (again after `stop_host`: it finds what the first one left)."""
        (self.runtime / "lico").mkdir(mode=0o700, exist_ok=True)
        self.old_host = subprocess.Popen([str(self.host_binary), "host", "--socket", self.socket, "--state-dir", str(Path(self.directory) / "state" / "lico"),
                                          "--sessions", str(self.host_sessions), "--producing", "0", *self.host_args], env=self.env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        self.old_pid = json.loads(self.old_host.stdout.readline())["pid"]

    def stop_host(self) -> None:
        """Ends that host the way a crash does (no goodbye), before the window starts: what it wrote stays for the next start."""
        self.old_host.kill()
        self.old_host.wait()
        self.old_pid = None

    def _answers_open(self) -> None:
        """Seed the settings file of the run with `fold_answers: false` (kept if a test wrote the file already), so that the conversation begins with every block open."""
        folders = [Path(self.directory) / "state" / "lico"]            # where the window's own host keeps its state
        if "--state-dir" in self.host_args[:-1]:                        # and where a host the test starts itself does
            folders.append(Path(self.host_args[self.host_args.index("--state-dir") + 1]))
        for state in folders:
            state.mkdir(mode=0o700, parents=True, exist_ok=True)
            open_answers(state)

    def _read(self) -> None:
        for line in self.proc.stdout:
            try:
                self.events.put(json.loads(line))
            except ValueError:
                pass

    def _wait_ready(self) -> None:
        end = time.monotonic() + 20
        while time.monotonic() < end:
            if self.proc.poll() is not None:
                return                    # it ended by itself: the caller's checks say so
            try:
                if self.events.get(timeout=0.5).get("ev") == "ready":
                    break
            except queue.Empty:
                pass
        if self.stdin_open:
            self._first_frame()
        else:
            time.sleep(0.5)
        if self.proc.poll() is not None:
            return
        from .ime import _focus      # no window manager here: the keyboard goes where the focus is put

        since = self.frames()
        try:
            _focus(self.xvfb.display)
        except subprocess.CalledProcessError:
            pass                          # a window manager that has not mapped the window yet (the M14 model with a delay): the window is not focusable at this moment
        self.settle(since, 0.4 if self.ime else 0.08)

    def alive(self) -> bool:
        return self.proc.poll() is None

    def frames(self) -> int:
        """How many frames the window has drawn so far (its own counter in the dump); 0 when its standard input is closed and it cannot be asked."""
        return self.ui()["frame"]["frames"] if self.stdin_open else 0

    def _first_frame(self, timeout: float = 5.0) -> None:
        end = time.monotonic() + timeout
        while time.monotonic() < end and self.alive() and self.frames() < 1:
            time.sleep(0.02)

    def settle(self, since: int, upto: float) -> bool:
        """Wait until the window has drawn after `since` frames and then drawn nothing for a moment (longer with an input method, whose answer comes
        from another process). `upto` is the bound and was the fixed pause that stood here: a key that changes nothing still costs it."""
        if not self.stdin_open:
            time.sleep(upto)
            return False
        quiet = 0.3 if self.ime else 0.04
        step = 0.03 if self.ime else 0.015
        end = time.monotonic() + upto
        last, changed = since, None
        while time.monotonic() < end:
            try:
                frames = self.frames()
            except (OSError, TimeoutError):
                return True              # the window ended (a quit key): nothing more to wait for
            if frames != last:
                last, changed = frames, time.monotonic()
            elif changed is not None and time.monotonic() - changed >= quiet:
                return True
            time.sleep(step)
        return last != since

    def key(self, *keys: str) -> None:
        since = self.frames()
        subprocess.run(["xdotool", "key", *keys], env=self.env, check=True)
        self.settle(since, 0.9 if self.ime else 0.20)

    def type_text(self, text: str) -> None:
        since = self.frames()
        keyboard.type_text(self.env, text, 40 if self.ime else 5)
        self.settle(since, 0.9 if self.ime else 0.20)

    def hold(self, key: str, seconds: float) -> None:
        since = self.frames()
        subprocess.run(["xdotool", "keydown", key], env=self.env, check=True)
        time.sleep(seconds)
        subprocess.run(["xdotool", "keyup", key], env=self.env, check=True)
        self.settle(since, 0.6)

    def bright_total(self) -> int:
        data, width, height = self.gray()
        return sum(1 for y in range(height) for x in range(TEXT_X, width) if data[y * width + x] > GRAY_THRESHOLD)

    def prompt_ink(self) -> int:
        """Lit pixels of the last line of text in the main area (the input line), above the hint line and the path bar (M14) at the bottom of the window."""
        data, width, height = self.gray()
        lit = [sum(1 for x in range(TEXT_X, width) if data[y * width + x] > GRAY_THRESHOLD) for y in range(22, height - 24 - 18)]
        end = max((i for i, n in enumerate(lit) if n), default=-1)
        start = end
        while start > 0 and lit[start - 1]:
            start -= 1
        return sum(lit[start:end + 1]) if end >= 0 else 0

    def window_id(self) -> str:
        """The product window: its title is `Lico`, then the version and the commit (the measurement client's title starts `Lico candidate`)."""
        return subprocess.run(["xdotool", "search", "--name", "^Lico( [0-9]|$)"], env=self.env, capture_output=True, text=True).stdout.split()[-1]

    def title(self) -> str:
        """The title of the window as the display server has it."""
        return subprocess.run(["xdotool", "getwindowname", self.window_id()], env=self.env, capture_output=True, text=True, check=True).stdout.strip()

    def click(self, x: float, y: float, button: int = 1, times: int = 1) -> None:
        wid = self.window_id()
        since = self.frames()
        click_args = ["click", str(button)] if times == 1 else ["click", "--repeat", str(times), "--delay", "80", str(button)]
        subprocess.run(["xdotool", "mousemove", "--window", wid, str(int(x)), str(int(y)), *click_args], env=self.env, check=True)
        self.settle(since, 0.7 if self.ime else 0.20)

    def move(self, x: float, y: float) -> None:
        """Put the pointer at (x, y) in the window without a click, and wait for the frame it causes."""
        wid = self.window_id()
        since = self.frames()
        subprocess.run(["xdotool", "mousemove", "--window", wid, str(int(x)), str(int(y))], env=self.env, check=True)
        self.settle(since, 0.7 if self.ime else 0.16)

    def ui(self) -> dict:
        self.proc.stdin.write("ui\n")
        self.proc.stdin.flush()
        end = time.monotonic() + 10
        while time.monotonic() < end:
            try:
                event = self.events.get(timeout=0.5)
            except queue.Empty:
                if self.proc.poll() is not None:
                    raise TimeoutError("the window ended before it answered")
                continue
            if event.get("ev") == "ui":
                return event
        raise TimeoutError("no ui dump")

    def settled(self, upto: float = 10.0) -> dict:
        """The window's own account once what it has drawn is what the host says now (see `settled_account`)."""
        return settled_account(self.ui, self.socket, upto)

    def tab(self, session: str, upto: float = 10.0) -> dict:
        """The tab of a session as the settled window drew it, waited for when it is not there yet: its `rect`, `close_rect` and the rest."""
        return settled_tab(self.ui, self.socket, session, upto)

    def tab_body(self, session: str, upto: float = 10.0) -> tuple[float, float]:
        """A point of a session's tab that selects it (between its left edge and its close button), in the settled window."""
        return body_of(self.tab(session, upto))

    def gray(self) -> tuple[bytes, int, int]:
        if self._pixel_reader is None:
            self._pixel_reader = PixelReader(self.xvfb.display)
        return self._pixel_reader.root_gray()

    def png(self, path: Path) -> None:
        subprocess.run(["import", "-window", "root", str(path)], env=self.env, check=True)

    def bright(self, x0: int, y0: int, x1: int, y1: int, threshold: int = GRAY_THRESHOLD) -> int:
        data, width, _ = self.gray()
        return sum(1 for y in range(y0, y1) for x in range(x0, x1) if data[y * width + x] > threshold)

    def text_rows(self) -> int:
        """How many 18-pixel text rows of the main area carry text."""
        data, width, height = self.gray()
        rows = 0
        for band in range(0, height, 18):
            lit = sum(1 for y in range(band, min(band + 18, height)) for x in range(TEXT_X, width) if data[y * width + x] > GRAY_THRESHOLD)
            rows += lit > 15
        return rows

    def corner_is_background(self) -> bool:
        """The product window draws no measurement marker at its corner. The markers are two solid 16-pixel squares there; what the product has in that corner is the first thing of its
        left column (the sidebar's tabs, with text) or the plain background, so a square is a marker when it is one solid colour that is not the window's background."""
        data, width, height = self.gray()
        ground = data[(height // 2) * width + width - 8]  # the right edge of the transcript area: the window's own background

        def marker(x0: int) -> bool:
            return len({data[y * width + x] for y in range(16) for x in range(x0, x0 + 16)}) == 1 and data[x0] != ground

        return not (marker(0) or marker(16))

    def __exit__(self, *exc) -> None:
        host_pid = None
        if self.socket:
            try:
                done = subprocess.run([str(LICO), "--socket", self.socket, "status"], env=self.env, capture_output=True, text=True, timeout=5)
                host_pid = json.loads(done.stdout).get("pid")
            except (OSError, ValueError, subprocess.TimeoutExpired):
                pass
        if self.proc:
            if self.alive():
                self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
        if host_pid and Path(f"/proc/{host_pid}").exists():
            try:
                os.kill(host_pid, signal.SIGTERM)      # the host this window started, by its pid, found through its own socket
            except OSError:
                pass
        if self.old_host and self.old_host.poll() is None:
            self.old_host.terminate()          # the one this window started, by its handle
        if self._pixel_reader:
            self._pixel_reader.close()
            self._pixel_reader = None
        if self.method:
            self.method.stop()
        if self.xvfb and not self._xvfb_released:
            self._xvfb_released = True
            release_xvfb(self.xvfb, self._xvfb_pooled, discard=bool(exc and exc[0] is not None))
        if self.runtime:
            shutil.rmtree(self.runtime, ignore_errors=True)
        if self._dir:
            self._dir.__exit__(None, None, None)


def capture_three(out: Path) -> dict:
    """Start, after Ctrl+N and after Ctrl+A, as PNG files plus what the window says it shows."""
    out.mkdir(parents=True, exist_ok=True)
    report = {}
    with ProductWindow() as w:
        w.png(out / "1_start.png")
        report["start"] = {"panel": w.ui()["panel"], "text_rows": w.text_rows()}
        w.key("ctrl+n")
        w.png(out / "2_after_ctrl_n.png")
        report["after_ctrl_n"] = {"panel": w.ui()["panel"], "text_rows": w.text_rows()}
        w.key("Escape")
        w.key("ctrl+a")
        w.png(out / "3_after_ctrl_a.png")
        report["after_ctrl_a"] = {"panel": w.ui()["panel"], "text_rows": w.text_rows()}
    (out / "captures.json").write_text(json.dumps(report, indent=1))
    return report


def capture_backspace(out: Path) -> dict:
    """The folder line of the new-session screen with `ab` typed, and after one Backspace."""
    out.mkdir(parents=True, exist_ok=True)
    with ProductWindow() as w:
        w.key("ctrl+n")
        w.type_text("ab")
        w.png(out / "4_typed_ab.png")
        before = w.ui()["panel"]["input"]
        w.key("BackSpace")
        w.png(out / "5_after_backspace.png")
        after = w.ui()["panel"]["input"]
    return {"typed": before, "after_backspace": after}


def capture_paste(out: Path) -> dict:
    """The folder line of the new-session screen after a paste from the clipboard."""
    out.mkdir(parents=True, exist_ok=True)
    with ProductWindow() as w:
        w.key("ctrl+n")
        subprocess.run(["xclip", "-selection", "clipboard", "-i"], input=b"Work account", env={"DISPLAY": w.xvfb.display, "PATH": "/usr/bin:/bin"},
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10)
        time.sleep(0.3)
        w.key("ctrl+v")
        w.png(out / "7_label_after_paste.png")
        return {"input": w.ui()["panel"]["input"]}
