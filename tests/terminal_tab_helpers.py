"""M23-P03: the terminal tab in the window, against a real host, a real shell on a real pty and a real window on a private Xvfb. The shell is `/bin/sh` with a prompt of its own (`lico$ `),
so the screen the window shows can be read from the window's dump (`terminal.lines`, the plain text of the grid). A screenshot of each state is kept for the owner under the folder named by
`LICO_P03_SCREENS`. What the Rust tests prove inside the window (the keys, the queue, the watch generation) is not repeated; here the doors are: the menu entry and the wizard open a tab, a key
typed in the window reaches the shell and what the shell prints comes back to the grid, the grid is the size of the pty, a selection is copied and a paste is typed, the history scrolls, and a
tab closes by its cross, by its key and by the shell's end."""

from __future__ import annotations

import os
import subprocess
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.gui_helpers import centre
from tests.adapter_helpers import usual_umask, wait_for

SCREENS = Path(os.environ["LICO_P03_SCREENS"]) if os.environ.get("LICO_P03_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        w.png(SCREENS / name)


def rig(root: Path, **more) -> dict:
    """The keywords of a window whose host runs `/bin/sh` with the prompt `lico$ ` (the shell reads the file named by `ENV`, the prompt is the one place the test does not leave to the person's rc files)."""
    rc = root / "rc"
    rc.write_text("PS1='lico$ '\nPS2='> '\n")
    return dict(host_binary=LICO, env_extra={"SHELL": "/bin/sh", "ENV": str(rc), "LANG": "C.UTF-8", **more.pop("env", {})}, **more)


def term(w: ProductWindow) -> dict:
    return w.ui()["terminal"]


def text(w: ProductWindow) -> str:
    return "\n".join(term(w)["lines"] or [])


def tab(w: ProductWindow, tab_id: str = "t1") -> dict:
    return next(t for t in term(w)["tabs"] if t["id"] == tab_id)


def open_by_menu(w: ProductWindow) -> dict:
    """A terminal is opened and shown (since `M24-P04` by the Terminal picture of New session: the line `Session > New terminal tab` is gone from the menu); returns the state once the shell has
    printed its prompt."""
    terminal_from_the_icon(w)
    return wait_for(lambda: (t := term(w)) and t["shown"] and "lico$" in "\n".join(t["lines"] or []) and t)


def run(w: ProductWindow, line: str, expect: str, timeout: float = 10.0) -> str:
    """Types a command line and waits until the screen says `expect`, which must not be in the command line itself (it is on the screen before its output); returns the screen."""
    assert expect not in line + "\n", "the command line itself would be taken for its output"
    w.type_text(line)
    w.key("Return")
    try:
        return wait_for(lambda: (s := text(w)) and expect in s and s, timeout)
    except AssertionError as missed:
        raise AssertionError(f"no {expect!r} within {timeout} s; the screen says: {text(w)!r}") from missed


def cell_point(w: ProductWindow, row: int, col: int) -> tuple[float, float]:
    """The middle of the cell (row, col) of the grid, in window pixels."""
    x, y, _, _ = term(w)["rect"]
    cw, ch = term(w)["cell"]
    return x + (col + 0.5) * cw, y + (row + 0.5) * ch


def drag(w: ProductWindow, start: tuple[float, float], end: tuple[float, float]) -> None:
    wid = w.window_id()
    since = w.frames()
    subprocess.run(["xdotool", "mousemove", "--window", wid, str(int(start[0])), str(int(start[1])), "mousedown", "1", "mousemove", "--window", wid, str(int(end[0] - 8)), str(int(end[1])),
                    "mousemove", "--window", wid, str(int(end[0])), str(int(end[1])), "mouseup", "1"], env=w.env, check=True)
    w.settle(since, 0.3)


def clipboard(w: ProductWindow) -> str:
    return subprocess.run(["xclip", "-selection", "clipboard", "-o"], env=w.env, capture_output=True, text=True, check=True).stdout


def set_clipboard(w: ProductWindow, value: str) -> None:
    subprocess.run(["xclip", "-selection", "clipboard"], env=w.env, input=value, text=True, check=True, timeout=5)


def new_session_button(w: ProductWindow) -> None:
    """The plus of the toolbar (Ctrl+N is the shell's while a terminal is shown)."""
    w.proc.stdin.write("load\n")
    w.proc.stdin.flush()
    wait_for(lambda: (x := w.ui()) and x["toolbar"]["shown"] and x["toolbar"]["buttons"][0]["rect"])
    w.click(*centre(next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "new_session")["rect"]))


def terminal_from_the_icon(w: ProductWindow) -> dict:
    """The toolbar's Open terminal icon (OD-226 B): one click opens a shell directly; returns the terminal's state when it is shown."""
    w.proc.stdin.write("load\n")
    w.proc.stdin.flush()
    wait_for(lambda: (x := w.ui()) and x["toolbar"]["shown"] and any(b["id"] == "new_terminal" and b["rect"] for b in x["toolbar"]["buttons"]))
    w.click(*centre(next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "new_terminal")["rect"]))
    return wait_for(lambda: (u := w.ui()) and u["panel"] is None and u["terminal"]["shown"] and u["terminal"]["tabs"] and u["terminal"])


def walk_into_inner(w: ProductWindow, project: Path) -> Path:
    """Walks Directories into `project/inner` and returns that folder (M27-P04: the Home row that made the scope Home is gone, so the scope is not touched here)."""
    side = wait_for(lambda: (s := w.ui()["sidebar"]) and s["cwd"] == str(project) and s["loading"] is None and any(e["name"] == "inner" and e["rect"] for e in s["entries"]) and s)
    w.click(*centre(next(e for e in side["entries"] if e["name"] == "inner")["rect"]))
    wait_for(lambda: (s := w.ui()["sidebar"]) and s["cwd"] == str(project / "inner") and s["loading"] is None)
    return project / "inner"
