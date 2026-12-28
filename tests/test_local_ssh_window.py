"""Files dropped onto a chat of another computer. The other tests that were here are in `tests/stage/tests/all/far`."""
from __future__ import annotations
import base64
import os
import stat
import struct
from pathlib import Path
from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from lico_protocol import v1
from tests.domain_helpers import _make_remote_workbench_rig
from tests.gui_helpers import row_centre
from tests.adapter_helpers import usual_umask, wait_for
from tests.test_icon_toolbar_wizard import centre
from tests.test_clipboard_read import make_png
from tests.test_picture_paste import SCREENS, drag_onto, editor, picture_sent


def test_files_dropped_onto_a_chat_of_another_computer_are_copied_there_and_their_paths_go_into_its_box():
    """M29-P15: the files are copied to that computer and the paths of the copies go into the box; `ssh` is the stand-in that runs the command in a folder of this machine,
    and its temporary folder is one of the test's own."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        ssh_cfg, mock_ssh, remote_root = _make_remote_workbench_rig(root)
        tmp = remote_root / "gpu-box" / "tmp"
        notes, data = root / "my notes.txt", root / "data.bin"
        notes.write_text("read me\n", encoding="utf-8")
        data.write_bytes(os.urandom(5_000_000))
        uris = f"file://{directory}/my%20notes.txt\r\nfile://{data}\r\n".encode()
        ids = []

        def setup(win):
            c = Conn(win.socket)
            account = c.call(op="account.create", provider="claude", label="Far", ssh_host="gpu-box")["account"]
            made = c.call(op="session.create", kind="claude", account=account, cwd="~/projects/experiment")
            assert made["ok"] == 1, made
            ids.append(made["session"])

        with ProductWindow(host_binary=LICO, host_args=["--ssh", str(mock_ssh), "--ssh-config", str(ssh_cfg)], before_window=setup) as w:
            conn, far = Conn(w.socket), ids[0]
            # the operation: an answer of the protocol's shape, and nothing but absolute paths of a session
            placed = conn.call(op="files.place", session=far, paths=[str(notes)])
            assert placed["ok"] == 1 and v1.validate_response("files.place", placed) == [], placed
            assert v1.validate_request("files.place", {"op": "files.place", "session": far, "paths": [str(notes)]}) == []
            for wrong in ([], ["notes.txt"], [str(notes)] * 33):
                assert conn.call(op="files.place", session=far, paths=wrong)["error"] == "bad_request", len(wrong)
            assert conn.call(op="files.place", session=far, paths=[directory])["error"] == "file_not_regular"
            # M29-P19: the strip shows the tabs of the place on the left, and another computer is one place whatever folder of it is listed: the person picks that computer and its conversation is there
            wait_for(lambda: w.ui()["rows"] or None)
            assert far not in [t["session"] for t in w.settled()["tabs"]["items"]], "a conversation of another computer is no tab among the folders of this one"
            w.click(*centre(wait_for(lambda: w.ui()["sidebar"]["host_rect"])))
            popup = wait_for(lambda: (s := w.ui()["sidebar"]) and s["host_popup_open"] and s["host_items"] and s)
            w.click(*centre(next(i for i in popup["host_items"] if i["host"] == "gpu-box")["rect"]))
            there = wait_for(lambda: (u := w.ui()) and u["sidebar"]["ssh_host"] == "gpu-box" and u["sidebar"]["loading"] is None and u["tabs"]["folder"]["workspace"] == "gpu-box:" and u)
            assert there["sidebar"]["cwd"] != "~/projects/experiment", "the left side lists the home of that computer, not the folder of the conversation"
            # the drop
            w.click(*row_centre(w, far))
            wait_for(lambda: w.ui()["drag"]["takes"] or None)
            assert drag_onto(w, {"text/uri-list": uris}) == ["end"]
            text = wait_for(lambda: editor(w)["text"] or None)
            made = [d for d in tmp.iterdir() if d != Path(placed["paths"][0]).parent]
            assert len(made) == 1 and text == f"'{made[0]}/my notes.txt' {made[0]}/data.bin ", (text, made)
            assert (made[0] / "my notes.txt").read_text(encoding="utf-8") == "read me\n" and (made[0] / "data.bin").read_bytes() == data.read_bytes()
            assert stat.S_IMODE(made[0].stat().st_mode) == 0o700 and stat.S_IMODE((made[0] / "data.bin").stat().st_mode) == 0o600
            if SCREENS:
                SCREENS.mkdir(parents=True, exist_ok=True)
                w.png(SCREENS / "copied_there.png")
            # one picture over 3 MiB: a smaller copy of it is the chip, and the program on the other computer gets its bytes
            big, _ = make_png(1300, 1000, noise=True)
            assert len(big) > 3 * 1024 * 1024
            (root / "big.png").write_bytes(big)
            assert drag_onto(w, {"text/uri-list": f"file://{root / 'big.png'}\r\n".encode()}) == ["end"]
            chip = wait_for(lambda: editor(w)["picture"])
            assert (chip["width"], chip["height"]) == (1024, 788) and chip["bytes"] <= 3 * 1024 * 1024, chip
            assert editor(w)["chip"] == f"[picture {(chip['bytes'] + 512) // 1024} KiB, 1024x788, made smaller] - Esc removes it" and editor(w)["note"] is None and editor(w)["text"] == text
            w.key("Return")
            sent = wait_for(lambda: picture_sent(remote_root / "gpu-box" / "user_home" / "claude_received.txt") or None)[0]["message"]["content"]
            png = base64.b64decode(sent[0]["source"]["data"], validate=True)
            assert sent[0]["source"]["media_type"] == "image/png" and len(png) == chip["bytes"] and png[16:24] == struct.pack(">II", 1024, 788)
            assert sent[1]["text"].strip() == text.strip() and wait_for(lambda: editor(w)["text"] == "" or None)
            # the computer answers no more: the reason under the box, and nothing in the box
            home = remote_root / "gpu-box" / "user_home"
            home.rename(home.with_name("gone"))
            assert drag_onto(w, {"text/uri-list": uris}) == ["end"]
            assert wait_for(lambda: editor(w)["note"]) == "Not copied: gpu-box did not answer." and editor(w)["text"] == ""
