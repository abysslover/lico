"""A demo window that stays (M31-P19): a window of Lico with sample conversations on a private virtual display, that goes over to each new build by itself.

  python -m lico_measure.demo run [--binary PATH] [--port N]   keep it: started once, in the background; it prints the address of its page
  python -m lico_measure.demo do STEP...                       steps in the running demo, each a JSON object; the answers are printed
  python -m lico_measure.demo stop

A step: {"tab": "claude-work"}   {"click": [x, y], "button": 1}   {"hover": [x, y]}   {"key": "ctrl+n"}   {"type": "words"}   {"send": ["claude-work", "words"]}
        {"ui": "limits.text"} says a part of the window's own account     {"again": true} forgets the steps and begins anew     {"png": "FILE"} copies the picture
        {"look": {"colors": {"#101418": "#0b0e12"}, "line_gap": 2}} is the `look.json` of the demo: the look changes at once and without a build

After each step and each new build the picture is `private/demo/now.png`, and the page of the demo shows it without a reload. When the program is built again the window is started from the new
build and the steps so far are done again, so the same view is seen in the new build. Nothing is shown on the person's screen and no real program, account or conversation is used: the
agents are the simulators of the tests.
"""

from __future__ import annotations

import argparse
import contextlib
import http.server
import json
import select
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

from . import captures
from .p02 import LICO, ProtoConn
from .rig import REPO, private_dir

HOME = REPO / "private" / "demo"
PORT = 18870
WORDS = {  # what the sample conversations are asked, so that an answer of some length stands there
    "claude-work": "What changed today?\n\n- the last line of the window\n- the menu of a web address, http://localhost:8888/report\n\nSee `src/a.rs:12` and [the plan](plan.md).",
    "codex-work": "Run the tests of the last change and say what failed.",
    "agy-work": "Read plan.md and name the open steps.",
}
PAGE = b"""<!doctype html><meta charset="utf-8"><title>Lico demo</title><style>body{margin:0;background:#111;color:#aaa;font:14px sans-serif}img{display:block;max-width:100%}p{margin:6px}</style>
<img id="i" src="/now.png"><p id="t"></p><script>
let n=0;async function go(){for(;;){try{const r=await(await fetch('/next?after='+n)).json();if(r.n!==n){n=r.n;i.src='/now.png?'+n;t.textContent=r.said}}catch(e){t.textContent='the demo is not running';await new Promise(f=>setTimeout(f,2000))}}}
const i=document.getElementById('i'),t=document.getElementById('t');go()</script>"""


class Shown:
    """The picture as the page has it: its number, and what it is of."""

    def __init__(self, folder: Path) -> None:
        self.folder, self.number, self.said, self.new = folder, 0, "", threading.Condition()

    def put(self, window: captures.ProductWindow, said: str) -> None:
        part = self.folder / "part.png"
        window.png(part)
        with self.new:
            part.replace(self.folder / "now.png")
            self.number, self.said = self.number + 1, said
            self.new.notify_all()

    def after(self, number: int, upto: float = 25.0) -> dict:
        with self.new:
            self.new.wait_for(lambda: self.number != number, upto)
            return {"n": self.number, "said": self.said}


def page_server(shown: Shown, port: int) -> http.server.ThreadingHTTPServer:
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            path, _, query = self.path.partition("?")
            if path == "/":
                self.answer("text/html; charset=utf-8", PAGE)
            elif path == "/now.png" and (shown.folder / "now.png").exists():
                self.answer("image/png", (shown.folder / "now.png").read_bytes())
            elif path == "/next" and query.removeprefix("after=").isdigit():
                self.answer("application/json", json.dumps(shown.after(int(query.removeprefix("after=")))).encode())
            else:
                self.send_error(404)

        def answer(self, kind: str, body: bytes) -> None:
            self.send_response(200)
            for name, value in (("Content-Type", kind), ("Content-Length", str(len(body))), ("Cache-Control", "no-store")):
                self.send_header(name, value)
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_: object) -> None:
            pass

    try:
        server = http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler)
    except OSError:  # (the port is taken: any other one)
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


@contextlib.contextmanager
def scene():
    """The window with its sample conversations, and the sessions by their names."""
    from tests.account_helpers import account
    from tests.adapter_helpers import claude_args, codex_args, usual_umask
    from tests.test_agy_session import simulator_args

    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        work = root / "work"
        (work / "src").mkdir(mode=0o700, parents=True)
        (work / "plan.md").write_text("# Plan\n\n1. first step\n2. second step\n")
        (work / "src" / "a.rs").write_text("fn main() {}\n" * 20)
        sessions: dict[str, str] = {}

        def fill(window: captures.ProductWindow) -> None:
            conn = ProtoConn(window.socket)
            accounts = {"claude": account(conn, "Sample", "claude"), "codex": account(conn, "Sample", "codex")}
            for name, words in WORDS.items():
                kind = name.split("-")[0]
                made = conn.call(op="session.create", kind=kind, cwd=str(work), name=name, mode="auto", **({"account": accounts[kind]} if kind in accounts else {}))
                if made.get("ok") != 1:
                    raise RuntimeError(f"no sample conversation {name}: {made}")
                sessions[name] = made["session"]
                conn.call(op="input", session=made["session"], generation=made["generation"], request_id=f"demo-{name}", text=words)
            conn.close()

        arguments = [*claude_args(root)[0], *codex_args(root)[0], *simulator_args(root / "agy_received.txt")]
        with captures.ProductWindow(host_binary=captures.LICO, host_args=arguments, before_window=fill) as window:
            one_step(window, sessions, {"tab": "claude-work"})
            yield window, sessions


def one_step(window: captures.ProductWindow, sessions: dict[str, str], step: dict) -> object:
    """Does one step; what `ui` asked for is the answer."""
    if "tab" in step:
        if window.ui()["selected"] != sessions[step["tab"]]:  # (a second click on the tab in front is the change of its name)
            window.click(*window.tab_body(sessions[step["tab"]]))
    elif "click" in step:
        window.click(*step["click"], button=int(step.get("button", 1)))
    elif "hover" in step:
        window.move(*step["hover"])
    elif "key" in step:
        window.key(step["key"])
    elif "type" in step:
        window.type_text(step["type"])
    elif "send" in step:
        name, words = step["send"]
        conn = ProtoConn(window.socket)
        now = next(s for s in conn.call(op="status")["sessions"] if s["session"] == sessions[name])
        conn.call(op="input", session=now["session"], generation=now["generation"], request_id=f"demo-{time.monotonic_ns()}", text=words)
        conn.close()
        window.settle(window.frames(), 1.5)
    elif "look" in step:
        place = Path(window.directory) / "state" / "lico" / "look.json"
        before = window.ui()["look"]["read"]
        part = place.with_suffix(".new")
        part.write_text(json.dumps(step["look"]))
        part.chmod(0o600)
        part.replace(place)
        end = time.monotonic() + 10.0  # (the window looks at the file with each status of the host)
        while (now := window.ui()["look"])["read"] == before:
            if time.monotonic() >= end:
                raise TimeoutError("the window did not take up the look")
            time.sleep(0.05)
        window.settle(window.frames(), 0.5)
        if now["trouble"]:
            raise ValueError(now["trouble"])
    elif "ui" in step:
        found = window.ui()
        for part in filter(None, str(step["ui"]).split(".")):
            found = found[int(part)] if isinstance(found, list) else found[part]
        return found
    else:
        raise ValueError(f"not a step: {step}")
    return None


class Demo:
    def __init__(self, folder: Path, port: int) -> None:
        folder.mkdir(mode=0o700, parents=True, exist_ok=True)
        self.folder, self.shown, self.steps = folder, Shown(folder), []
        self.server = page_server(self.shown, port)
        self.door = socket.socket(socket.AF_UNIX)
        (folder / "demo.sock").unlink(missing_ok=True)
        self.door.bind(str(folder / "demo.sock"))
        (folder / "demo.sock").chmod(0o600)
        self.door.listen(4)

    def stamp(self) -> tuple[int, int] | None:
        try:
            now = captures.LICO.stat()
        except OSError:
            return None
        return now.st_ino, now.st_mtime_ns

    def run(self) -> None:
        """One window after another: each lives until its program is built anew (`build`), is asked to begin anew (`again`) or to end (`stop`)."""
        while True:
            began, stamp = time.monotonic(), self.stamp()
            with scene() as (window, sessions):
                kept = []
                for step in self.steps:  # what cannot be done any more in the new build is left out, and said
                    try:
                        one_step(window, sessions, step)
                        kept.append(step)
                    except (KeyError, IndexError, ValueError, TimeoutError, subprocess.CalledProcessError) as why:
                        print(f"left out {step}: {why!r}", flush=True)
                self.steps = kept
                version = subprocess.run([str(captures.LICO), "--version"], capture_output=True, text=True).stdout.strip()
                self.shown.put(window, version)
                print(json.dumps({"picture": self.shown.number, "of": version, "seconds": round(time.monotonic() - began, 1)}), flush=True)
                if self.serve(window, sessions, stamp, version) == "stop":
                    return

    def serve(self, window: captures.ProductWindow, sessions: dict[str, str], stamp: tuple[int, int] | None, version: str) -> str:
        watch = subprocess.Popen([str(captures.LICO), "wait", "change", str(captures.LICO)], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        drawn = window.frames()
        try:
            while True:
                if self.stamp() not in (stamp, None):
                    return "build"
                ready, _, _ = select.select([self.door, watch.stdout], [], [], 1.0)
                if watch.stdout in ready:
                    watch.wait()
                    while self.stamp() is None:  # (between the old file and the new one)
                        time.sleep(0.05)
                    watch = subprocess.Popen(watch.args, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
                if self.door in ready and (word := self.answer(window, sessions, version)):
                    return word
                if not ready and drawn != (drawn := window.frames()):  # the window went on by itself: an answer came, a clock moved
                    self.shown.put(window, version)
        finally:
            watch.kill()
            watch.wait()

    def answer(self, window: captures.ProductWindow, sessions: dict[str, str], version: str) -> str | None:
        """One question at the door. The word that ends this window, if it is one."""
        guest, _ = self.door.accept()
        with guest, guest.makefile("rw") as talk:
            guest.settimeout(10)
            word = None
            try:
                step = json.loads(talk.readline())
                reply: dict = {"ok": 1}
                if step.get("stop"):
                    word = "stop"
                elif step.get("again"):
                    self.steps, word = [], "again"
                elif "png" in step:
                    shutil.copyfile(self.folder / "now.png", step["png"])
                else:
                    said = one_step(window, sessions, step)
                    if "ui" in step:
                        reply["said"] = said
                    else:
                        self.steps.append(step)
                        self.shown.put(window, version)
                        reply["picture"] = self.shown.number
            except (OSError, ValueError, KeyError, IndexError, TypeError, AttributeError, TimeoutError, StopIteration, subprocess.CalledProcessError) as why:
                reply = {"ok": 0, "why": repr(why)}
            with contextlib.suppress(OSError):
                talk.write(json.dumps(reply, ensure_ascii=False) + "\n")
                talk.flush()
        return word

    def close(self) -> None:
        self.door.close()
        (self.folder / "demo.sock").unlink(missing_ok=True)
        self.server.shutdown()
        self.server.server_close()


def ask(folder: Path, step: dict) -> dict:
    with socket.socket(socket.AF_UNIX) as conn:
        conn.settimeout(30)
        conn.connect(str(folder / "demo.sock"))
        with conn.makefile("rw") as talk:
            talk.write(json.dumps(step) + "\n")
            talk.flush()
            return json.loads(talk.readline())


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="python -m lico_measure.demo", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("what", choices=["run", "do", "stop"])
    parser.add_argument("steps", nargs="*")
    parser.add_argument("--binary", type=Path, default=LICO)
    parser.add_argument("--folder", type=Path, default=HOME)
    parser.add_argument("--port", type=int, default=PORT)
    asked = parser.parse_intermixed_args(argv)
    if asked.what != "run":
        for step in [json.loads(s) for s in asked.steps] if asked.what == "do" else [{"stop": True}]:
            reply = ask(asked.folder, step)
            print(json.dumps(reply, ensure_ascii=False))
            if reply["ok"] != 1:
                return 1
        return 0
    with contextlib.suppress(OSError):
        ask(asked.folder, {"ui": "frame.frames"})
        print("a demo runs already")
        return 1
    captures.LICO = asked.binary.resolve()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))  # (so that the window, its host and its display are ended too)
    demo = Demo(asked.folder, asked.port)
    print(f"http://127.0.0.1:{demo.server.server_address[1]}/", flush=True)
    try:
        demo.run()
    finally:
        demo.close()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
