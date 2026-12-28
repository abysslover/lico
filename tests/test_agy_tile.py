"""M23-P04c and M25-P05: the `agy` picture of New session, in the real window. The window's PATH of these tests is `/usr/bin:/bin` and the home is the run's own, so whether `agy` is found is the
test's to decide: a script named `agy` is put where the test wants it. Since M25-P05 the picture starts a session of Lico's, and the host of the window runs the simulator of `agy acp` as its `agy`
(the script on the PATH is only what the window looks for before it lets the picture be chosen)."""

from __future__ import annotations

import os
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.gui_helpers import centre, menu_click
from tests.test_agy_session import simulator_args, started_as
from tests.adapter_helpers import usual_umask, wait_for
from tests.test_pin_codex_agy import agy_starts
from tests.terminal_tab_helpers import new_session_button, rig, shot, walk_into_inner

FAKE = '#!/bin/sh\necho "agy-up $# args in $(pwd)"\nsleep 60\n'


def fake_agy(folder: Path, body: str = FAKE, mode: int = 0o755) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    program = folder / "agy"
    program.write_text(body)
    program.chmod(mode)
    return program


def tiles(w: ProductWindow) -> list[dict]:
    """The pictures of the first step of New session, once they are drawn."""
    new_session_button(w)
    return wait_for(lambda: (p := w.ui()["panel"]) and p["form"] and p["form"]["tiles"] and all(t["rect"] for t in p["form"]["tiles"]) and p["form"]["tiles"])


def agy_tile(w: ProductWindow) -> dict:
    return next(t for t in tiles(w) if t["provider"] == "agy")


def test_the_agy_picture_is_second_and_starts_a_session_that_asks_in_the_folder_on_the_left_with_no_terminal_and_no_account_step():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        project = root.resolve() / "project"
        project.mkdir()
        fake_agy(root / "bin")

        def before(w: ProductWindow) -> None:
            assert Conn(w.socket).call(op="settings.set", last_cwd=str(project), last_view="files")["ok"] == 1

        received = root / "agy_received.txt"
        with ProductWindow(**rig(root, path_prefix=str(root / "bin"), before_window=before, host_args=simulator_args(received))) as w:
            all_tiles = tiles(w)
            assert [t["provider"] for t in all_tiles] == ["claude", "agy", "codex", "local"], "the owner's order without Terminal (OD-226 B): Claude, agy, Codex, Local LLM"
            assert [t["word"] for t in all_tiles][1] == "agy" and all_tiles[1]["icon"] == "agy" and all_tiles[1]["enabled"] is True, all_tiles[1]
            sides = {(round(t["rect"][2] - t["rect"][0]), round(t["rect"][3] - t["rect"][1])) for t in all_tiles}
            assert len(sides) == 1 and next(iter(sides))[0] >= 40, "four squares of one size"
            assert w.ui()["panel"]["form"]["focus"] == "Pick(3)", "no account: Local LLM has the focus at first, never agy (it is no provider of a session)"
            assert "agy is not installed" not in "\n".join(w.ui()["panel"]["body"]), "found: nothing grey is said of it"
            # the pictures are their own: Right wraps from Local LLM (Pick(3)) to Claude (Pick(0)), while agy and Local LLM stay lit and distinct
            w.key("Right")
            wait_for(lambda: w.ui()["panel"]["form"]["focus"] == "Pick(0)")
            data, width, _ = w.gray()

            def inside(tile: dict) -> list:
                x0, y0 = int(tile["rect"][0]) + 8, int(tile["rect"][1]) + 8
                return [data[(y0 + j) * width + x0:(y0 + j) * width + x0 + 64] for j in range(64)]

            assert inside(all_tiles[1]) != inside(all_tiles[3]), "the agy picture is not the Local LLM one"
            assert any(any(v > 150 for v in row) for row in inside(all_tiles[1])), "and it is drawn (lit)"
            shot(w, "11_new_session_five_icons.png")
            w.click(*centre(all_tiles[1]["rect"]))
            started = wait_for(lambda: (u := w.ui()) and u["panel"] is None and len(u["rows"]) == 1 and u)
            assert w.ui()["terminal"]["tabs"] == [] and Conn(w.socket).call(op="terminal.list")["terminals"] == [], "no terminal: a session of Lico's"
            [made] = Conn(w.socket).call(op="status")["sessions"]
            assert made["provider"] == "agy" and made["mode"] == "auto", "every request is answered with the one-shot yes (the owner's default of 2026-11-26), and the program's own skip flag is still not passed"
            assert started["selected"] == made["session"], "the new session is the one shown"
            first = wait_for(lambda: started_as(received))[0]
            assert os.path.realpath(first["cwd"]) == str(project), "the folder Directories is on, as the Terminal picture does"
            assert first["argv"][-2:] == ["acp", "--disable-telemetry"] and "--dangerously-skip-permissions" not in first["argv"]
            tab_of = wait_for(lambda: next((t for t in w.ui()["tabs"]["items"] if t["session"] == made["session"]), None))
            assert tab_of["picture"] == "agy", "the tab says it is agy's (not Codex's) by its picture: " + tab_of["picture"]
            bar = wait_for(lambda: (t := w.ui()["telemetry"]) and t["shown"] and t["status_text"] and t)
            assert "agy" not in bar["status_text"] and "account" not in bar["status_text"], "the tab has its picture, and no account of Lico's is named: " + bar["status_text"]
            wait_for(lambda: w.ui()["telemetry"]["model_text"] == "gemini-4-neon-high")       # the model the program names on session/new (the simulator's) is the one the strip shows
            shot(w, "12_agy_started_from_new_session.png")


def test_agy_starts_in_the_folder_the_left_lists_after_a_walk_into_a_subfolder():
    """The owner's report (2026-11-20): the folder agy ran in had nothing to do with the work directory. The simulator's first line says where it ran. (M27-P04: the Home row that made the scope Home
    is gone, and a session of the Bots place would be a second start of the simulator, so this test walks into the subfolder and no longer sets the scope; the terminal test keeps the Home scope.)"""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        project = root.resolve() / "project"
        (project / "inner").mkdir(parents=True)
        fake_agy(root / "bin")

        def before(w: ProductWindow) -> None:
            assert Conn(w.socket).call(op="settings.set", last_cwd=str(project), last_view="start")["ok"] == 1

        received = root / "agy_received.txt"
        with ProductWindow(**rig(root, path_prefix=str(root / "bin"), before_window=before, host_args=simulator_args(received))) as w:
            listed = walk_into_inner(w, project)
            w.click(*centre(agy_tile(w)["rect"]))
            wait_for(lambda: (u := w.ui()) and u["panel"] is None and len(u["rows"]) == 1)
            first = wait_for(lambda: started_as(received))[0]
            assert os.path.realpath(first["cwd"]) == str(listed), "the folder the left lists, not the one kept (" + str(project) + "): " + first["cwd"]


def test_agy_in_the_home_bin_is_found_and_a_file_that_cannot_run_is_not_and_a_grey_picture_says_why_and_opens_nothing():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        fake_agy(root / "bin", "not a program\n", 0o644)   # on the PATH, but not executable
        (root / "bin2").mkdir()
        (root / "bin2" / "agy").mkdir()                     # and a folder of that name
        with ProductWindow(**rig(root, path_prefix=f"{root / 'bin'}:{root / 'bin2'}")) as w:
            home = Path(w.directory) / "home"
            grey = agy_tile(w)
            assert grey["enabled"] is False, "a file that is not executable and a folder are no program"
            assert "agy is not installed on this machine" in "\n".join(w.ui()["panel"]["body"])
            w.click(*centre(grey["rect"]))
            wait_for(lambda: w.ui()["panel"]["form"]["focus"] == "Pick(1)")
            assert w.ui()["terminal"]["tabs"] == [] and w.ui()["rows"] == [] and w.ui()["panel"]["form"]["wizard"]["page"] == 0, "nothing opens"
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            # `agy` installs itself in the person's ~/.local/bin, which a launcher's PATH may not have: it is looked for there too, each time New session opens
            fake_agy(home / ".local" / "bin")
            assert agy_tile(w)["enabled"] is True
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            (home / ".local" / "bin" / "agy").unlink()
            assert agy_tile(w)["enabled"] is False, "and again grey when it is gone"


def bot_tiles(w: ProductWindow) -> list[dict]:
    """The pictures of the first step of New Bot session (Session > New Bot session, Ctrl+Shift+N), once they are drawn. M27-P04: the robot of the toolbar makes the Bot of the folder on the left, so the
    global Bot of these tests is asked for by the menu line that is still there."""
    w.proc.stdin.write("load\n")
    w.proc.stdin.flush()
    wait_for(lambda: (x := w.ui()) and x["toolbar"]["shown"] and x["toolbar"]["buttons"][0]["rect"])
    menu_click(w, 1, "New Bot session")
    return wait_for(lambda: (p := w.ui()["panel"]) and p["form"] and p["form"]["tiles"] and all(t["rect"] for t in p["form"]["tiles"]) and p["form"]["tiles"])


def test_the_agy_picture_of_new_bot_session_starts_in_the_bots_place_and_its_tab_has_the_pin_switch_that_puts_it_in_the_folder_on_the_left():
    """The owner's report (2026-12-01, M25-P38): no tab of agy had the pin switch. The switch is on the tabs of the Bots place and of the pinned Bots, and an agy session could never be in the Bots place:
    the picture started it in the folder on the left also when the wizard was the Bot session's (the robot, Ctrl+Shift+N), which the pictures of Claude and Codex answer with no folder. The program is the
    simulator of `agy acp`; the folder on the left is the project, so a start in it would show in the simulator's first line."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        project = root.resolve() / "project"
        project.mkdir()
        fake_agy(root / "bin")

        def before(w: ProductWindow) -> None:
            assert Conn(w.socket).call(op="settings.set", last_cwd=str(project), last_view="files")["ok"] == 1

        received = root / "agy_received.txt"
        with ProductWindow(**rig(root, path_prefix=str(root / "bin"), before_window=before, host_args=simulator_args(received))) as w:
            pictures = bot_tiles(w)
            assert pictures[1]["provider"] == "agy" and pictures[1]["enabled"] is True, pictures[1]
            wait_for(lambda: w.ui()["sidebar"]["cwd"] == str(project))
            w.click(*centre(pictures[1]["rect"]))
            wait_for(lambda: (u := w.ui()) and u["panel"] is None and len(u["rows"]) == 1)
            [made] = Conn(w.socket).call(op="status")["sessions"]
            assert made["provider"] == "agy" and made.get("cwd") in (None, "") and made["scratch"] is True, ("a session of the Bots place: no folder", made)
            first = wait_for(lambda: started_as(received))[0]
            assert os.path.realpath(first["cwd"]) != str(project), "a workspace of the host's own, not the folder on the left: " + first["cwd"]
            tab = wait_for(lambda: next((t for t in w.ui()["tabs"]["items"] if t["session"] == made["session"] and t["rect"]), None))
            assert tab["switch_rect"] is not None and tab["pinned"] is False, ("the tab of the Bots place carries the switch, off", tab)
            shot(w, "13_agy_bot_session_has_the_switch.png")
            w.click(*centre(w.tab(made["session"])["switch_rect"]))
            pinned = wait_for(lambda: next((s for s in Conn(w.socket).call(op="status")["sessions"] if s["session"] == made["session"] and s.get("bot")), None), timeout=30)
            assert os.path.realpath(pinned["cwd"]) == str(project), "pinned in the folder the left side shows"
            moved = wait_for(lambda: len(agy_starts(directory)) == 2 and agy_starts(directory)[1], timeout=20)
            assert os.path.realpath(moved["cwd"]) == str(project) and not [r for r in moved["requests"] if r.get("method") == "session/new"], "the program runs in the folder with the same conversation"
            wait_for(lambda: next((t for t in w.ui()["tabs"]["items"] if t["session"] == made["session"] and t["pinned"] is True), None), timeout=30)
