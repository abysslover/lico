"""M17-P07: the browser tab in the window. The host's browser tabs (`browser.*`) run the FAKE engine of the system tests (`lico-fake-engine`, named in the owner's setting file of
a private state folder); no real site and no real name lookup is touched. A screenshot of each state is kept for the owner under `private/scratch/.../m17_p07_screens`."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import HOSTD_DIR, LICO, ProtoConn as Conn
from tests.adapter_helpers import wait_for

SCREENS = Path(os.environ.get("LICO_P07_SCREENS", "")) if os.environ.get("LICO_P07_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        w.png(SCREENS / name)


def fake_engine(w: ProductWindow) -> None:
    """The fake engine, in the shape of Moli, in a folder of the private home, named by the owner-only setting of the state folder (the host's state folder is `state/lico`)."""
    home, state = Path(w.directory) / "home", Path(w.directory) / "state" / "lico"
    engine = home / "engine"
    engine.mkdir(mode=0o700, parents=True, exist_ok=True)
    shutil.copy(HOSTD_DIR / "lico-fake-engine", engine / "moli")
    (engine / "moli").chmod(0o700)
    setting = state / "browser.json"
    setting.write_text(json.dumps({"engine_dir": str(engine)}))
    setting.chmod(0o600)


def centre(rect):
    return (rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0


def browser(w: ProductWindow) -> dict:
    return w.ui()["browser"]


def click_menu(w: ProductWindow, index: int, label: str) -> None:
    w.click(*centre(w.ui()["menu"]["titles"][index]["rect"]))
    items = wait_for(lambda: (m := w.ui()["menu"]) and m["open"] == index and m["items"] and m["items"])
    w.click(*centre(next(i for i in items if i["label"] == label)["rect"]))


def click_new_tab(w: ProductWindow, local: bool = False) -> None:
    """M22-P04: the tab row has no `+B` and `+BL`; the browser icon of the toolbar opens a tab, the Session menu opens one that keeps no history."""
    if local:
        click_menu(w, 4, "New local browser tab")  # M24-P04: on the menu `More`
    else:
        w.click(*centre(next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "new_browser")["rect"]))


def open_tab(w: ProductWindow, address: str, local: bool = False) -> str:
    click_new_tab(w, local)
    wait_for(lambda: browser(w)["prompt"] is not None and browser(w)["shown"])
    w.type_text(address)
    w.key("Return")
    return wait_for(lambda: browser(w)["active"])


def painted(w: ProductWindow, tab: str, minimum: int = 1) -> dict:
    return wait_for(lambda: (b := browser(w)) and next((t for t in b["tabs"] if t["id"] == tab and t["decoded"] and t["painted"] >= minimum), None))


def put_setting(w: ProductWindow, **keys) -> None:
    """The owner-only setting file of the private state folder: the fake engine's folder and the given keys. The host reads `browser_search` at each search, so a test may change it
    while the window runs."""
    setting = Path(w.directory) / "state" / "lico" / "browser.json"
    setting.write_text(json.dumps({"engine_dir": str(Path(w.directory) / "home" / "engine"), **keys}))
    setting.chmod(0o600)


def listed(conn: Conn, tab: str) -> dict:
    return next(r for r in conn.call(op="browser.list")["tabs"] if r["tab"] == tab)


def go_to(w: ProductWindow, text: str) -> None:
    """The bar of a tab that has a page: Ctrl+L gives it the keys, Ctrl+U clears it, Enter goes."""
    w.key("ctrl+l")
    w.key("ctrl+u")
    w.type_text(text)
    w.key("Return")


def no_auto_install(w: ProductWindow) -> None:
    """The owner's switch: with `{"auto_install": false}` a tab opened with no engine does not install it (this test must never download anything)."""
    setting = Path(w.directory) / "state" / "lico" / "browser.json"
    setting.write_text(json.dumps({"auto_install": False}))
    setting.chmod(0o600)


def input_log(w: ProductWindow) -> list[tuple[str, dict]]:
    """What reached the fake engine, in order (its log lives in the scratch folder of the engine's run)."""
    out = []
    for log in sorted((Path(w.directory) / "state" / "lico" / "browser").glob("scratch-*/input.log")):
        for line in log.read_text().splitlines():
            _, method, params = line.split(" ", 2)
            out.append((method, json.loads(params)))
    return out


def page_point(w: ProductWindow, dx: int, dy: int) -> tuple[int, int]:
    x, y, _, _ = browser(w)["rect"]
    return x + dx, y + dy


def centre_of(rect):
    return centre(rect)


def drag(w, x0, x1, y):
    """Press at x0, move to x1, release (the harness has click and move only): a selection by the mouse."""
    since = w.frames()
    wid = w.window_id()
    subprocess.run(["xdotool", "mousemove", "--window", wid, str(int(x0)), str(int(y)), "mousedown", "1", "mousemove", "--window", wid, str(int(x1)), str(int(y)), "mouseup", "1"], env=w.env, check=True)
    w.settle(since, 0.2)
