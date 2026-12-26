"""M31-P07g in the window: with the pointer on the name of a picture in the conversation the picture is shown beside the name, and only as long; a left click on the name opens the menu
of every file (M31-P17), which gives the file to the system's program, shows its folder or copies the path. A private Xvfb and the simulated agent, which says the message again."""

from __future__ import annotations

import subprocess
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.adapter_helpers import claude_args, new_claude, records, status_of, usual_umask, wait_for
from tests.test_clipboard_read import make_png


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
            above = 1 + int(bool(files["parent"]))  # the lines of a new session and of the parent folder
            assert names[files["cursor"] - above] == picture.name, "the list stands on the file"
