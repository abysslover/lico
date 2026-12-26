"""What the tests of a Local LLM chat over ssh share (M29, M30): a stand-in for `ssh` that runs what it is asked in a folder of this machine and tunnels to a port of it, a double of a
model server that keeps what it was asked, and a first Lico that makes a chat kept in the home of the other computer. No test is in this file: a test file that needs these imports
them from here and from no other test file, so that a change of one test file does not select the other."""

from __future__ import annotations

import http.server
import json
import subprocess
import sys
import threading
from pathlib import Path

from lico_measure.p02 import LICO, ProtoConn as Conn
from tests.adapter_helpers import wait_for


def sse(text: str) -> bytes:
    chunk = f'{{"choices":[{{"delta":{{"content":{text!r}}},"finish_reason":null}}]}}'.replace("'", '"')
    return (
        f"data: {chunk}\n\n"
        'data: {"choices":[{"delta":{},"finish_reason":"stop"}]}\n\n'
        "data: [DONE]\n\n"
    ).encode()


def dual_ssh_rig(root: Path) -> tuple[Path, Path]:
    cfg = root / "ssh_config"
    cfg.write_text("Host gpu-box\n  HostName 10.20.0.11\n  User u11\n\n")
    cfg.chmod(0o600)
    (root / "remote_hosts" / "gpu-box" / "user_home").mkdir(parents=True, exist_ok=True)
    mock = root / "mock_ssh_tunnel.py"
    mock.write_text(
        f"#!{sys.executable}\n"
        "import os, signal, socket, sys, threading, time\n"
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
        "    host_pid = os.getppid()\n"
        "    def leave_with_host():\n"                          # a test kills its host, and 884 of these stood there after a day (2026-12-26)
        "        while os.getppid() == host_pid:\n"
        "            time.sleep(1)\n"
        "        os._exit(0)\n"
        "    threading.Thread(target=leave_with_host, daemon=True).start()\n"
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
        "remote_cmd = args[sep + 2] if len(args) > sep + 2 else '/bin/sh -i'\n"
        "uhome = root / 'remote_hosts' / host / 'user_home'\n"
        "if not uhome.is_dir():\n"
        "    sys.stderr.write(f'ssh: Could not resolve hostname {host}\\n')\n"
        "    sys.exit(255)\n"
        "os.chdir(str(uhome))\n"
        "os.execve('/bin/sh', ['/bin/sh', '-c', remote_cmd], {'HOME': str(uhome), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8', 'SHELL': '/bin/sh'})\n"
    )
    mock.chmod(0o700)
    return cfg, mock


def dual_chat_server(models: tuple[str, ...], reply_text: str):
    """Fake OpenAI-compatible server that captures full JSON request bodies deterministically alongside FakeServer-like `.port` and `.close()`."""
    bodies: list[dict] = []

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, format, *args):
            return

        def do_GET(self):
            if self.path == "/v1/models":
                payload = json.dumps({"object": "list", "data": [{"id": m} for m in models]}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)
                return
            self.send_response(404)
            self.end_headers()

        def do_POST(self):
            n = int(self.headers.get("Content-Length", "0"))
            raw = self.rfile.read(n) if n > 0 else b""
            if raw:
                bodies.append(json.loads(raw.decode("utf-8")))
            if self.path == "/v1/chat/completions":
                payload = sse(reply_text)
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)
                return
            self.send_response(404)
            self.end_headers()

    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    srv.daemon_threads = True
    srv.port = srv.server_address[1]
    srv.bodies = bodies
    threading.Thread(target=lambda: srv.serve_forever(poll_interval=0.02), daemon=True).start()

    def _close():
        srv.shutdown()
        srv.server_close()

    srv.close = _close
    return srv


def chat_of_a_first_lico(root: Path, win, port: int, host_args: list, far_home: Path) -> str:
    """A first Lico with a state folder of its own (as on another computer of the person): one turn of a Local LLM chat kept in the home of `gpu-box`, and it ends. The name of the record."""
    kept_there = far_home / ".local" / "state" / "lico" / "kept" / "local"
    state1, runtime1 = root / "state1", Path(win.runtime) / "first"
    state1.mkdir(mode=0o700)
    runtime1.mkdir(mode=0o700)
    socket1 = str(runtime1 / "host.sock")
    first = subprocess.Popen([str(LICO), "host", "--socket", socket1, "--state-dir", str(state1), "--sessions", "0", "--producing", "0", *host_args],
                             env=win.env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        json.loads(first.stdout.readline())
        conn1 = Conn(socket1)
        new = conn1.call(op="session.create", kind="local", endpoint=f"127.0.0.1:{port}", api="openai", model="remote-llama", ssh_host="gpu-box", cwd=str(far_home))
        assert new["ok"] == 1, new
        assert conn1.call(op="input", session=new["session"], generation=new["generation"], request_id="r1", text="remember the number 42")["ok"] == 1
        there = kept_there / f"{new['session']}.jsonl"
        wait_for(lambda: there.exists() and "Remote SSH reply OK" in there.read_text())
        return new["session"]
    finally:
        first.terminate()
        first.wait(timeout=10)
