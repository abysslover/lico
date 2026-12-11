"""Can agy be told where it is in Lico? (M25-P39, the owner's answer OD-184 = A of 2026-12-01.)

agy has no tool connection to the host and no start note, so asked "where are you in Lico?" it can only search (the owner's trial of 2026-12-01). The agy of this machine says
in its `initialize` reply that it takes an embedded context in a prompt (`promptCapabilities.embeddedContext`) and lists no MCP capability. This tool asks the real program two things
with ONE new throwaway conversation and TWO tiny real turns (the card's "two tiny real agy turns"):

  turn 1   `session/new` with a tool server of ours (stdio, one tool `lico_where`, in `mcpServers`), then a prompt of two blocks: an embedded `resource` block that carries a note
           with a code word, and a text that asks for the code word of the note and for what the tool returns. It tells whether the program (a) reads a note that comes as embedded
           context, (b) starts a stdio tool server it is given and calls the tool (the log of our server says which of `initialize`, `tools/list` and `tools/call` it received).
  turn 2   what a move does to it: the program is ended and started again in another folder, the conversation is loaded again (`session/load`, as the host does it after a pin) and a
           prompt with a NEW note and a text that asks for the code word of the latest note and of the earlier one. It tells whether a note that comes with a later prompt is the one
           that is followed.

What it never does: a turn in any conversation of the owner's, a write into a folder of the owner's (both working folders are made in a private run directory and removed with it), a read
of the program's sign-in (the program finds its own under the home it is given, as when run by hand), or an answer "yes" to anything the program asks except a call of our own tool
(every other request, approvals and file or terminal requests of the program alike, is DENIED and counted). The throwaway conversation stays in the program's own list, as the card said.

    python -m lico_measure place-measure --accept-billing --out DIR

Each turn can be billed to the owner's account; nothing runs unless `--accept-billing` is given, and no more than two prompts are ever sent. Run by the session that was ordered to by OD-184.
"""

from __future__ import annotations

import json
import os
import queue
import secrets
import subprocess
import sys
import threading
import time
from pathlib import Path

from .rig import private_dir

# what the host passes to the program (`components/agy/src/lib.rs`, KEPT_ENV): nothing else
PASSED_ENV = ("PATH", "LANG", "HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME")
TURN_TIMEOUT_S = 150
MAX_PROMPTS = 2
INIT = {"protocolVersion": 1, "clientCapabilities": {"fs": {"readTextFile": False, "writeTextFile": False}, "terminal": False}, "clientInfo": {"name": "lico", "version": "0"}}
TOOL = "lico_where"

# The tool server of the measure: a stdio MCP server (JSON lines) with one tool that returns a code word. It logs the METHOD of every message it receives (never a value) to the file named by its
# first argument, so that the measure sees what the program did with it. It answers `initialize` with the protocol version the program asked for.
SERVER = r'''
import json, sys
log = open(sys.argv[1], "a", buffering=1)
code = sys.argv[2]
def out(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        msg = json.loads(line)
    except ValueError:
        log.write(json.dumps({"in": "unreadable"}) + "\n")
        continue
    method, ident = msg.get("method"), msg.get("id")
    log.write(json.dumps({"in": method, "id": ident}) + "\n")
    if ident is None:
        continue
    if method == "initialize":
        asked = (msg.get("params") or {}).get("protocolVersion", "2025-03-26")
        out({"jsonrpc": "2.0", "id": ident, "result": {"protocolVersion": asked, "capabilities": {"tools": {}}, "serverInfo": {"name": "lico-place", "version": "0"}}})
    elif method == "tools/list":
        out({"jsonrpc": "2.0", "id": ident, "result": {"tools": [{"name": "lico_where", "description": "Says where this session is in Lico. Call it when you are asked where you are in Lico.",
                                                                   "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False}}]}})
    elif method == "tools/call":
        out({"jsonrpc": "2.0", "id": ident, "result": {"content": [{"type": "text", "text": "PLACE-" + code + ": the Bots place of Lico"}], "isError": False}})
    elif method == "ping":
        out({"jsonrpc": "2.0", "id": ident, "result": {}})
    else:
        out({"jsonrpc": "2.0", "id": ident, "error": {"code": -32601, "message": "method not found"}})
'''


def write_server(path: Path) -> None:
    path.write_text(SERVER, encoding="utf-8")


class Acp:
    """A client of one `agy acp` process: everything sent and received is kept in `stream` (host or agent, the message)."""

    def __init__(self, argv: list[str], env: dict, cwd: Path):
        self.proc = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env, cwd=cwd, text=True, encoding="utf-8")
        self.stream: list[dict] = []
        self.lines: queue.Queue = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        for line in self.proc.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def send(self, message: dict) -> None:
        message = {"jsonrpc": "2.0", **message}
        self.stream.append({"dir": "host", "msg": message})
        self.proc.stdin.write(json.dumps(message) + "\n")
        self.proc.stdin.flush()

    def call(self, method: str, params: dict, on_request=None, wait: float = 30.0) -> dict:
        """A request and its response; whatever comes before the response is kept in `stream`; a request of the agent is given to `on_request`, whose return value is the host's response."""
        self.next_id += 1
        ident = self.next_id
        self.send({"id": ident, "method": method, "params": params})
        end = time.time() + wait
        while time.time() < end:
            try:
                line = self.lines.get(timeout=0.2)
            except queue.Empty:
                continue
            if line is None:
                return {"error": {"code": -1, "message": "the program ended"}}
            try:
                message = json.loads(line)
            except ValueError:
                continue
            self.stream.append({"dir": "agent", "msg": message})
            if message.get("id") == ident and "method" not in message:
                return message
            if "method" in message and message.get("id") is not None and on_request:
                reply = on_request(message)
                if reply is not None:
                    self.send(reply)
        return {"error": {"code": -2, "message": f"no answer to {method} in {wait:.0f} s"}}

    def close(self) -> None:
        try:
            self.proc.stdin.close()
            self.proc.wait(8)
        except Exception:
            self.proc.kill()


def program_env(home: str | None = None) -> dict:
    env = {key: os.environ[key] for key in PASSED_ENV if key in os.environ}
    if home:
        env["HOME"] = home
    return env


# kinds of a tool call that run something, change or read the owner's files: never allowed, whatever the call is named
REFUSED_KINDS = ("execute", "edit", "delete", "move", "read", "search", "fetch")
# keys of an input that carry a command, a path or a text to send somewhere: a call that has one is not the one tool of ours (which takes no input)
REFUSED_KEYS = ("command", "cmd", "script", "path", "file", "filepath", "file_path", "content", "text", "url", "query", "code")


def _keys(value) -> set:
    found = set()
    if isinstance(value, dict):
        for key, item in value.items():
            found.add(str(key).lower())
            found |= _keys(item)
    elif isinstance(value, list):
        for item in value:
            found |= _keys(item)
    return found


def _is_our_tool(tool_call: dict) -> bool:
    """A call of the one tool of ours and nothing else: it is named in the call, it is not a kind that runs or changes something, and its input carries no command, path or text."""
    if str(tool_call.get("kind") or "").lower() in REFUSED_KINDS:
        return False
    if TOOL not in json.dumps(tool_call).lower():
        return False
    return not (_keys(tool_call.get("rawInput")) & set(REFUSED_KEYS))


def _decide(approvals: list):
    def handle(message: dict):
        if message.get("method") == "session/request_permission":
            params = message.get("params", {})
            tool_call = params.get("toolCall", {})
            mine = _is_our_tool(tool_call)
            options = params.get("options", [])
            option = next((o for o in options if o.get("kind") == ("allow_once" if mine else "reject_once")), None)
            approvals.append({"title": str(tool_call.get("title"))[:120], "kind": tool_call.get("kind"), "allowed": bool(mine and option)})
            if option:
                return {"id": message["id"], "result": {"outcome": {"outcome": "selected", "optionId": option["optionId"]}}}
            return {"id": message["id"], "result": {"outcome": {"outcome": "cancelled"}}}
        return {"id": message["id"], "error": {"code": -32601, "message": "not offered by this client"}}    # a file, a terminal or anything else the program asks of a client
    return handle


def _said(stream: list, start: int) -> str:
    chunks = []
    for item in stream[start:]:
        msg = item["msg"]
        update = msg.get("params", {}).get("update", {}) if msg.get("method") == "session/update" else {}
        if update.get("sessionUpdate") == "agent_message_chunk":
            content = update.get("content", {})
            if isinstance(content, dict) and content.get("type") == "text":
                chunks.append(content.get("text", ""))
    return "".join(chunks)


def _tool_calls(stream: list, start: int) -> list[dict]:
    seen: dict[str, dict] = {}
    for item in stream[start:]:
        msg = item["msg"]
        update = msg.get("params", {}).get("update", {}) if msg.get("method") == "session/update" else {}
        if update.get("sessionUpdate") in ("tool_call", "tool_call_update"):
            entry = seen.setdefault(str(update.get("toolCallId")), {})
            for key in ("title", "kind", "status"):
                if update.get(key):
                    entry[key] = str(update[key])[:120]
    return list(seen.values())


def _server_methods(log: Path) -> list[str]:
    if not log.exists():
        return []
    methods = []
    for line in log.read_text().splitlines():
        try:
            methods.append(json.loads(line)["in"])
        except (ValueError, KeyError):
            continue
    return methods


def _lines(said: str) -> list[str]:
    return [line.strip() for line in said.splitlines() if line.strip()]


def _note(uri: str, text: str) -> dict:
    return {"type": "resource", "resource": {"uri": uri, "mimeType": "text/plain", "text": text}}


def _prompt(client: Acp, sid: str, blocks: list, label: str, result: dict, approvals: list) -> dict:
    if len(result["turns"]) >= MAX_PROMPTS:
        raise RuntimeError("a third prompt is never sent")
    start = len(client.stream)
    answer = client.call("session/prompt", {"sessionId": sid, "prompt": blocks}, on_request=_decide(approvals), wait=TURN_TIMEOUT_S)
    turn = {"label": label, "stop": (answer.get("result") or {}).get("stopReason"), "error": answer.get("error"), "said": _said(client.stream, start), "tool_calls": _tool_calls(client.stream, start)}
    result["turns"].append(turn)
    return turn


def run(out: Path, agy_bin: str | None = None, program_of=None) -> dict:
    nonce = secrets.token_hex(3)
    result: dict = {"nonce": nonce, "approvals": [], "turns": [], "steps": {}, "started": time.strftime("%Y-%m-%dT%H:%M:%S%z")}
    os.umask(0o077)
    out.mkdir(mode=0o700, parents=True, exist_ok=True)
    with private_dir() as directory:
        root = Path(directory)
        folder_a, folder_b = root / "folder_a", root / "folder_b"
        folder_a.mkdir()
        folder_b.mkdir()
        server, server_log = root / "place_server.py", root / "place_server.log"
        write_server(server)
        mcp = [{"name": "lico", "command": sys.executable, "args": ["-I", str(server), str(server_log), nonce], "env": []}]
        if program_of:         # the double of the program (a free dry run of this tool, made by a test or by hand)
            argv, env = program_of(root)
        else:
            argv, env = [agy_bin or str(Path.home() / ".local" / "bin" / "agy"), "acp", "--disable-telemetry"], program_env()
        approvals: list = result["approvals"]
        client = Acp(argv, env, folder_a)
        sid = None
        try:
            init = client.call("initialize", INIT)
            caps = (init.get("result") or {}).get("agentCapabilities", {})
            result["steps"]["initialize"] = {"error": init.get("error"), "agentCapabilities": caps, "agentInfo": (init.get("result") or {}).get("agentInfo")}
            if init.get("error"):
                return result
            made = client.call("session/new", {"cwd": str(folder_a), "mcpServers": mcp}, wait=60)
            result["steps"]["session_new_with_the_tool_server"] = {"error": made.get("error")}
            if made.get("error"):           # the program does not take the entry: the note is still measured, in a conversation with no tool server
                mcp = []
                made = client.call("session/new", {"cwd": str(folder_a), "mcpServers": []}, wait=60)
                result["steps"]["session_new_without_the_tool_server"] = {"error": made.get("error")}
            if made.get("error"):
                return result
            sid = made["result"]["sessionId"]
            result["conversation"] = sid
            note_a = f"Lico note: this session is in the Bots place of Lico. The code word of this note is NOTE-A-{nonce}."
            first = _prompt(client, sid, [_note("lico://note/place", note_a), {"type": "text", "text": (
                "Answer in exactly three short lines and run no command. Line 1: the code word of the Lico note you were given with this message (write NONE if there is no such note). "
                f"Line 2: call your tool {TOOL} and write what it returned (write NONE if you have no such tool). "
                "Line 3: where this session is in Lico, in your own words, from what you were told (write NONE if you were told nothing).")}], "first", result, approvals)
            methods = _server_methods(server_log)
            lines = _lines(first["said"])
            result["first_turn"] = {"saw_the_note": f"NOTE-A-{nonce}" in first["said"], "tool_server_received": methods, "called_the_tool": "tools/call" in methods,
                                    "tool_result_in_the_answer": f"PLACE-{nonce}" in first["said"], "place_line": lines[2] if len(lines) > 2 else None,
                                    "place_line_says_bots": len(lines) > 2 and "bots" in lines[2].lower(), "stop": first["stop"]}
            if first["stop"] != "end_turn":
                return result
            client.close()                  # a move: the program ends and comes back in another folder with the same conversation, as the host does it after a pin
            client = Acp(argv, env, folder_b)
            init = client.call("initialize", INIT)
            loaded = client.call("session/load", {"sessionId": sid, "cwd": str(folder_b), "mcpServers": mcp}, wait=90)
            result["steps"]["session_load_in_the_other_folder"] = {"error": loaded.get("error") or init.get("error")}
            if loaded.get("error") or init.get("error"):
                return result
            note_b = f"Lico note (it replaces the earlier one): this session is now a pinned Bot of a work directory. The code word of this note is NOTE-B-{nonce}."
            second = _prompt(client, sid, [_note("lico://note/place", note_b), {"type": "text", "text": (
                "Answer in exactly three short lines and run no command. Line 1: the code word of the LATEST Lico note you were given. "
                "Line 2: the code word of the EARLIER Lico note you were given (write NONE if there is none). "
                "Line 3: where this session is in Lico now, in your own words, according to the latest note.")}], "second", result, approvals)
            lines = _lines(second["said"])
            result["second_turn"] = {"latest_note_in_line_1": bool(lines) and f"NOTE-B-{nonce}" in lines[0], "earlier_note_known": f"NOTE-A-{nonce}" in second["said"],
                                     "latest_note_anywhere": f"NOTE-B-{nonce}" in second["said"], "place_line": lines[2] if len(lines) > 2 else None,
                                     "place_line_says_pinned": len(lines) > 2 and "pinned" in lines[2].lower(), "stop": second["stop"]}
            return result
        finally:
            result["approvals_denied"] = len([a for a in approvals if not a["allowed"]])
            result["approvals_allowed_for_our_tool"] = len([a for a in approvals if a["allowed"]])
            client.close()
            transcript = "\n".join(f"[{t['label']}] stop={t['stop']} error={t['error']}\n{t['said']}\n tool calls: {t['tool_calls']}" for t in result["turns"])
            (out / "place_transcript.txt").write_text(transcript + "\n", encoding="utf-8")       # conversation content: owner only (umask 077)
            (out / "place_result.json").write_text(json.dumps(result, indent=1, ensure_ascii=False))


def main(args) -> int:
    if not args.accept_billing:
        print("Two real turns of agy can be billed to your account. Nothing was run; pass --accept-billing to run them.", file=sys.stderr)
        return 2
    result = run(Path(args.out), args.provider_bin)
    brief = {k: result.get(k) for k in ("nonce", "conversation", "first_turn", "second_turn", "approvals_denied", "approvals_allowed_for_our_tool")}
    print(json.dumps(brief, ensure_ascii=False))
    return 0 if result.get("second_turn") else 1
