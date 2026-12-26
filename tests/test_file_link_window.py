"""M24-P11e in the window: a file name in the conversation that is really there is underlined under the pointer and a click opens it in the file viewer (at its line when the name carries
one), a web page in the browser (M31-P07k); a folder opens as a list; a name that is not there is no link; a click elsewhere keeps the meaning it had. A private Xvfb and the simulated agent, which says the message again."""

from __future__ import annotations

import os
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.adapter_helpers import new_claude, records, status_of
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import claude_args
from tests.test_browser_tab import fake_engine


def test_a_name_that_is_there_is_underlined_under_the_pointer_and_a_click_opens_it():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        notes, sub, gone, blob = root / "notes.txt", root / "sub", root / "gone.txt", root / "blob.bin"
        page, opened, opener = root / "page.html", root / "opened.txt", root / "opener.sh"
        page.write_text("<!doctype html><h1>Hello</h1>\n")
        opener.write_text(f"#!/bin/sh\nprintf '%s' \"$1\" > {opened}\n")
        opener.chmod(0o755)
        notes.write_text("".join(f"row {n}\n" for n in range(1, 61)))
        sub.mkdir()
        (sub / "inner.txt").write_text("inner\n")
        blob.write_bytes(bytes([0, 1, 2, 3, 255, 254] * 20))
        log_dir = root / "logs"
        args, _received = claude_args(root)
        made: dict[str, object] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            acc = account(conn, "Work", "claude")
            sid, gen = new_claude(conn, account=acc, mode="auto", name="links")
            # (the simulated agent shows a message up to some 200 characters: one message for the three names and one for the fourth)
            for n, text in enumerate([f"see {notes}:12 and {sub} and {gone} please", f"and {blob} and {page} and {page}:1 please"], 1):
                assert conn.call(op="input", session=sid, generation=gen, request_id=f"q{n}", text=text)["ok"] == 1
                wait_for(lambda: status_of(conn, sid)["activity"] == "idle" and records(log_dir, sid).count("[turn completed]") >= n)
            made.update(sid=sid)

        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(log_dir)], env_extra={"LICO_OPEN_CMD": str(opener)}, before_window=setup) as w:
            sid = str(made["sid"])
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            u0 = wait_for(lambda: (u := w.ui()) and len(u["tabs"]["items"]) == 1 and u)
            tab0 = u0["tabs"]["items"][0]
            w.click(*w.tab_body(tab0["session"]))
            u = wait_for(lambda: (x := w.ui())["selected"] == sid and len(x["links"]["names"]) >= 12 and x)
            assert u["links"]["armed"] and u["links"]["hover"] is None, "a name is found in the text, and nothing is hovered while the pointer is elsewhere"

            def last(path: Path, line: int | None = None) -> dict:
                found = [n for n in w.ui()["links"]["names"] if n["name"] == str(path) and (line is None or n["line"] == line)]
                assert len(found) == 2, f"the message and the agent's reply both name {path}: {found}"
                return found[-1]

            def middle(n: dict) -> tuple[float, float]:
                r = n["rect"]
                return r[0] + 4.0, (r[1] + r[3]) / 2.0

            def choose(n: dict, label: str, button: int = 1) -> None:
                w.click(*middle(n), button=button)
                menu = wait_for(lambda: (m := w.ui()["chatmenu"]) and m["open"] and m["items"][0]["rect"] and m)
                assert [i["label"] for i in menu["items"]] == ["Open file", "Open folder", "Copy path"]
                assert not (w.ui()["panel"] or {}).get("open"), "nothing opens before a line is chosen"
                if os.environ.get("LICO_M25_SCREENS"):
                    w.png(Path(os.environ["LICO_M25_SCREENS"]) / "file_menu.png")
                r = next(i["rect"] for i in menu["items"] if i["label"] == label)
                w.click((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)

            assert last(notes)["line"] == 12 and last(gone)["line"] is None

            # a name that is not there is no link, though it is found in the text
            w.move(*middle(last(gone)))
            assert w.ui()["links"]["hover"] is None, "a name of a file that does not exist is not underlined"

            # the file: the pointer over it underlines it, from the name's first glyph to its last, one pixel row under the text
            w.move(*middle(last(notes)))
            hover = wait_for(lambda: (x := w.ui()["links"]["hover"]) and x)
            assert (hover["name"], hover["kind"], hover["line"]) == (str(notes), "file", 12), hover
            rect, under = last(notes)["rect"], hover["underline"][0]
            assert abs(under[0] - rect[0]) <= 1 and abs(under[2] - rect[2]) <= 1 and rect[1] < under[1] < rect[3], (under, rect)

            # the folder: a link as well
            w.move(*middle(last(sub)))
            hover = wait_for(lambda: (x := w.ui()["links"]["hover"]) and x)
            assert (hover["name"], hover["kind"]) == (str(sub), "folder"), hover

            # a click on the file asks what to open (M31-P17); the file opens in the viewer, from its line 12
            choose(last(notes), "Open file")

            def viewer(mode: str):
                return lambda: (p := w.ui()["panel"]) and p.get("open") and p["files"] and p["files"]["mode"] == mode and p["files"]

            files = wait_for(viewer("preview"))
            assert files["preview"]["path"] == str(notes.resolve()) and files["preview"]["lines_total"] == 60 and files["preview"]["top"] == 11, files["preview"]
            assert w.ui()["links"]["hover"] is None, "the hover goes with the conversation"

            # back to the conversation, and a click on the folder opens its list
            w.key("Escape")
            u = wait_for(lambda: (x := w.ui()) and not (x["panel"] or {}).get("open") and len(x["links"]["names"]) >= 12 and x)
            w.click(*middle(last(sub)))
            files = wait_for(viewer("dir"))
            assert files["cwd"] == str(sub.resolve()) and [e["name"] for e in files["entries"]] == ["inner.txt"], files
            w.key("Escape")
            wait_for(lambda: (x := w.ui()) and not (x["panel"] or {}).get("open") and len(x["links"]["names"]) >= 12)

            # the folder of a file, by the right button: its list, on the file
            choose(last(blob), "Open folder", button=3)
            files = wait_for(viewer("dir"))
            above = 1 + int(bool(files["parent"]))  # the lines of a new session and of the parent folder
            assert files["cwd"] == str(root.resolve()) and files["entries"][files["cursor"] - above]["name"] == blob.name, files
            w.key("Escape")
            wait_for(lambda: (x := w.ui()) and not (x["panel"] or {}).get("open") and len(x["links"]["names"]) >= 12)

            # a file that is not text opens in the viewer too, which says so; nothing is handed to a program of the system
            choose(last(blob), "Open file")
            files = wait_for(viewer("preview"))
            assert files["preview"]["path"] == str(blob.resolve()) and files["preview"]["binary"] is True, files["preview"]
            w.key("Escape")
            wait_for(lambda: (x := w.ui()) and not (x["panel"] or {}).get("open") and len(x["links"]["names"]) >= 12)

            # a web page is handed to the person's browser and the conversation stays; with a line number it is text at that line
            choose(min((n for n in w.ui()["links"]["names"] if n["name"] == str(page) and n["line"] is None), key=lambda n: n["rect"][1]), "Open file")
            wait_for(lambda: opened.exists() and opened.read_text() == str(page))
            assert not (w.ui()["panel"] or {}).get("open"), "no viewer lies over the conversation"
            choose(last(page, 1), "Open file")
            assert wait_for(viewer("preview"))["preview"]["path"] == str(page.resolve())
            w.key("Escape")
            wait_for(lambda: (x := w.ui()) and not (x["panel"] or {}).get("open") and len(x["links"]["names"]) >= 12)

            # a click on the same line away from the name is the block's, as before
            rect = last(notes)["rect"]
            beside = (rect[2] + 12.0, (rect[1] + rect[3]) / 2.0)  # a space after the name, on the same row of the same line
            w.move(*beside)
            assert w.ui()["links"]["hover"] is None, "the pointer is not over a name"
            w.click(*beside)
            after = wait_for(lambda: (x := w.ui()) and x["selection"] and x)
            assert not (after["panel"] or {}).get("open"), "no viewer for a click that is not on a name"


def test_a_web_address_with_a_title_opens_in_a_browser_tab_of_the_window():
    """M31-P09 (the owner's words of 2026-12-26): `[title] (http://localhost:8888/...)` was no link, and what opened, opened outside of Lico where no session can read it."""
    page = "http://localhost:8888/report"
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        opened, opener, log_dir = root / "opened.txt", root / "opener.sh", root / "logs"
        opener.write_text(f"#!/bin/sh\nprintf '%s' \"$1\" > {opened}\n")
        opener.chmod(0o755)
        args, _received = claude_args(root)
        made: dict[str, object] = {}

        def setup(w: ProductWindow) -> None:
            fake_engine(w)
            conn = Conn(w.socket)
            sid, gen = new_claude(conn, account=account(conn, "Work", "claude"), mode="auto", name="links")
            assert conn.call(op="input", session=sid, generation=gen, request_id="q1", text=f"[My report] ({page}) is ready")["ok"] == 1
            wait_for(lambda: status_of(conn, sid)["activity"] == "idle" and "[turn completed]" in records(log_dir, sid))
            made.update(sid=sid)

        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(log_dir)], env_extra={"LICO_OPEN_CMD": str(opener)}, before_window=setup) as w:
            sid, conn = str(made["sid"]), Conn(w.socket)
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()

            def address() -> tuple[float, float]:
                if w.ui()["selected"] != sid:  # (two clicks on a tab in a row are the change of its name)
                    w.click(*w.tab_body(sid))
                u = wait_for(lambda: (x := w.ui())["selected"] == sid and [n for n in x["links"]["names"] if n["name"] == page] and x)
                r = [n for n in u["links"]["names"] if n["name"] == page][-1]["rect"]
                return r[0] - 40.0, (r[1] + r[3]) / 2.0  # over the title, left of the address

            w.move(*address())
            hover = wait_for(lambda: (x := w.ui()["links"]["hover"]) and x)
            assert (hover["name"], hover["kind"]) == (page, "web"), hover
            if os.environ.get("LICO_M25_SCREENS"):
                w.png(Path(os.environ["LICO_M25_SCREENS"]) / "web_link.png")

            # the right button: both browsers, and the address
            w.click(*address(), button=3)
            menu = wait_for(lambda: (m := w.ui()["chatmenu"]) and m["open"] and m["items"][0]["rect"] and m)
            assert [i["label"] for i in menu["items"]] == ["Open in Lico", "Open in your own browser", "Copy address"]
            if os.environ.get("LICO_M25_SCREENS"):
                w.png(Path(os.environ["LICO_M25_SCREENS"]) / "web_menu.png")
            r = menu["items"][1]["rect"]
            w.click((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
            wait_for(lambda: opened.exists() and opened.read_text() == page)
            assert conn.call(op="browser.list")["tabs"] == [], "and no tab of Lico"

            # the left button asks too (M31-P18); in Lico: a tab for this machine's services, which is in front; the second time the same tab is shown again
            for _ in range(2):
                w.click(*address())
                menu = wait_for(lambda: (m := w.ui()["chatmenu"]) and m["open"] and m["items"][0]["rect"] and m)
                r = menu["items"][0]["rect"]
                w.click((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
                wait_for(lambda: (b := w.ui()["browser"])["shown"] and b["active"])
                tabs = conn.call(op="browser.list")["tabs"]
                assert [(t["local"], t["url"]) for t in tabs] == [(True, page)], tabs


def test_a_file_that_an_answer_names_by_a_title_is_shown_as_the_title_and_opens_with_a_click():
    """M31-P13 (the owner's words of 2026-12-26, of the answers of agy): `[index.html](file:///...)` was a long address in the text, and nothing said that it can be opened."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        page, notes, opened, opener, log_dir = root / "index.html", root / "notes.md", root / "opened.txt", root / "opener.sh", root / "logs"
        page.write_text("<!doctype html><h1>Hello</h1>\n")
        notes.write_text("one\ntwo\n")
        opener.write_text(f"#!/bin/sh\nprintf '%s' \"$1\" > {opened}\n")
        opener.chmod(0o755)
        args, _received = claude_args(root)
        made: dict[str, object] = {}
        lines = [f"- **page**: [index.html](file://{page})", f"- **notes**: [the notes](file://{notes})", f"- [lost](file://{root}/lost.png)"]

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            sid, gen = new_claude(conn, account=account(conn, "Work", "claude"), mode="auto", name="titles")
            for n, text in enumerate(lines, 1):
                assert conn.call(op="input", session=sid, generation=gen, request_id=f"q{n}", text=text)["ok"] == 1
                wait_for(lambda: status_of(conn, sid)["activity"] == "idle" and records(log_dir, sid).count("[turn completed]") >= n)
            made.update(sid=sid)

        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(log_dir)], env_extra={"LICO_OPEN_CMD": str(opener)}, before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            wait_for(lambda: (u := w.ui()) and len(u["tabs"]["items"]) == 1)
            w.click(*w.tab_body(made["sid"]))
            titles = lambda: {n["title"]: n for n in w.ui()["links"]["names"] if n.get("title")}
            found = wait_for(lambda: (t := titles()) and len(t) == 3 and t)
            assert {t: n["name"] for t, n in found.items()} == {"index.html": str(page), "the notes": str(notes), "lost": f"{root}/lost.png"}
            middle = lambda title: ((r := titles()[title]["rect"])[0] + 4.0, (r[1] + r[3]) / 2.0)

            def open_file(title: str) -> None:
                w.click(*middle(title))
                r = wait_for(lambda: (m := w.ui()["chatmenu"]) and m["open"] and m["items"][0]["rect"])
                w.click((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)

            open_file("index.html")
            wait_for(lambda: opened.exists() and opened.read_text() == str(page))
            w.click(*middle("lost"))
            wait_for(lambda: f"There is no file at {root}/lost.png" in w.ui()["header"])
            open_file("the notes")
            files = wait_for(lambda: (p := w.ui()["panel"]) and p.get("open") and p["files"] and p["files"]["mode"] == "preview" and p["files"])
            assert files["preview"]["path"] == str(notes.resolve())
            if shot := os.environ.get("LICO_SHOT"):
                w.key("Escape")
                wait_for(lambda: len(titles()) == 3)
                w.png(Path(shot))
