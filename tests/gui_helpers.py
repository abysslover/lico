"""Shared non-test GUI helpers for menu, window, client, and frame tests."""

from __future__ import annotations

import json
import os
import subprocess
import time

from lico_measure.captures import TEXT_X
from lico_measure.ime import _focus, _focus_when_mapped
from lico_measure.rig import Client
from lico_measure.xpixel import PixelReader
from tests.adapter_helpers import lines_of, wait_for

MORE = 4  # the menu `More` (M24-P04): File 0, Session 1, View 2, Help 3, More 4


def ui(client, until=None, timeout=15.0):
    """The client's own model of what it shows (asked for until it satisfies `until`)."""
    end = time.monotonic() + timeout
    while True:
        client.send("ui")
        state = client.expect("ui")
        if until is None or until(state):
            return state
        assert time.monotonic() < end, [(r["session"][:5], r["label"], r["state_text"], r["approvals"]) for r in state["rows"]]
        time.sleep(0.04)


def window_id(display):
    env = dict(os.environ, DISPLAY=display)
    return subprocess.run(["xdotool", "search", "--name", "Lico candidate"], env=env, capture_output=True, text=True).stdout.split()[-1]


def xdo(display, *args):
    subprocess.run(["xdotool", *args], env=dict(os.environ, DISPLAY=display), check=True)


def click(display, x, y, button=1, repeat=1):
    """One xdotool call whatever the count."""
    xdo(display, "mousemove", "--window", window_id(display), str(int(x)), str(int(y)), "click", *(["--repeat", str(repeat), "--delay", "30"] if repeat > 1 else []), str(button))


def files_spot(w, what, name=""):
    """The middle of a place of the files window (`back`, `up`, `crumb`, `heading`, `entry`, `ground`; of a file `back`, `shape`, `link`), as the last frame drew it."""
    r = wait_for(lambda: (p := w.ui()["panel"]) and p["files"] and next((s["rect"] for s in p["files"]["spots"] if (s["what"], s["name"]) == (what, name)), None))
    return (r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0


def open_entry(w, name):
    """Two clicks on an entry of the files window, as a person opens it."""
    w.click(*files_spot(w, "entry", name), times=2)


def responses(received):
    out = []
    for line in lines_of(received):
        if line.startswith("{") and json.loads(line).get("type") == "control_response":
            out.append(json.loads(line)["response"])
    return out


def start_client(host, display):
    client = Client("a2", host.socket, display, extra_args=["--ui"], extra_env={"LICO_NO_AUTO_OPEN": "1"})
    ui(client, lambda u: u["frame"]["frames"] >= 1)
    _focus_when_mapped(display)
    time.sleep(0.05)
    return client


def panel(w):
    return w.ui()["panel"]


def row_centre(w, sid):
    return w.tab_body(sid)


def settle_frames(client, quiet=0.08, limit=3.0):
    end, last, since = time.monotonic() + limit, None, time.monotonic()
    while time.monotonic() < end:
        frames = ui(client)["frame"]["frames"]
        if frames != last:
            last, since = frames, time.monotonic()
        elif time.monotonic() - since >= quiet:
            return
        time.sleep(0.02)


def client_on(host, display, *args):
    client = Client("a2", host.socket, display, extra_args=["--ui", *args], extra_env={"LICO_NO_AUTO_OPEN": "1"})
    ui(client, lambda u: u["frame"]["frames"] >= 1)
    _focus_when_mapped(display)
    settle_frames(client, quiet=0.05)
    return client


def show(client, sid, at_least):
    before = ui(client)["frame"]["frames"]
    client.send(f"show {sid}")
    client.expect("state", "subscribed")
    end = time.monotonic() + 15
    while True:
        client.send("lines")
        if len(client.expect("lines")["lines"]) >= at_least:
            break
        assert time.monotonic() < end
        time.sleep(0.04)
    if at_least > 0:
        ui(client, lambda u: u["frame"]["frames"] > before and u["frame"]["lines_shaped"] > 0)
    settle_frames(client, quiet=0.08)


def pixels(display):
    env = dict(os.environ, DISPLAY=display)
    return subprocess.run(["import", "-window", "root", "-depth", "8", "rgb:-"], env=env, capture_output=True, check=True).stdout


def without_total_line(shot, width=1200 * 3, list_w=TEXT_X - 4, lines=3, line_height=18):
    """The picture with the corner under the session list blanked."""
    pic = bytearray(shot)
    rows = len(pic) // width
    for y in range(rows - lines * line_height, rows):
        pic[y * width:y * width + list_w * 3] = bytes(list_w * 3)
    return bytes(pic)


def differing_rows(a, b, width=1200 * 3):
    a, b = without_total_line(a, width), without_total_line(b, width)
    return sorted({i // width for i in range(len(a)) if a[i] != b[i]})


def centre(rect):
    return (rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2


def item(m, text):
    return next(i for i in m["items"] if text in i["label"])


def drawn(u, which):
    m = u["menu"]
    return m["open"] == which and bool(m["items"]) and all(b["rect"] for b in m["titles"] + m["items"])


def click_at(display, x, y):
    click(display, x, y)
    time.sleep(0.35)


def menu_client(host, display, extra_args=None):
    args = ["--ui", "--menu"] + (list(extra_args) if extra_args else [])
    client = Client("a2", host.socket, display, extra_args=args, extra_env={"LICO_NO_AUTO_OPEN": "1"})
    time.sleep(0.6)
    _focus(display)
    time.sleep(0.2)
    return client


def reveal(read, press, matches):
    """M22-P04a: the menus are trees."""
    def found():
        m = read()
        return m and next((i for i in m["items"] if i["kind"] == "entry" and matches(i["label"])), None)

    wait_for(read)
    row = found()
    if row is not None:
        return row
    m = read()
    group = next(g["label"] for g in m["groups"] if any(matches(label) for label in g["entries"]))
    press(next(i for i in m["items"] if i["kind"] == "group" and i["label"] == group)["rect"])
    return wait_for(found)


def menu_reveal(w, index, matches):
    """`reveal` for a `ProductWindow` whose menu `index` is open."""
    def read():
        m = w.ui()["menu"]
        return m if m["open"] == index and m["items"] and all(b["rect"] for b in m["items"]) else None

    try:
        return reveal(read, lambda rect: w.click(*centre(rect)), matches)
    except StopIteration:
        w.key("Escape")
        wait_for(lambda: w.ui()["menu"]["open"] is None)
        w.click(*centre(w.ui()["menu"]["titles"][MORE]["rect"]))

        def read_more():
            m = w.ui()["menu"]
            return m if m["open"] == MORE and m["items"] and all(b["rect"] for b in m["items"]) else None

        return reveal(read_more, lambda rect: w.click(*centre(rect)), matches)


def client_reveal(client, display, index, text):
    """`reveal` for a window that a `Client` drives."""
    def read():
        m = ui(client)["menu"]
        return m if m["open"] == index and m["items"] and all(b["rect"] for b in m["items"]) else None

    try:
        return reveal(read, lambda rect: click_at(display, *centre(rect)), lambda label: text in label)
    except StopIteration:
        xdo(display, "key", "Escape")
        wait_for(lambda: ui(client)["menu"]["open"] is None)
        click_at(display, *centre(ui(client)["menu"]["titles"][MORE]["rect"]))

        def read_more():
            m = ui(client)["menu"]
            return m if m["open"] == MORE and m["items"] and all(b["rect"] for b in m["items"]) else None

        return reveal(read_more, lambda rect: click_at(display, *centre(rect)), lambda label: text in label)


def menu_entry(w, index, prefix, keep_open=False):
    """Opens menu `index` of a `ProductWindow` and returns the entry whose label starts with `prefix`."""
    entry = None
    for menu in dict.fromkeys([index, MORE]):
        w.click(*centre(w.ui()["menu"]["titles"][menu]["rect"]))
        try:
            entry = menu_reveal(w, menu, lambda label: label.startswith(prefix))
            break
        except StopIteration:
            w.key("Escape")
            wait_for(lambda: w.ui()["menu"]["open"] is None)
    if entry is None:
        raise AssertionError(f"no menu entry starts with {prefix!r}")
    if not keep_open:
        w.key("Escape")
        wait_for(lambda: w.ui()["menu"]["open"] is None)
    return entry


def menu_click(w, index, prefix):
    """Opens menu `index` and clicks the entry that starts with `prefix`."""
    w.click(*centre(menu_entry(w, index, prefix, keep_open=True)["rect"]))


def open_form(w):
    """Opens the one-page new-session form and returns its panel once open."""
    w.key("ctrl+shift+o")
    return wait_for(lambda: (p := w.ui()["panel"]) and p["form"] is not None and p["form"]["wizard"] is None and p)


def menu_click_when_enabled(w, index, prefix, timeout=10.0):
    """Clicks the menu entry that starts with `prefix` as soon as it can act."""
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        entry = menu_entry(w, index, prefix, keep_open=True)
        if entry["enabled"]:
            w.click(*centre(entry["rect"]))
            return entry
        w.key("Escape")
        wait_for(lambda: w.ui()["menu"]["open"] is None)
        time.sleep(0.1)
    raise AssertionError(f"the menu entry {prefix!r} never became enabled")


def last_in(folder, then=None, **more):
    """M29-P19: the strip shows the tabs of the folder on the left, so a test whose sessions are in `folder` starts its window where a person who works there left it (the host keeps that as
    `last_cwd`). `folder` may be a function of the window, for a folder made beside the host's own; `then` is what else is done before the window starts."""
    from pathlib import Path

    from lico_measure.p02 import ProtoConn

    def before(w):
        place = Path(folder(w) if callable(folder) else folder)
        place.mkdir(parents=True, exist_ok=True)
        said = ProtoConn(w.socket).call(op="settings.set", last_cwd=str(place), last_view="start", **more)
        assert said["ok"] == 1, said
        if then:
            then(w)

    return before


def side(w, folder=None):
    """The left side once it has listed `folder` (any folder when none is named)."""
    return wait_for(lambda: (s := w.ui()["sidebar"]) and s["loading"] is None and (folder is None or s["cwd"] == str(folder)) and s)


def walk(w, *names):
    """The person goes about in Directories: `..` is the line of the folder above, any other name a folder of the list. A touch on a line lists that folder."""
    for name in names:
        was = side(w)
        rect = was["parent_rect"] if name == ".." else wait_for(lambda: next((e["rect"] for e in w.ui()["sidebar"]["entries"] if e["name"] == name and e["rect"]), None))
        w.click(*centre(rect))
        wait_for(lambda: (s := w.ui()["sidebar"]) and s["loading"] is None and s["cwd"] != was["cwd"] and s)
    return side(w)
