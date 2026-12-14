"""M29-P02 in the window: `+ New session -> Local LLM -> Host` chooses an SSH host, discovers its OpenAI-compatible server over the mock SSH script (including wildcard `0.0.0.0` normalization), starts an SSH-tunneled Local LLM session asynchronously, sends a prompt, receives the streamed reply, and closes cleanly with zero leaked tunnel processes."""

from __future__ import annotations

import os
import sys
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.gui_helpers import menu_reveal
from tests.llm_fixtures import FakeServer, openai_models
from tests.test_codex_adapter import usual_umask, wait_for
from tests.test_icon_toolbar_wizard import _boxes, _button, _ready, _step, centre, step_title
from tests.test_llm_discover_ssh import _tables
from tests.test_new_session_screen import claude_args


def _twenty_host_rig(root: Path, target_alias: str = "host-13") -> tuple[Path, Path]:
    _, mock = _dual_ssh_rig(root)
    cfg = root / "ssh_config"
    entries = [f"Host host-{i:02}\n  HostName 10.20.0.{10 + i}\n  User u{i}\n\n" for i in range(1, 20)]
    cfg.write_text("".join(entries))
    cfg.chmod(0o600)
    (root / "remote_hosts" / target_alias / "user_home").mkdir(parents=True, exist_ok=True)
    return cfg, mock


def _sse(text: str) -> bytes:
    chunk = f'{{"choices":[{{"delta":{{"content":{text!r}}},"finish_reason":null}}]}}'.replace("'", '"')
    return (
        f"data: {chunk}\n\n"
        'data: {"choices":[{"delta":{},"finish_reason":"stop"}]}\n\n'
        "data: [DONE]\n\n"
    ).encode()


def _dual_ssh_rig(root: Path) -> tuple[Path, Path]:
    cfg = root / "ssh_config"
    cfg.write_text("Host gpu-box\n  HostName 10.20.0.11\n  User u11\n\n")
    cfg.chmod(0o600)
    (root / "remote_hosts" / "gpu-box" / "user_home").mkdir(parents=True, exist_ok=True)
    mock = root / "mock_ssh_tunnel.py"
    mock.write_text(
        f"#!{sys.executable}\n"
        "import os, signal, socket, sys, threading\n"
        "from pathlib import Path\n"
        "args = sys.argv[1:]\n"
        "sep = args.index('--')\n"
        "host = args[sep + 1]\n"
        f"root = Path({str(root)!r})\n"
        "if '-N' in args:\n"
        "    spec = args[args.index('-L') + 1]\n"
        "    _, lport_s, rhost, rport_s = spec.split(':')\n"
        "    lport, rport = int(lport_s), int(rport_s)\n"
        "    with open(root / 'tunnel_pids.log', 'a') as fh:\n"
        "        fh.write(f'{os.getpid()}\\n')\n"
        "    signal.signal(signal.SIGTERM, lambda *_: os._exit(0))\n"
        "    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)\n"
        "    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)\n"
        "    srv.bind(('127.0.0.1', lport))\n"
        "    srv.listen(32)\n"
        "    def pipe(src, dst):\n"
        "        try:\n"
        "            while True:\n"
        "                buf = src.recv(65536)\n"
        "                if not buf:\n"
        "                    break\n"
        "                dst.sendall(buf)\n"
        "        except OSError:\n"
        "            pass\n"
        "        finally:\n"
        "            for s in (src, dst):\n"
        "                try:\n"
        "                    s.shutdown(socket.SHUT_RDWR)\n"
        "                except OSError:\n"
        "                    pass\n"
        "                try:\n"
        "                    s.close()\n"
        "                except OSError:\n"
        "                    pass\n"
        "    while True:\n"
        "        cli, _ = srv.accept()\n"
        "        try:\n"
        "            up = socket.create_connection((rhost, rport), timeout=3)\n"
        "        except OSError:\n"
        "            cli.close()\n"
        "            continue\n"
        "        threading.Thread(target=pipe, args=(cli, up), daemon=True).start()\n"
        "        threading.Thread(target=pipe, args=(up, cli), daemon=True).start()\n"
        "remote_cmd = args[sep + 2]\n"
        "uhome = root / 'remote_hosts' / host / 'user_home'\n"
        "if not uhome.is_dir():\n"
        "    sys.stderr.write(f'ssh: Could not resolve hostname {host}\\n')\n"
        "    sys.exit(255)\n"
        "os.chdir(str(uhome))\n"
        "os.execve('/bin/sh', ['/bin/sh', '-c', remote_cmd], {'HOME': str(uhome), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'})\n"
    )
    mock.chmod(0o700)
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
        routes = {
            **openai_models(("remote-llama",)),
            "/v1/chat/completions": ("200 OK", {"Content-Type": "text/event-stream"}, _sse("Remote SSH reply OK")),
        }
        server = FakeServer(routes)
        try:
            cfg, mock = _dual_ssh_rig(root)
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
                assert opened["provider"] == "local", opened
                wait_for(lambda: (u := w.ui()) and u["panel"] is None and u["selected"] == opened["session"])

                w.type_text("hello tunnel")
                w.key("Return")
                wait_for(lambda: (u := w.ui()) and any("Remote SSH reply OK" in l for l in u["shown_lines"]))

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
                remote_ready = wait_for(lambda: (u := w.ui())["panel"]["form"]["local_host"] == "host-13" and u["panel"]["form"]["scanned"] and u["panel"]["form"]["servers"] and u)

                # Clicking the discovered server card itself (even when already selected as server 0) advances straight to Step 3.
                srv_card = next(c for c in remote_ready["panel"]["form"]["cards"] if c["items"][0]["text"].startswith("127.0.0.1:"))
                w.click(*centre(srv_card["items"][0]["rect"]))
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
