"""M29-P02 in the window: `+ New session -> Local LLM -> Host` chooses an SSH host, discovers its OpenAI-compatible server over the mock SSH script (including wildcard `0.0.0.0` normalization), starts an SSH-tunneled Local LLM session asynchronously, sends a prompt, receives the streamed reply, and closes cleanly with zero leaked tunnel processes."""

from __future__ import annotations

import base64
import contextlib
import json
import os
import stat
import struct
import subprocess
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn, cli
from lico_measure.rig import private_dir
from lico_protocol import v1
from tests.domain_helpers import _make_remote_workbench_rig
from tests.ssh_rig_helpers import chat_of_a_first_lico, dual_chat_server as _dual_chat_server, dual_ssh_rig as _dual_ssh_rig, sse as _sse
from tests.gui_helpers import last_in, menu_reveal, panel, row_centre
from tests.test_workspace_restore import _GuiInstance
from tests.llm_fixtures import FakeServer, openai_models
from tests.adapter_helpers import usual_umask, wait_for
from tests.test_icon_toolbar_wizard import _boxes, _button, _ready, _step, centre, step_title
from tests.test_llm_discover_ssh import _tables
from tests.adapter_helpers import claude_args
from tests.test_clipboard_read import make_png
from tests.test_picture_paste import SCREENS, drag_onto, editor, picture_sent
from tests.test_words_window import open_screen, search, shot, shown


def _twenty_host_rig(root: Path, target_alias: str = "host-13") -> tuple[Path, Path]:
    _, mock = _dual_ssh_rig(root)
    cfg = root / "ssh_config"
    entries = [f"Host host-{i:02}\n  HostName 10.20.0.{10 + i}\n  User u{i}\n\n" for i in range(1, 20)]
    cfg.write_text("".join(entries))
    cfg.chmod(0o600)
    (root / "remote_hosts" / target_alias / "user_home").mkdir(parents=True, exist_ok=True)
    return cfg, mock


def _alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


def test_local_ssh_host_picker_scans_starts_tunneled_session_chats_and_closes():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        server = _dual_chat_server(("remote-llama",), "Remote SSH reply OK")
        try:
            cfg, mock = _dual_ssh_rig(root)
            remote_home = (root / "remote_hosts" / "gpu-box" / "user_home").resolve()
            _tables(root, None, [])
            _tables(root, "gpu-box", [server], ["0.0.0.0"])
            c_args, _ = claude_args(root)
            with ProductWindow(
                host_binary=LICO,
                host_args=[*c_args, "--llm-proc-root", str(root / "fake_proc"), "--ssh", str(mock), "--ssh-config", str(cfg), "--log-dir", str(root / "logs")],
                env_extra={"LANG": "C.UTF-8"},
            ) as w:
                conn = Conn(w.socket)
                _ready(w)
                w.click(*centre(_button(w, "new_session")["rect"]))
                first = _step(w, 0)
                w.click(*centre(first["form"]["tiles"][3]["rect"]))
                _step(w, 1)
                step2 = wait_for(lambda: (u := w.ui())["panel"]["form"]["scanned"] and u)
                assert step_title(step2["panel"]) == "New session - step 2 of 3 - Local LLM server"

                cards = {c["label"]: c for c in step2["panel"]["form"]["cards"] if c["label"]}
                host_items = cards["Host"]["items"]
                assert [i["text"] for i in host_items] == ["This machine", "ssh:gpu-box"], host_items
                w.click(*centre(host_items[1]["rect"]))

                remote_scanned = wait_for(lambda: (u := w.ui())["panel"]["form"]["local_host"] == "gpu-box" and u["panel"]["form"]["scanned"] and u["panel"]["form"]["servers"] and u)
                srv_card = next(c for c in remote_scanned["panel"]["form"]["cards"] if c["items"][0]["text"].startswith("127.0.0.1:"))
                assert "ssh:gpu-box" in srv_card["items"][0]["hint"], srv_card

                two = _boxes(w, 1)
                w.click(*centre(two["Next"]["items"][0]["rect"]))
                _step(w, 2)
                three = _boxes(w, 2)
                assert three["panel"]["form"]["local_host"] == "gpu-box"
                w.click(*centre(three["Start session"]["items"][0]["rect"]))

                opened = wait_for(lambda: (st := conn.call(op="status"))["sessions"] and st["sessions"][0])
                assert opened["provider"] == "local" and opened["ssh_host"] == "gpu-box" and opened["cwd"] == str(remote_home), opened
                wait_for(lambda: (u := w.ui()) and u["panel"] is None and u["selected"] == opened["session"])
                w.move(800.0, 400.0)
                bar = wait_for(lambda: (b := w.ui()["path_bar"]) and b["text"].startswith(f"ssh:gpu-box:{remote_home}") and b)
                assert "(local://ssh:gpu-box/127.0.0.1:" in bar["text"], bar

                w.type_text("hello tunnel")
                w.key("Return")
                wait_for(lambda: (u := w.ui()) and any("Remote SSH reply OK" in l for l in u["shown_lines"]))
                assert server.bodies, "expected /v1/chat/completions request body"
                sys_msg = server.bodies[0]["messages"][0]["content"]
                assert "gpu-box" in sys_msg and str(remote_home) in sys_msg, sys_msg
                tool_names = [t["function"]["name"] for t in server.bodies[0].get("tools", [])]
                assert "capture" not in tool_names and "computer" not in tool_names, tool_names

                wait_for(lambda: conn.call(op="session.close", session=opened["session"], generation=opened["generation"])["ok"] == 1)
                wait_for(lambda: any(s["session"] == opened["session"] and s["state"] == "disconnected" for s in conn.call(op="status")["sessions"]))

                pids = [int(p) for p in (root / "tunnel_pids.log").read_text().splitlines() if p.strip()]
                assert pids, "expected tunnel ssh process"
                wait_for(lambda: all(not _alive(p) for p in pids))
        finally:
            server.close()


def test_twenty_ssh_hosts_dropdown_overflow_chip_keyboard_scan_and_sidebar_context():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        routes = {
            **openai_models(("remote-llama",)),
            "/v1/chat/completions": ("200 OK", {"Content-Type": "text/event-stream"}, _sse("Host 13 reply OK")),
        }
        server = FakeServer(routes)
        try:
            cfg, mock = _twenty_host_rig(root, "host-13")
            _tables(root, None, [])
            _tables(root, "host-13", [server], ["0.0.0.0"])
            (root / "remote_hosts" / "host-14" / "user_home").mkdir(parents=True, exist_ok=True)
            _tables(root, "host-14", [])
            c_args, _ = claude_args(root)
            with ProductWindow(
                host_binary=LICO,
                host_args=[*c_args, "--llm-proc-root", str(root / "fake_proc"), "--ssh", str(mock), "--ssh-config", str(cfg), "--log-dir", str(root / "logs")],
                env_extra={"LANG": "C.UTF-8"},
            ) as w:
                conn = Conn(w.socket)
                w.proc.stdin.write("load\n")
                w.proc.stdin.flush()
                wait_for(lambda: (u := w.ui())["toolbar"]["shown"] and u["sidebar"]["shown"] and u["toolbar"]["buttons"][0]["rect"] and u)

                # 1. Open wizard -> Local LLM with 20 hosts: overflow shows `All (20) v`, PageDown selects host-13 cleanly and starts tunneled session.
                w.click(*centre(_button(w, "new_session")["rect"]))
                first = _step(w, 0)
                w.click(*centre(first["form"]["tiles"][3]["rect"]))
                _step(w, 1)
                step2 = wait_for(lambda: (u := w.ui())["panel"]["form"]["scanned"] and u["panel"]["form"]["host_popup"]["button_rect"] and u)

                w.click(*centre(step2["panel"]["form"]["host_popup"]["button_rect"]))
                popup = wait_for(lambda: (hp := w.ui()["panel"]["form"]["host_popup"])["open"] and hp["items"] and hp)
                assert len(popup["items"]) == 12
                w.key("Page_Down")
                scrolled = wait_for(lambda: (hp := w.ui()["panel"]["form"]["host_popup"]) and any(i["host"] == "host-13" for i in hp["items"]) and hp)
                item13 = next(i for i in scrolled["items"] if i["host"] == "host-13")
                w.click(*centre(item13["rect"]))

                remote_ready = wait_for(lambda: (u := w.ui())["panel"]["form"]["local_host"] == "host-13" and u["panel"]["form"]["scanned"] and u["panel"]["form"]["servers"] and u)
                host_card = next(c for c in remote_ready["panel"]["form"]["cards"] if c["label"] == "Host")
                chip13 = next(i for i in host_card["items"] if i["text"] == "ssh:host-13")
                assert chip13["chosen"] is True and chip13["rect"] is not None, chip13

                # Keyboard Right/Left on Field::Host automatically triggers llm.discover on the newly focused host.
                w.key("Right")
                moved_14 = wait_for(lambda: (u := w.ui())["panel"]["form"]["local_host"] == "host-14" and u["panel"]["form"]["scanned"] and u)
                assert moved_14["panel"]["form"]["servers"] == [], moved_14["panel"]["form"]
                w.key("Left")
                wait_for(lambda: (u := w.ui())["panel"]["form"]["local_host"] == "host-13" and u["panel"]["form"]["scanned"] and u["panel"]["form"]["servers"])

                # Clicking the discovered server card itself (even when already selected as server 0) advances straight to Step 3. It has a place once it is drawn, a frame after it is known.
                drawn = lambda: [i["rect"] for c in w.ui()["panel"]["form"]["cards"] for i in c["items"][:1] if i["text"].startswith("127.0.0.1:") and i["rect"]]
                w.click(*centre(wait_for(drawn)[0]))
                _step(w, 2)
                three = _boxes(w, 2)
                w.click(*centre(three["Start session"]["items"][0]["rect"]))
                opened = wait_for(lambda: (st := conn.call(op="status"))["sessions"] and st["sessions"][0])
                wait_for(lambda: (u := w.ui()) and u["panel"] is None and u["selected"] == opened["session"])
                w.type_text("hi 13")
                w.key("Return")
                wait_for(lambda: (u := w.ui()) and any("Host 13 reply OK" in l for l in u["shown_lines"]))
                wait_for(lambda: conn.call(op="session.close", session=opened["session"], generation=opened["generation"])["ok"] == 1)

                # 2. Switch left sidebar host to host-13: both Find Local LLM servers... and New session -> Local LLM inherit host-13.
                w.click(*centre(w.ui()["sidebar"]["host_rect"]))
                wait_for(lambda: w.ui()["sidebar"]["host_popup_open"] is True and w.ui()["sidebar"]["host_items"])
                w.key("Page_Down")
                sb_row = wait_for(lambda: next((i for i in w.ui()["sidebar"]["host_items"] if i["host"] == "host-13" and i["rect"]), None))
                w.click(*centre(sb_row["rect"]))
                wait_for(lambda: w.ui()["sidebar"]["ssh_host"] == "host-13")

                w.key("alt+s")
                w.click(*centre(menu_reveal(w, 1, lambda label: label == "Find Local LLM servers...")["rect"]))
                llm = wait_for(lambda: (d := w.ui()["sidebar"]["llm_find"]) and d["open"] and d["rects"]["host_btn"] and d)
                assert llm["host"] == "host-13", llm
                w.click(*centre(llm["rects"]["scan"]))
                done = wait_for(lambda: (d := w.ui()["sidebar"]["llm_find"]) and d["state"] == "done" and d)
                assert any("remote-llama" in r for r in done["rows"]), done
                w.click(*centre(done["rects"]["host_btn"]))
                wait_for(lambda: (d := w.ui()["sidebar"]["llm_find"]) and d["host_popup_open"] and d["rects"]["host_items"])
                w.key("Page_Up")
                local_rect = wait_for(lambda: next((i["rect"] for i in w.ui()["sidebar"]["llm_find"]["rects"]["host_items"] if i["host"] is None), None))
                w.click(*centre(local_rect))
                switched = wait_for(lambda: (d := w.ui()["sidebar"]["llm_find"]) and d["host"] is None and d["host_popup_open"] is False and d)
                assert switched["state"] == "idle", switched
                w.key("Escape")
                wait_for(lambda: w.ui()["sidebar"]["llm_find"] is None)

                # New session -> Local LLM also inherits host-13 and scans it directly.
                w.click(*centre(_button(w, "new_session")["rect"]))
                first2 = _step(w, 0)
                w.click(*centre(first2["form"]["tiles"][3]["rect"]))
                _step(w, 1)
                inherited = wait_for(lambda: (u := w.ui())["panel"]["form"]["local_host"] == "host-13" and u["panel"]["form"]["scanned"] and u["panel"]["form"]["servers"] and u)
                assert "127.0.0.1:" in inherited["panel"]["form"]["servers"][0], inherited["panel"]["form"]
        finally:
            server.close()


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


def test_a_conversation_of_another_computer_is_remembered_as_the_one_in_front_and_the_window_opens_with_it_again():
    """M29-P23, the owner's report of 2026-12-22: after a press on the tab of a chat over ssh the window was closed, and the next one opened with an older conversation of this
    machine again. The window had sent the folder of the other computer with the conversation, the host took neither (that folder is none of this machine), so the chat over
    ssh was never the remembered one."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        ssh_cfg, mock_ssh, _remote_root = _make_remote_workbench_rig(root)
        near_folder = root / "near"
        near_folder.mkdir()
        c_args, _received = claude_args(root)
        ids = {}

        def setup(win):
            c = Conn(win.socket)
            for name, host, folder in (("near", {}, str(near_folder)), ("far", {"ssh_host": "gpu-box"}, "~/projects/experiment")):
                made = c.call(op="session.create", kind="claude", account=c.call(op="account.create", provider="claude", label=name, **host)["account"], cwd=folder)
                assert made["ok"] == 1, made
                ids[name] = made["session"]

        with ProductWindow(host_binary=LICO, host_args=[*c_args, "--ssh", str(mock_ssh), "--ssh-config", str(ssh_cfg)], before_window=last_in(near_folder, then=setup), env_extra={"LICO_NO_AUTO_OPEN": "1"}) as w:
            conn, near, far = Conn(w.socket), ids["near"], ids["far"]
            # the conversation of this machine is in front first, so the host remembers it and its folder
            w.click(*row_centre(w, near))
            wait_for(lambda: conn.call(op="status")["settings"].get("last_session") == near)
            # the person picks the other computer on the left and presses the tab of its conversation
            w.click(*centre(wait_for(lambda: w.ui()["sidebar"]["host_rect"])))
            popup = wait_for(lambda: (s := w.ui()["sidebar"]) and s["host_popup_open"] and s["host_items"] and s)
            w.click(*centre(next(i for i in popup["host_items"] if i["host"] == "gpu-box")["rect"]))
            wait_for(lambda: (u := w.ui()) and u["sidebar"]["ssh_host"] == "gpu-box" and u["sidebar"]["loading"] is None and u["tabs"]["folder"]["workspace"] == "gpu-box:" and u)
            w.click(*row_centre(w, far))
            wait_for(lambda: w.ui()["selected"] == far)
            kept = wait_for(lambda: (s := conn.call(op="status")["settings"]) and s.get("last_session") == far and s)
            assert (kept["last_view"], kept["last_cwd"]) == ("session", str(near_folder.resolve())), "the folder of this machine stays the remembered one: a folder of another computer is none of it"
            assert [t["session"] for t in w.settled()["tabs"]["items"]] == [far]
            # the window is closed and opened again: the same conversation, the same computer on the left, the same one tab
            w.proc.terminate()
            w.proc.wait(timeout=5)
            again = _GuiInstance(w.env)
            try:
                u = wait_for(lambda: (u := again.ui()) and u["sidebar"]["loading"] is None and u["tabs"]["folder"]["workspace"] and not u["tabs"]["folder"]["front_waits"] and u["frame"]["frames"] >= 2 and u)
                assert (u["selected"], [t["session"] for t in u["tabs"]["items"]], u["sidebar"]["ssh_host"], u["tabs"]["folder"]["workspace"]) == (far, [far], "gpu-box", "gpu-box:")
                again.keep("start_2_the_chat_of_another_computer_again.png")
            finally:
                again.close()


def test_a_conversation_over_ssh_is_kept_in_the_home_of_that_computer_and_an_earlier_record_of_this_one_is_moved_there():
    """M30-P01, the owner's words of 2026-12-22 and his answer A: the work of a Local LLM chat over ssh is done on the other computer, so its record lives in the home of
    that computer and not in the state folder of this one. A record that an earlier Lico kept here is moved there at the next start, the conversation goes on after the host
    was started again, a second Lico that opens the same conversation is refused in words while the first has it, and a deleted session leaves no record there. `ssh` is the
    stand-in that runs what it is asked in a folder of this machine.

    The owner's answer B of 2026-12-23 (M30-P02): no file of this computer holds a line of such a chat either. After the host was started again its tab says where the
    conversation is, and when it goes on what was said is shown again from the record there. A chat of this computer keeps its lines in a file here, as before.

    M30-P06: the person does not have to go on with it to see it. The tab that is looked at shows what was said, read from the record there (or from the record an earlier
    Lico kept here, which stays where it is until the conversation goes on), while the session is still not started and nothing was typed."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        server = _dual_chat_server(("remote-llama",), "Remote SSH reply OK")
        second = None
        try:
            cfg, mock = _dual_ssh_rig(root)
            kept_there = root / "remote_hosts" / "gpu-box" / "user_home" / ".local" / "state" / "lico" / "kept" / "local"
            c_args, _ = claude_args(root)
            host_args = [*c_args, "--ssh", str(mock), "--ssh-config", str(cfg)]
            made: dict[str, object] = {}

            def turn(conn, sid, generation, request_id, text, replies):
                assert conn.call(op="input", session=sid, generation=generation, request_id=request_id, text=text)["ok"] == 1
                wait_for(lambda: len(server.bodies) == replies and next(s for s in conn.call(op="status")["sessions"] if s["session"] == sid)["activity"] == "idle")

            def line_files(state, session):
                """The files of this computer that hold lines a tab showed, or their times, for one session."""
                log = Path(state) / "lico-log"
                return sorted(p.name for folder in (log, log.with_name("lico-log.times")) if folder.is_dir() for p in folder.iterdir() if p.name.startswith(f"{session}."))

            def setup(win):
                conn, state = Conn(win.socket), Path(win.directory) / "state" / "lico"
                # a chat of this computer first: its lines are in a file of this computer, and that does not change
                near = conn.call(op="session.create", kind="local", endpoint=f"127.0.0.1:{server.port}", api="openai", model="remote-llama")
                assert near["ok"] == 1, near
                turn(conn, near["session"], near["generation"], "r0", "a chat of this computer", 1)
                assert any(name.endswith(".seg") for name in line_files(state, near["session"])), line_files(state, near["session"])
                assert conn.call(op="session.purge", session=near["session"], generation=near["generation"])["ok"] == 1
                server.bodies.clear()
                new = conn.call(op="session.create", kind="local", endpoint=f"127.0.0.1:{server.port}", api="openai", model="remote-llama", ssh_host="gpu-box")
                assert new["ok"] == 1, new
                sid = new["session"]
                turn(conn, sid, new["generation"], "r1", "remember the number 42", 1)
                assert line_files(state, sid) == [], "no file of this computer holds a line of a chat that is kept on the other computer"
                there, here = kept_there / f"{sid}.jsonl", Path(win.directory) / "state" / "lico" / "registry" / "local" / f"{sid}.jsonl"
                said = wait_for(lambda: there.exists() and "Remote SSH reply OK" in (text := there.read_text()) and text)
                assert "remember the number 42" in said and not here.exists(), "the record is on the other computer and not on this one"
                assert (stat.S_IMODE(there.stat().st_mode), stat.S_IMODE(kept_there.stat().st_mode)) == (0o600, 0o700), "closed to everybody but its owner"
                # the host ends the way a crash does, and the record is put where the Lico before this one kept it: on this computer, with nothing on the other,
                # and a session that was never told the name of a record there (M30-P02 tells it after the first start)
                # (the host has written the title of the tab by then, as a host that ran for more than a moment has)
                # a second chat kept there, which stays as this Lico left it (M30-P06)
                other = conn.call(op="session.create", kind="local", endpoint=f"127.0.0.1:{server.port}", api="openai", model="remote-llama", ssh_host="gpu-box")
                assert other["ok"] == 1, other
                turn(conn, other["session"], other["generation"], "r1", "remember the word tulip", 2)
                wait_for(lambda: "Remote SSH reply OK" in (kept_there / f"{other['session']}.jsonl").read_text())
                registry = Path(win.directory) / "state" / "lico" / "registry" / "sessions.json"
                wait_for(lambda: registry.exists() and [e.get("auto_title") for e in json.loads(registry.read_text())["sessions"]] == ["remember the number 42", "remember the word tulip"])
                win.stop_host()
                was = json.loads(registry.read_text())
                assert [e["provider_session"] for e in was["sessions"]] == [sid, other["session"]], "each session knows the record it made by its name"
                was["sessions"][0]["provider_session"] = None
                registry.write_text(json.dumps(was))
                here.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
                here.write_bytes(there.read_bytes())
                here.chmod(0o600)
                there.unlink()
                made.update(sid=sid, there=there, here=here, earlier=here.read_bytes(), other=other["session"])
                win.start_host()

            with ProductWindow(host_binary=LICO, host_args=host_args, before_window=setup, env_extra={"LANG": "C.UTF-8"}) as w:
                conn, sid, there, here = Conn(w.socket), str(made["sid"]), made["there"], made["here"]

                def state(c=conn, session=sid):
                    return next(s for s in c.call(op="status")["sessions"] if s["session"] == session)

                def told(session):
                    return [line[1] for line in conn.call(op="history", session=session, before=state(session=session)["seq"] + 1, limit=50)["lines"]]

                def shown(word):
                    return [line for line in w.ui()["shown_lines"] if word in line]

                # the host was started again and no file here holds a line of either chat. The tab of the one kept there is looked at (M30-P06): what was said is
                # on the screen, read from the record there, and the person typed nothing: the session is not started, and the record is as it was
                other, kept = str(made["other"]), (kept_there / f"{made['other']}.jsonl").read_bytes()
                assert (state()["state"], state(session=other)["state"]) == ("disconnected", "disconnected"), conn.call(op="status")["sessions"]
                w.click(*row_centre(w, other))
                wait_for(lambda: w.ui()["selected"] == other and shown("remember the word tulip") and shown("Remote SSH reply OK"))
                lines = told(other)
                assert lines[0] == "[this conversation is kept on gpu-box: what was said is read from there when this tab is opened]" and sum("remember the word tulip" in line for line in lines) == 1, lines
                assert (state(session=other)["state"], (kept_there / f"{other}.jsonl").read_bytes(), line_files(Path(w.directory) / "state" / "lico", other)) == ("disconnected", kept, []), state(session=other)
                assert len(server.bodies) == 2, "the model was asked nothing for it"
                w.settled()
                if SCREENS:
                    SCREENS.mkdir(parents=True, exist_ok=True)
                    w.png(SCREENS / "record_kept_there_1_after_a_restart_the_tab_shows_what_was_said_there.png")
                # the tab of the chat whose record an earlier Lico kept on this computer: shown too, from the record here, which is not moved by a look
                w.click(*row_centre(w, sid))
                wait_for(lambda: w.ui()["selected"] == sid and shown("remember the number 42") and shown("Remote SSH reply OK"))
                assert (state()["state"], here.read_bytes(), there.exists()) == ("disconnected", made["earlier"], False), "a look moves nothing and makes nothing there"
                # the person goes on with it (Ctrl+R): the session starts, and nothing is shown a second time
                w.key("ctrl+r")
                wait_for(lambda: state()["state"] == "running")
                # the start moved the earlier record: every byte is there, and only then it was removed here
                assert there.read_bytes() == made["earlier"] and not here.exists()
                wait_for(lambda: shown("was moved to gpu-box, where its work is done") and shown("remember the number 42") and shown("Remote SSH reply OK"))
                assert sum("remember the number 42" in line for line in told(sid)) == 1, told(sid)
                lines = w.ui()["shown_lines"]
                said, answered = (next(i for i, line in enumerate(lines) if word in line) for word in ("remember the number 42", "Remote SSH reply OK"))
                assert said < answered, lines
                assert line_files(Path(w.directory) / "state" / "lico", sid) == [], "and still no file of this computer holds a line of it"
                # the conversation goes on with what was said before the host was started again
                w.type_text("which number was it")
                w.key("Return")
                wait_for(lambda: len(server.bodies) == 3 and sum("Remote SSH reply OK" in line for line in w.ui()["shown_lines"]) >= 2 and state()["activity"] == "idle")
                asked = json.dumps(server.bodies[2]["messages"])
                assert "remember the number 42" in asked and "which number was it" in asked, asked
                wait_for(lambda: "which number was it" in there.read_text())
                assert line_files(Path(w.directory) / "state" / "lico", sid) == []
                w.settled()
                if SCREENS:
                    w.png(SCREENS / "record_kept_there_2_the_conversation_goes_on.png")

                # a second Lico (its own state folder, the same session in it) opens the same conversation while this one has it: refused, in words
                state2, runtime2 = root / "state2", Path(w.runtime) / "second"
                (state2 / "registry").mkdir(mode=0o700, parents=True)
                runtime2.mkdir(mode=0o700)
                (state2 / "registry" / "sessions.json").write_bytes((Path(w.directory) / "state" / "lico" / "registry" / "sessions.json").read_bytes())
                socket2 = str(runtime2 / "host.sock")
                second = subprocess.Popen([str(LICO), "host", "--socket", socket2, "--state-dir", str(state2), "--sessions", "0", "--producing", "0", *host_args],
                                          env=w.env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
                json.loads(second.stdout.readline())
                conn2 = Conn(socket2)
                refused = conn2.call(op="session.resume", session=sid, generation=state(conn2)["generation"])
                assert (refused["ok"], refused["error"]) == (0, "record_held"), refused
                lines2 = [line[1] for line in conn2.call(op="history", session=sid, before=state(conn2)["seq"] + 1, limit=50)["lines"]]
                assert any("cannot be opened: another Lico has this conversation open" in line for line in lines2), lines2
                assert "which number was it" in there.read_text(), "the record of the first is not touched"
                # the other chat was only looked at by the first, which holds nothing of it. The second reads it too when a program follows its lines
                # (`lico session watch` asks with `subscribe`), and then opens it
                assert conn2.call(op="subscribe", session=other, after=-1)["ok"] == 1
                wait_for(lambda: any("remember the word tulip" in line[1] for line in conn2.call(op="history", session=other, before=state(conn2, other)["seq"] + 1, limit=50)["lines"]))
                opened = conn2.call(op="session.resume", session=other, generation=state(conn2, other)["generation"])
                assert opened["ok"] == 1, opened
                assert conn2.call(op="session.close", session=other, generation=opened["generation"])["ok"] == 1

                # the session is deleted: its record on the other computer goes with it
                assert conn.call(op="session.purge", session=sid, generation=state()["generation"])["ok"] == 1
                wait_for(lambda: not there.exists())
        finally:
            if second is not None:
                second.kill()
                second.wait()
            server.close()


def test_a_local_llm_chat_another_lico_kept_on_that_computer_is_a_card_of_its_folder_and_a_click_goes_on_with_it():
    """M30-P02, the owner's answer A of 2026-12-23: the conversations kept on the other computer are found by asking that computer. A Lico that never saw the chat (its own
    state folder, as on a second computer of the person) lists it as a card of the folder there, and one click opens it: what was said is shown, the model is given it, and
    the conversation goes on in the same record, with no record on this computer. `ssh` is the stand-in that runs what it is asked in a folder of this machine."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        server = _dual_chat_server(("remote-llama",), "Remote SSH reply OK")
        try:
            cfg, mock = _dual_ssh_rig(root)
            far_home = (root / "remote_hosts" / "gpu-box" / "user_home").resolve()
            kept_there = far_home / ".local" / "state" / "lico" / "kept" / "local"
            c_args, _ = claude_args(root)
            host_args = [*c_args, "--ssh", str(mock), "--ssh-config", str(cfg)]
            made: dict[str, str] = {}

            def setup(win):
                made.update(sid=chat_of_a_first_lico(root, win, server.port, host_args, far_home))

            with ProductWindow(host_binary=LICO, host_args=host_args, before_window=setup, env_extra={"LANG": "C.UTF-8"}) as w:
                conn, name = Conn(w.socket), made["sid"]
                there, note = kept_there / f"{name}.jsonl", json.loads((kept_there / f"{name}.about").read_text())
                assert (note["endpoint"], note["model"], note["cwd"]) == (f"127.0.0.1:{server.port}", "remote-llama", str(far_home)), note
                assert conn.call(op="status")["sessions"] == [], "this Lico has no session and no record of the chat"
                # the person picks the other computer on the left: the chat is a card of its folder, titled by the first words
                w.click(*centre(wait_for(lambda: w.ui()["sidebar"]["host_rect"])))
                popup = wait_for(lambda: (s := w.ui()["sidebar"]) and s["host_popup_open"] and s["host_items"] and s)
                w.click(*centre(next(i for i in popup["host_items"] if i["host"] == "gpu-box")["rect"]))
                side = wait_for(lambda: (s := w.ui()["sidebar"]) and s["ssh_host"] == "gpu-box" and s["loading"] is None and s)
                assert side["cwd"] == str(far_home), side["cwd"]
                w.click(*centre(side["chats_tab_rect"]))
                card = wait_for(lambda: next((e for e in w.ui()["sidebar"]["chats_entries"] if e["provider"] == "local" and e["rect"]), None))
                assert (card["provider_session"], card["open_session"], card["icon"]) == (name, None, "local") and "remember the number 42" in card["title"], card
                listed = conn.call(op="session.chats", ssh_host="gpu-box", cwd=str(far_home))
                assert v1.validate_response("session.chats", listed) == [] and [i["provider_session"] for i in listed["items"] if i["provider"] == "local"] == [name], listed
                w.settled()
                if SCREENS:
                    SCREENS.mkdir(parents=True, exist_ok=True)
                    w.png(SCREENS / "kept_there_1_the_card_of_a_chat_another_lico_made.png")
                # one click: a tab of this Lico with what was said, and the conversation goes on in the same record
                w.click(*centre(card["rect"]))
                sid = wait_for(lambda: (items := w.ui()["tabs"]["items"]) and items[0]["session"])
                wait_for(lambda: (u := w.ui())["selected"] == sid and any("remember the number 42" in line for line in u["shown_lines"]) and any("Remote SSH reply OK" in line for line in u["shown_lines"]))

                def state():
                    return next(s for s in conn.call(op="status")["sessions"] if s["session"] == sid)

                wait_for(lambda: state()["state"] == "running")
                registry = Path(w.directory) / "state" / "lico" / "registry" / "sessions.json"
                assert sid != name and wait_for(lambda: [e["provider_session"] for e in json.loads(registry.read_text())["sessions"]] == [name]), "a session of this Lico that holds the record of the other"
                w.type_text("which number was it")
                w.key("Return")
                wait_for(lambda: len(server.bodies) == 2 and state()["activity"] == "idle")
                asked = json.dumps(server.bodies[1]["messages"])
                assert "remember the number 42" in asked and "which number was it" in asked, asked
                wait_for(lambda: "which number was it" in there.read_text())
                assert sorted(p.name for p in kept_there.iterdir()) == [f"{name}.about", f"{name}.jsonl"], "one record and its note, none of this Lico's own"
                assert not (Path(w.directory) / "state" / "lico" / "registry" / "local").exists(), "no record on this computer"
                # the card names the open tab now, and a click on it comes back to that tab instead of opening the conversation twice
                w.click(*centre(w.ui()["sidebar"]["chats_tab_rect"]))
                again = wait_for(lambda: next((e for e in w.ui()["sidebar"]["chats_entries"] if e["provider_session"] == name and e["open_session"] == sid and e["rect"]), None))
                w.click(*centre(again["rect"]))
                wait_for(lambda: w.ui()["selected"] == sid)
                assert [t["session"] for t in w.settled()["tabs"]["items"]] == [sid]
                if SCREENS:
                    w.png(SCREENS / "kept_there_2_the_chat_goes_on_in_this_lico.png")
                # the record is gone from the other computer (another Lico deleted the chat): the click says so in words and makes nothing
                assert conn.call(op="session.purge", session=sid, generation=state()["generation"])["ok"] == 1
                wait_for(lambda: not there.exists())
                gone = conn.call(op="session.create", kind="local", ssh_host="gpu-box", resume_id=name)
                assert (gone["ok"], gone["error"]) == (0, "record_not_found") and conn.call(op="status")["sessions"] == [], gone
        finally:
            server.close()


@contextlib.contextmanager
def _the_first_lico_again(root: Path, win, host_args: list):
    """The first Lico of `chat_of_a_first_lico`, started again on its own state folder: the other computer of the person, switched on again."""
    socket1 = str(Path(win.runtime) / "first" / "again.sock")
    first = subprocess.Popen([str(LICO), "host", "--socket", socket1, "--state-dir", str(root / "state1"), "--sessions", "0", "--producing", "0", *host_args],
                             env=win.env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        json.loads(first.stdout.readline())
        yield Conn(socket1)
    finally:
        first.terminate()
        first.wait(timeout=10)


def _card_opened(w, name: str) -> str:
    """The person picks `gpu-box` on the left (when it is not picked yet) and clicks the card of the chat kept there: the session of this Lico that holds it."""
    if w.ui()["sidebar"]["ssh_host"] != "gpu-box":
        w.click(*centre(wait_for(lambda: w.ui()["sidebar"]["host_rect"])))
        popup = wait_for(lambda: (s := w.ui()["sidebar"]) and s["host_popup_open"] and s["host_items"] and s)
        w.click(*centre(next(i for i in popup["host_items"] if i["host"] == "gpu-box")["rect"]))
    side = wait_for(lambda: (s := w.ui()["sidebar"]) and s["ssh_host"] == "gpu-box" and s["loading"] is None and not s["chats_loading"] and s)
    w.click(*centre(side["chats_tab_rect"]))
    card = wait_for(lambda: next((e for e in w.ui()["sidebar"]["chats_entries"] if e["provider_session"] == name and e["open_session"] is None and e["rect"]), None))
    tabs_before = {t["session"] for t in w.ui()["tabs"]["items"]}  # a tab of a session deleted a moment ago may still be drawn
    w.click(*centre(card["rect"]))
    sid = wait_for(lambda: next((t["session"] for t in w.ui()["tabs"]["items"] if t["session"] not in tabs_before), None))
    wait_for(lambda: (u := w.ui())["selected"] == sid and any("remember the number 42" in line for line in u["shown_lines"]))
    return sid


def test_a_chat_another_lico_has_open_is_not_deleted_and_the_question_says_where_it_is_kept():
    """M30-P10: a Local LLM chat whose work is done on another computer is kept in the home of that computer, for every Lico of the person that opened it. The question
    before its deletion says so. While another Lico has it open the deletion is refused and nothing changes; when that computer does not answer the session goes here and
    the window says that the conversation stays there. The other Lico is a second host with a state folder of its own; `ssh` is the stand-in of this machine."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        server = _dual_chat_server(("remote-llama",), "Remote SSH reply OK")
        try:
            cfg, mock = _dual_ssh_rig(root)
            box = root / "remote_hosts" / "gpu-box"
            far_home = (box / "user_home").resolve()
            kept_there = far_home / ".local" / "state" / "lico" / "kept" / "local"
            c_args, _ = claude_args(root)
            host_args = [*c_args, "--ssh", str(mock), "--ssh-config", str(cfg)]
            made: dict[str, str] = {}

            def setup(win):
                made.update(sid=chat_of_a_first_lico(root, win, server.port, host_args, far_home))

            with ProductWindow(host_binary=LICO, host_args=host_args, before_window=setup, env_extra={"LANG": "C.UTF-8"}) as w:
                conn, name = Conn(w.socket), made["sid"]
                there = kept_there / f"{name}.jsonl"

                def state(sid):
                    return next(s for s in conn.call(op="status")["sessions"] if s["session"] == sid)

                def shot(file: str):
                    if SCREENS:
                        SCREENS.mkdir(parents=True, exist_ok=True)
                        w.settled()
                        w.png(SCREENS / file)

                # the question says on which computer the conversation is, and that the deletion reaches every computer that opened it; N changes nothing
                sid = _card_opened(w, name)
                wait_for(lambda: state(sid)["state"] == "running")
                w.key("ctrl+Delete")
                asked = panel(w)
                assert asked["title"] == "Delete session" and "Its conversation is kept on gpu-box. It is removed there, for every computer that opened it." in asked["body"], asked
                shot("shared_delete_1_the_question_names_the_computer.png")
                w.key("n")
                assert panel(w) is None and state(sid)["state"] == "running" and there.exists()
                # this Lico closes the chat and the other Lico of the person opens it: now it is open there
                assert conn.call(op="session.close", session=sid, generation=state(sid)["generation"])["ok"] == 1
                with _the_first_lico_again(root, w, host_args) as other:
                    theirs = other.call(op="status")["sessions"][0]
                    assert theirs["session"] == name, theirs
                    resumed = wait_for(lambda: (r := other.call(op="session.resume", session=name, generation=theirs["generation"]))["ok"] == 1 and r)
                    before = there.read_bytes()
                    # Y: refused, in words; the tab, the session and the record are as they were, and the other writes on
                    w.key("ctrl+Delete", "y")
                    refused = wait_for(lambda: (q := panel(w)) and any(line.startswith("Not done: ") for line in q["body"]) and q)
                    assert "Not done: another Lico has this conversation open right now; close it there, or try again in a minute." in refused["body"], refused
                    shot("shared_delete_2_refused_while_another_lico_has_it_open.png")
                    w.key("n")
                    assert panel(w) is None and state(sid)["state"] == "disconnected" and w.ui()["selected"] == sid and there.read_bytes() == before
                    assert other.call(op="input", session=name, generation=resumed["generation"], request_id="r2", text="still here")["ok"] == 1
                    wait_for(lambda: "still here" in there.read_text() and there.read_text().count("Remote SSH reply OK") == 2)
                # the other Lico has ended and that computer is switched off: the session goes here, and the window says that the conversation stays there
                whole = there.read_bytes()
                away = box.with_name("gpu-box.off")
                box.rename(away)
                w.key("ctrl+Delete", "y")
                wait_for(lambda: panel(w) is None and conn.call(op="status")["sessions"] == [])
                assert "Session deleted here. Its conversation stays on gpu-box: that computer did not answer." in w.ui()["header"], w.ui()["header"]
                wait_for(lambda: [(e["provider_session"], e["open_session"]) for e in w.ui()["sidebar"]["chats_entries"]] == [(name, None)])  # its card stays, and names no tab
                shot("shared_delete_3_deleted_here_and_said_to_stay_there.png")
                away.rename(box)
                # switched on again it is a card of its folder again, with every word: the person opens it, and can delete it from there
                again = _card_opened(w, name)
                assert again != sid and there.read_bytes() == whole
                # the answer of the host for a computer that does not answer, in the words of the protocol
                assert conn.call(op="session.close", session=again, generation=state(again)["generation"])["ok"] == 1
                box.rename(away)
                gone = conn.call(op="session.purge", session=again, generation=state(again)["generation"])
                assert v1.validate_response("session.purge", gone) == [] and gone["kept_there"] == {"ssh_host": "gpu-box", "error": "ssh_unreachable"}, gone
                assert all(v1.validate_response("session.purge", {**gone, "kept_there": bad}) for bad in ({"ssh_host": "gpu-box"}, {"ssh_host": "", "error": "x"}, {"ssh_host": "gpu-box", "error": "x", "path": "y"}, "gpu-box"))
                away.rename(box)
                assert there.read_bytes() == whole and (kept_there / f"{name}.about").exists(), "nothing was removed there behind what the person was told"
        finally:
            server.close()


THERE_ID = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"  # a conversation Claude wrote on the other computer
THERE_SAID = (("user", "where is the boat"), ("assistant", "the keeper of the lighthouse left at dawn"))


def test_the_magnifier_looks_in_the_chats_kept_on_the_computer_of_the_left_side_and_a_hit_opens_from_its_record():
    """M30-P03: when the left side is on another computer, the magnifier looks in the chats kept in the home of that computer (the host asks it over ssh, `find.words` with
    `ssh_host`), says so on the screen, and a hit opens from its record there as a card of Chats does. The chat is made by a first Lico with a state folder of its own (as on another
    computer of the person), so the Lico of the window holds no line of it. `ssh` is the stand-in that runs what it is asked in a folder of this machine and the model is a double."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        server = _dual_chat_server(("remote-llama",), "Remote SSH reply OK")
        try:
            cfg, mock = _dual_ssh_rig(root)
            far_home = (root / "remote_hosts" / "gpu-box" / "user_home").resolve()
            c_args, _ = claude_args(root)
            host_args = [*c_args, "--ssh", str(mock), "--ssh-config", str(cfg)]
            made: dict[str, str] = {}

            def setup(win):
                made.update(sid=chat_of_a_first_lico(root, win, server.port, host_args, far_home))

            with ProductWindow(host_binary=LICO, host_args=host_args, before_window=setup, env_extra={"LANG": "C.UTF-8"}) as w:
                conn, name = Conn(w.socket), made["sid"]
                # the left side is on this computer: the screen names no other computer, and the words of the chat kept there are not found here
                here = open_screen(w)
                assert shown(w)["there"] is None and not any("kept on" in line for line in here["body"]), here["body"]
                assert search(w, "reply ssh")["hits"] == [], "a search of this computer does not reach the other"
                w.key("Escape")
                wait_for(lambda: w.ui()["panel"] is None)
                # the person picks the other computer on the left, and the magnifier says where it looks now
                w.click(*centre(wait_for(lambda: w.ui()["sidebar"]["host_rect"])))
                popup = wait_for(lambda: (s := w.ui()["sidebar"]) and s["host_popup_open"] and s["host_items"] and s)
                w.click(*centre(next(i for i in popup["host_items"] if i["host"] == "gpu-box")["rect"]))
                wait_for(lambda: (s := w.ui()["sidebar"]) and s["ssh_host"] == "gpu-box" and s["loading"] is None and s)
                opened = open_screen(w)
                assert shown(w)["there"] == "gpu-box" and "the chats kept on gpu-box (Local LLM, Claude, Codex)" in " ".join(opened["body"]), opened["body"]
                shot(w, "words_there_1_the_screen_says_where_it_looks.png")
                # two words of what the model said: the chat, its folder there and the saying, and no session of this Lico holds it yet
                found = search(w, "reply ssh")
                hit = found["hits"][0]
                assert (len(found["hits"]), found["matched"], hit["handle"], hit["program"], hit["ssh_host"], hit["open"]) == (1, 1, f"local:{name}", "local", "gpu-box", None), found
                assert "Remote SSH reply OK" in hit["said"] and hit["folder"] == str(far_home) and "remember the number 42" in hit["title"], hit
                body = w.ui()["panel"]["body"]
                assert any("Local LLM" in line and "remember the number 42" in line for line in body) and any(str(far_home) in line for line in body), body
                assert any("Remote SSH reply OK" in line for line in body) and any("in the chats kept on gpu-box" in line for line in body), body
                shot(w, "words_there_2_a_chat_found_by_what_was_said.png")
                # the question and the answer of the host are of the published protocol, and the command line asks the same
                request = {"op": "find.words", "query": "reply ssh", "ssh_host": "gpu-box"}
                answer = conn.call(**request)
                assert v1.validate_request("find.words", request) == [] and v1.validate_response("find.words", answer) == [], (v1.validate_request("find.words", request), v1.validate_response("find.words", answer))
                assert (answer["ssh_host"], [h["handle"] for h in answer["hits"]], answer["next"]) == ("gpu-box", [f"local:{name}"], None), answer
                printed = cli(w, "find", "reply", "ssh", "--ssh-host", "gpu-box")
                assert printed.returncode == 0 and f"local:{name}" in printed.stdout and "in the chats kept on gpu-box" in printed.stdout, (printed.stdout, printed.stderr)
                refused = cli(w, "find", "reply", "--ssh-host", "no-such-box")
                assert refused.returncode == 2 and json.loads(refused.stdout)["ok"] == 0, (refused.stdout, refused.stderr)
                # by the title (the first words of the person), and words no chat there holds
                titled = search(w, "number remember")
                assert [h["handle"] for h in titled["hits"]] == [f"local:{name}"] and titled["hits"][0]["said"] is None, titled
                nothing = search(w, "reply lighthouse")
                assert nothing["hits"] == [] and any("Nothing has all of" in line and "in the chats kept on gpu-box" in line for line in w.ui()["panel"]["body"]), w.ui()["panel"]["body"]
                shot(w, "words_there_3_nothing_found_there.png")
                # M30-P09: a conversation Claude wrote there under an account of that computer is found the same way, with its program and its account; one of an account Lico does not know is not read
                account = json.loads(cli(w, "account", "create", "--provider", "claude", "--label", "Cluster", "--ssh-host", "gpu-box").stdout)["account"]
                for owner in (account, "a-stranger"):
                    record = far_home / ".local/state/lico/accounts" / owner / "claude/projects/-srv-work" / f"{THERE_ID}.jsonl"
                    record.parent.mkdir(parents=True)
                    record.write_text("".join(json.dumps({"type": kind, "cwd": "/srv/work", "message": {"role": kind, "content": text}}) + "\n" for kind, text in THERE_SAID))
                theirs = search(w, "lighthouse keeper")
                hit = theirs["hits"][0]
                assert (len(theirs["hits"]), theirs["matched"], hit["handle"], hit["program"], hit["ssh_host"], hit["folder"]) == (1, 1, f"claude:{THERE_ID}@{account}", "claude", "gpu-box", "/srv/work"), theirs
                answer = conn.call(op="find.words", query="lighthouse keeper", ssh_host="gpu-box")
                assert v1.validate_response("find.words", answer) == [] and [(h["handle"], h["account"]) for h in answer["hits"]] == [(hit["handle"], account)], (v1.validate_response("find.words", answer), answer)
                body = w.ui()["panel"]["body"]
                assert "the keeper of the lighthouse left at dawn" in hit["said"] and any("Claude" in line and "where is the boat" in line for line in body) and any("/srv/work" in line for line in body), (hit, body)
                shot(w, "words_there_5_a_conversation_of_claude_found_there.png")
                # Down and Enter on the hit: the screen closes and the chat opens from its record there, with what was said, and no turn is asked of the model
                search(w, "reply ssh")
                w.key("Down", "Return")
                wait_for(lambda: w.ui()["panel"] is None)
                sid = wait_for(lambda: (items := w.ui()["tabs"]["items"]) and items[0]["session"])
                wait_for(lambda: (u := w.ui())["selected"] == sid and any("remember the number 42" in line for line in u["shown_lines"]) and any("Remote SSH reply OK" in line for line in u["shown_lines"]))
                wait_for(lambda: next(s for s in conn.call(op="status")["sessions"] if s["session"] == sid)["state"] == "running")
                registry = Path(w.directory) / "state" / "lico" / "registry" / "sessions.json"
                assert wait_for(lambda: [e["provider_session"] for e in json.loads(registry.read_text())["sessions"]] == [name]), "a session of this Lico that holds the record of the other"
                assert len(server.bodies) == 1, "opening a hit asks the model nothing"
                shot(w, "words_there_4_the_hit_opened_from_its_record.png")
                # a later search names the open session, and Enter comes back to its tab instead of opening the conversation twice
                open_screen(w)
                again = search(w, "reply ssh")
                assert [(h["handle"], h["open"]) for h in again["hits"]] == [(f"local:{name}", sid)], again
                w.key("Down", "Return")
                wait_for(lambda: w.ui()["panel"] is None and w.ui()["selected"] == sid)
                assert [t["session"] for t in w.settled()["tabs"]["items"]] == [sid]
        finally:
            server.close()
