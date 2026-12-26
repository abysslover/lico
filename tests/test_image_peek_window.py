"""M31-P07g in the window: with the pointer on the name of a picture in the conversation the picture is shown beside the name, and only as long; a left click on the name opens the menu
of every file (M31-P17), which gives the file to the system's program, shows its folder or copies the path. The same holds for a name in a decision card (M33-P02). A private Xvfb and the
simulated agent, which says the message again."""

from __future__ import annotations

import subprocess
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.adapter_helpers import claude_args, new_claude, records, status_of, usual_umask, wait_for
from tests.test_board_cli import repo_named
from tests.test_clipboard_read import make_png
from tests.test_decision_cards import OPTIONS, asked


def test_a_picture_is_shown_while_the_pointer_is_on_its_name_and_a_click_opens_the_menu_of_its_path():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        picture, odd, opened, opener = root / "shot.png", root / "odd.webp", root / "opened.txt", root / "opener.sh"
        picture.write_bytes(make_png(1600, 800)[0])
        odd.write_bytes(b"RIFF\0\0\0\0WEBPVP8X")
        opener.write_text(f"#!/bin/sh\nprintf '%s' \"$1\" > {opened}\n")
        opener.chmod(0o755)
        args, _received = claude_args(root)
        made: dict[str, str] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            sid, gen = new_claude(conn, account=account(conn, "Work", "claude"), mode="auto", name="pictures")
            assert conn.call(op="input", session=sid, generation=gen, request_id="q1", text=f"see {picture} and {odd} please")["ok"] == 1
            wait_for(lambda: status_of(conn, sid)["activity"] == "idle" and "[turn completed]" in records(root / "logs", sid))
            made["sid"] = sid

        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(root / "logs")], env_extra={"LICO_OPEN_CMD": str(opener)}, before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            w.click(*w.tab_body(made["sid"]))
            wait_for(lambda: len(w.ui()["links"]["names"]) >= 4)

            def middle(path: Path) -> tuple[float, float]:
                r = [n for n in w.ui()["links"]["names"] if n["name"] == str(path)][-1]["rect"]
                return r[0] + 4.0, (r[1] + r[3]) / 2.0

            at = middle(picture)
            w.move(*at)
            peek = wait_for(lambda: (p := w.ui()["links"]["peek"]) and p["rect"] and p)
            assert peek["path"] == str(picture) and peek["whole"] == [1600, 800] and peek["why"] is None, peek
            (wide, high), (x0, y0, x1, y1) = peek["shown"], peek["rect"]
            assert 100 < wide <= 1600 and abs(wide - 2 * high) <= 2, peek
            assert not (y0 <= at[1] <= y1) and x1 - x0 >= wide, "the popup holds the picture and leaves the name free"

            w.move(at[0], y0 + (y1 - y0) / 2.0)
            assert wait_for(lambda: (u := w.ui()["links"]) and u["peek"]["path"] != str(picture) and u), "the picture goes when the pointer leaves the name"

            w.move(*middle(odd))
            assert "cannot show" in wait_for(lambda: w.ui()["links"]["peek"]["why"])

            def menu_line(label: str) -> None:
                w.click(*middle(picture))
                menu = wait_for(lambda: (m := w.ui()["chatmenu"]) and m["open"] and m["rect"][2] > 0 and m)
                assert [i["label"] for i in menu["items"]] == ["Open file", "Open folder", "Copy path"]
                assert w.ui()["links"]["peek"]["rect"] is None, "the picture does not lie over its menu"
                r = next(i["rect"] for i in menu["items"] if i["label"] == label)
                w.click((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
                wait_for(lambda: not w.ui()["chatmenu"]["open"])

            menu_line("Copy path")
            paste = ["xclip", "-selection", "clipboard", "-o"]
            wait_for(lambda: subprocess.run(paste, env={"DISPLAY": w.xvfb.display, "PATH": "/usr/bin:/bin"}, capture_output=True, timeout=5).stdout == str(picture).encode())
            menu_line("Open file")
            wait_for(lambda: opened.exists() and opened.read_text() == str(picture))
            menu_line("Open folder")
            files = wait_for(lambda: (p := w.ui()["panel"]) and p.get("open") and p["files"] and p["files"]["entries"] and p["files"])
            assert files["cwd"] == str(root.resolve()), files["cwd"]
            names = [e["name"] for e in files["entries"]]
            assert names[files["cursor"]] == picture.name, "the list stands on the file"


def test_a_picture_named_in_a_decision_card_is_shown_while_the_pointer_is_on_any_row_of_its_path():
    """M33-P02 (the owner's words of 2026-12-26): the question of an agent names two pictures by their whole paths, which take more than one row."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        stills = root / ("a_folder_with_a_long_name_" * 3) / ("and_another_one_below_it_" * 2)
        stills.mkdir(parents=True)
        first, second = stills / "fast_bringB_622.png", stills / "s22_f0.png"
        for picture in (first, second):
            picture.write_bytes(make_png(1344, 768)[0])
            picture.chmod(0o600)
        args, _received = claude_args(root)
        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(root / "logs")]) as w:
            conn = Conn(w.socket)
            work = repo_named(w.directory, "repo")
            sid, _gen = new_claude(conn, account=account(conn, "Work", "claude"), mode="auto", name="director", cwd=str(work))
            tools = Path(w.directory) / "state" / "lico"
            wait_for(lambda: (tools / "tools" / f"{sid}.mcp.json").exists())
            asked(tools, sid, title="Which still?", body=f"Two stills:\n{first}\n{second}", options=OPTIONS, recommend="A. it is small", request_id="q1")
            wait_for(lambda: (p := w.ui()["panel"]) and p["dashboard"] and p["dashboard"]["solo"])
            for picture in (first, second):
                name = wait_for(lambda p=picture: next((n for n in w.ui()["links"]["names"] if n["name"] == str(p)), None))
                assert name["rows"] > 1 and not name["chooses"], name
                w.move(name["rect"][0] + 4.0, (name["rect"][1] + name["rect"][3]) / 2.0)
                peek = wait_for(lambda p=picture: (k := w.ui()["links"]["peek"]) and k["path"] == str(p) and k["rect"] and k)
                assert peek["whole"] == [1344, 768] and peek["why"] is None, peek
            w.click(name["rect"][0] + 4.0, (name["rect"][1] + name["rect"][3]) / 2.0)
            menu = wait_for(lambda: (m := w.ui()["chatmenu"]) and m["open"] and m["rect"][2] > 0 and m)
            r = next(i["rect"] for i in menu["items"] if i["label"] == "Open folder")
            w.click((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
            wait_for(lambda: (p := w.ui()["panel"]) and p["files"] and p["files"]["cwd"] == str(stills.resolve()))
            w.key("Escape")
            wait_for(lambda: (p := w.ui()["panel"]) and p["dashboard"] and p["dashboard"]["solo"], timeout=15), "the question comes back after the folder"
