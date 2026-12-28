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
