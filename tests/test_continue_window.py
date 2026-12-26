"""M25-P19b in the real window: `Continue in...` of the Session menu opens a screen of two pictures (the other two of Claude, agy and Codex), a click or the keys continue the conversation of the open
session in a new session of that program, and the strip of the new session says `Reading...` until the host has written what it saw, then `Continued` or `Not read`; `Send again` of the same menu
sends the same to the same new session. The three programs are the doubles of `src/host/adapters/*/simulator.py` (never the real ones); whether a real program uses the file well is the owner's gate
G3. With `LICO_M25_SCREENS` set the test also saves the screens as pictures there, for the owner's look."""

from __future__ import annotations

import os
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.gui_helpers import centre, menu_reveal
from tests.adapter_helpers import usual_umask, wait_for
from tests.domain_helpers import program_args
from tests.llm_fixtures import write_proc
from tests.ssh_rig_helpers import dual_chat_server

SCREENS = Path(os.environ["LICO_M25_SCREENS"]) if os.environ.get("LICO_M25_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        time.sleep(0.6)  # the picture is of the screen, which repaints a moment after the model changes
        w.png(SCREENS / name)


def row_centre(w: ProductWindow, sid: str) -> tuple[float, float]:
    return w.tab_body(sid)


def says(w: ProductWindow) -> str | None:
    return w.ui()["continue"]["says"]


def a_writer_session(folder: Path, made: dict):
    """A Claude session named `writer` in `folder` that has had one turn; it is made before the window opens."""
    def sessions(w):
        conn = Conn(w.socket)
        reply = conn.call(op="session.create", kind="claude", cwd=str(folder), name="writer")
        assert reply["ok"] == 1, reply
        made["id"] = reply["session"]
        said = conn.call(op="input", session=reply["session"], generation=reply["generation"], request_id="r-first", text="fix the build")
        assert said["ok"] == 1, said
    return sessions


def open_continue(w: ProductWindow, sid: str) -> dict:
    """The writer session is open and has its words on the screen; the Session menu's `Continue in...` is clicked. The screen the window says it shows."""
    wait_for(lambda: len(w.ui()["rows"]) == 1)
    w.click(*row_centre(w, sid))
    wait_for(lambda: any("echo: fix the build" in line for line in w.ui()["screen"]))
    w.click(*centre(w.ui()["menu"]["titles"][1]["rect"]))
    line = menu_reveal(w, 1, lambda label: label == "Continue in...")
    assert line["reason"] is None, line
    w.click(*centre(line["rect"]))
    return wait_for(lambda: (c := w.ui()["continue"]["screen"]) and all(t["rect"] for t in c["tiles"]) and c)


def test_the_session_menu_continues_the_conversation_in_another_program_and_the_strip_goes_from_reading_to_continued():
    with usual_umask(), private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        made: dict = {}
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=a_writer_session(folder, made)) as w:
            sid = made["id"]
            shown = open_continue(w, sid)
            assert w.ui()["panel"]["title"] == "Continue in" and shown["from"] == sid
            assert [t["provider"] for t in shown["tiles"]] == ["agy", "codex"], "the other two, in the order of the New session pictures"
            sides = {round(t["rect"][2] - t["rect"][0]) for t in shown["tiles"]}
            assert len(sides) == 1 and next(iter(sides)) >= 40, "pictures of one size, as the New session ones"
            assert shown["tiles"][0]["focus"] and not shown["tiles"][1]["focus"]
            shot(w, "continue_1_screen.png")
            w.key("ctrl+Return", "3")  # a key with Control is not this screen's, and 3 is no picture: nothing is asked
            assert w.ui()["continue"]["made"] == [] and w.ui()["continue"]["screen"] is not None
            w.key("Right", "Right", "Return")  # the arrows stop at the last picture, Codex, and Enter continues there
            c = wait_for(lambda: (c := w.ui()["continue"]) and c["made"] and c)
            new = c["made"][0]["new"]
            assert (c["made"][0]["from"], c["made"][0]["kind"]) == (sid, "codex") and new != sid
            wait_for(lambda: w.ui()["panel"] is None and len(w.ui()["rows"]) == 2)
            row = next(r for r in w.ui()["rows"] if r["session"] == new)
            assert row["provider"] == "codex" and row["display_name"] == "writer", row
            assert says(w) in ("Reading...", "Continued"), "the strip of the new session says what the host is doing"
            wait_for(lambda: says(w) == "Continued", timeout=30)
            shot(w, "continue_2_continued.png")
            assert w.ui()["continue"]["made"][0]["verdict"] == "yes"
            line = menu_reveal_line(w, "Send again")
            assert line["reason"] == "only a continuation that was not read can be sent again", line


def menu_reveal_line(w: ProductWindow, label: str) -> dict:
    w.click(*centre(w.ui()["menu"]["titles"][1]["rect"]))
    line = menu_reveal(w, 1, lambda text: text == label)
    w.key("Escape")
    wait_for(lambda: w.ui()["menu"]["open"] is None)
    return line


def test_a_program_that_did_not_open_the_file_is_not_read_and_send_again_sends_the_same_to_the_same_session():
    with usual_umask(), private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        made: dict = {}
        with ProductWindow(host_binary=LICO, host_args=program_args(directory, reads="no"), before_window=a_writer_session(folder, made)) as w:
            sid = made["id"]
            open_continue(w, sid)
            w.key("Return")  # the first picture, agy
            wait_for(lambda: len(w.ui()["rows"]) == 2)
            wait_for(lambda: says(w) == "Not read", timeout=30)
            shot(w, "continue_3_not_read.png")
            new = w.ui()["continue"]["made"][0]["new"]
            w.click(*centre(w.ui()["menu"]["titles"][1]["rect"]))
            line = menu_reveal(w, 1, lambda label: label == "Send again")
            assert line["reason"] is None, line
            w.click(*centre(line["rect"]))
            wait_for(lambda: len(w.ui()["continue"]["made"]) == 1 and says(w) in ("Reading...", "Not read"))
            wait_for(lambda: says(w) == "Not read", timeout=30)
            assert len(w.ui()["rows"]) == 2, "no third session was made"
            assert w.ui()["continue"]["made"][0]["new"] == new


def chat_point(w: ProductWindow) -> tuple[float, float]:
    """A point in the middle of the chat: right of the list, under the tabs, above the input box."""
    u = w.ui()
    return u["layout"]["list_w"] + 300.0, u["layout"]["chat_top"] + 150.0


def open_reset(w: ProductWindow, sid: str) -> dict:
    """The right mouse button in the chat of `sid`, the last line of the menu, and the dialog it opens."""
    wait_for(lambda: (u := w.ui())["selected"] == sid and u["panel"] is None and any(line.strip() for line in u["screen"]))
    w.click(*chat_point(w), button=3)
    menu = wait_for(lambda: (m := w.ui()["chatmenu"]) and m["open"] and m["rect"][2] > m["rect"][0] and m)
    assert menu["items"][-1]["label"] == "Reset session...", menu
    w.click(*centre(menu["items"][-1]["rect"]))
    return wait_for(lambda: (p := w.ui()["panel"]) and p["title"] == "Reset session" and p["body"] and p)


def test_one_line_of_the_chats_menu_opens_one_dialog_where_the_session_goes_on_in_another_program_or_a_local_model():
    with usual_umask(), private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        made: dict = {}
        server = dual_chat_server(("tiny-llama",), "it is taken over")
        write_proc(Path(directory) / "fake_proc", [{"port": server.port, "address": "127.0.0.1", "inode": 10}], {7: ("server-process", [10])})
        args = [*program_args(directory), "--llm-proc-root", str(Path(directory) / "fake_proc")]
        try:
            with ProductWindow(host_binary=LICO, host_args=args, before_window=a_writer_session(folder, made)) as w:
                conn = Conn(w.socket, timeout=30)
                w.click(*row_centre(w, made["id"]))
                wait_for(lambda: any("echo: fix the build" in line for line in w.ui()["screen"]))
                body = open_reset(w, made["id"])["body"]
                offered = [line.split()[0] for line in body if line[:2] == "  " and line[2:3].strip() and line[3:5] == "  "]
                assert offered == ["C", "E", "1", "2", "3", "X", "N"], body
                shot(w, "reset_1_dialog.png")
                w.key("1")                                                  # Codex
                moved = wait_for(lambda: (s := w.ui()["selected"]) != made["id"] and s, timeout=40)
                state = {s["session"]: s for s in conn.call(op="status")["sessions"]}
                assert (state[moved]["provider"], state[moved]["name"], state[made["id"]]["state"]) == ("codex", "writer", "disconnected"), state
                wait_for(lambda: [t["session"] for t in w.ui()["tabs"]["items"]] == [moved])
                wait_for(lambda: any("until now" in line or "new context" in line for line in w.ui()["screen"]), timeout=30)
                shot(w, "reset_2_in_codex.png")
                open_reset(w, moved)
                w.key("3")                                                  # a local model: which one is asked in the steps of a local session
                form = wait_for(lambda: (p := w.ui()["panel"]) and p.get("form") and p["form"]["scanned"] and p["form"]["servers"] and p)
                assert form["title"].startswith("Continue in a local LLM"), form["title"]
                shot(w, "reset_3_local.png")
                w.key("Return")
                wait_for(lambda: w.ui()["panel"]["form"]["focus"] == "Start")
                shot(w, "reset_4_local_model.png")
                w.key("Return")
                local = wait_for(lambda: (s := w.ui()["selected"]) not in (moved, made["id"]) and s, timeout=40)
                state = {s["session"]: s for s in conn.call(op="status")["sessions"]}
                assert (state[local]["provider"], state[local]["name"], state[moved]["state"]) == ("local", "writer", "disconnected"), state
                wait_for(lambda: any("it is taken over" in line for line in w.ui()["screen"]), timeout=30)
        finally:
            server.close()
