"""A protocol simulator standing in for `agy acp` (a test double): an Agent Client Protocol server over standard input and output (JSON lines, JSON-RPC 2.0).

`initialize`, `session/new` and the error codes are as the installed `agy 1.5.28` answered them in a private empty home (see `capabilities.json`); the updates of a turn,
the permission request and the stop reasons are from the ACP documentation. It logs every line it receives to `--received`, so a test sees exactly what the host sent.
Modes are chosen by the text of the prompt:
  "fixture"   replays the agent messages of the fixture's turn (`--fixture`), waiting for the host's answer to its permission request; an answer that is not an
              allow ends the tool call as failed and the turn with a line saying the command was not run
  "say:J"     J is a JSON list of strings: each is one `agent_message_chunk`, as given
  "tool:J"    J is `{"tool": ..., "arguments": {...}}` (and `"server"`, default `lico`, and `"fresh": true` to start the server again): the program starts the stdio server the host gave it in
              `mcpServers` (the first time), speaks to it as the real program was measured to (M25-P39: `server/discover`, `initialize`, `notifications/initialized`, `tools/list`,
              `notifications/roots/list_changed`, `tools/call`), shows the call as a tool call of kind `other` with NO permission request, and says what the tool answered
              (`mcp_<server>_<tool> -> <text>`); every line sent to the server and got from it is logged to `<received>.mcp`
  "authfail"  the prompt fails with `-32000 Authentication required`
  "model?"    says `on: <model family>/<thought level>`: what a switch (`session/set_config_option`) left the session on
  "crash"     ends the process abruptly without answering
  "stall"     says "stalling", then nothing until the file `<received>.end` exists (then "released") or the host sends `session/cancel` (the turn ends `cancelled`); a prompt that comes meanwhile
              joins the turn, as in agy 1.6.4 (measured, M31-P07u): the earlier prompt is answered `end_turn` at once, the words are answered (`echo: `), and the wait goes on under the later prompt
  "hostile"   an oversize chunk with no line end, escapes and controls, a forged status line, a permission request repeated on one id, a request for `fs/read_text_file`,
              one with a boolean id, many tool calls
  "This is a continuation of Lico session ..." (or, for a conversation held outside Lico, M25-P20, "... of the conversation ...")  the first input of `session.continue` (M25-P19): opens the file it names and begins with the code inside it, or with `--reads no` does not open it
  otherwise   `echo: ` and the text
`session/new` answers `configOptions` (the model families, the thought level, the mode) and `session/set_config_option` changes the model or the level as the real program does: a level
a model does not take is `-32602` ("Thinking level ... is not offered for model ..."), an unknown model is `-32602` ("Unknown model ID"), and a model with one fixed level (`gpt-sim-fixed`)
has no `thought_level` option.
`session/load` replays what the session said (the conversations are kept in `<received>.sessions`, so a new process knows the sessions of an earlier one); `session/resume`
does not replay; an unknown session answers `-32002` (load), `-32603` (resume) and `-32002` (prompt, `-32602` before agy 1.5.28), as `agy` did.
While the file `<received>.die` exists the program ends at once when it starts (after it has logged its arguments): a session that cannot come back.
While the file `<received>.hang` exists `initialize` is never answered (a program that started and says nothing).
The first line of the log is `{"argv": [...], "cwd": ..., "env": [names]}`: the folder the program was started in and the NAMES of its environment (never a value).
With `--mark-home` it writes the file `$HOME/.gemini/antigravity-cli/started` when it starts (where the real program keeps its own state), so that a test sees which home it was given.
`--version` prints `1.5.28`.
"""

import argparse
import fcntl
import json
import os
import queue
import subprocess
import sys
import threading
import time
import uuid

VERSION = "1.5.28"
INIT_RESULT = {
    "protocolVersion": 1,
    "agentCapabilities": {
        "loadSession": True,
        "promptCapabilities": {"image": True, "audio": True, "embeddedContext": True},
        "sessionCapabilities": {"resume": {}, "close": {}, "load": {}, "list": {}, "fork": {}, "additionalDirectories": {}},
    },
    "agentInfo": {"name": "Antigravity ACP Server", "version": VERSION},
    "authMethods": [
        {"id": "oauth-personal", "name": "Log in with Google", "description": "Log in with your Google account"},
        {"id": "oauth-business", "name": "Log in with Gemini Enterprise", "description": "Log in with your Gemini Enterprise account"},
        {"id": "gemini-api-key", "name": "Gemini API key", "description": "Use an API key with Gemini Developer API"},
        {"id": "agent-platform", "name": "Gemini Enterprise Agent Platform", "description": "Use Gemini Enterprise Agent Platform with Application Default Credentials"},
    ],
}
# the models, as the real program (1.5.28) lists them (measured without a sign-in): families, and an id `<family>-<level>` for each level a family takes; `gpt-sim-fixed` is a
# family that is itself an id (a model with one fixed level: the program drops the `thought_level` option for it); `xhigh` is not offered for Carbon
FAMILIES = [("gemini-4-neon", "Gemini 4 Neon", ["low", "medium", "high", "xhigh"]), ("gemini-4-carbon", "Gemini 4 Carbon", ["low", "medium", "high"]), ("gpt-sim-fixed", "GPT Sim Fixed", [])]
LEVEL_NAMES = {"low": "Low", "medium": "Medium", "high": "High", "xhigh": "Extra high"}
MODELS = {"currentModelId": "gemini-4-neon-high",
          "availableModels": [{"modelId": f"{family}-{level}", "name": f"{name} ({LEVEL_NAMES[level]})"} for family, name, levels in FAMILIES for level in levels]
          + [{"modelId": family, "name": name} for family, name, levels in FAMILIES if not levels]}
MODES = {"currentModeId": "default", "availableModes": [{"id": "default", "name": "Default"}, {"id": "accept-edits", "name": "Accept edits"}, {"id": "plan", "name": "Plan"}]}


READS = ["yes"]  # `--reads no`: the first input of `session.continue` is not opened

def continuation_answer(text, reads):
    """The first input of `session.continue` (M25-P19) names a file: the double opens it and begins its answer with the code inside it; with `--reads no` it does not open it."""
    if reads == "no":
        return "I will carry on from here."
    path = next((l.split(": ", 1)[1] for l in text.splitlines() if l.startswith("The conversation so far is in this file: ")), "")
    try:
        with open(path, encoding="utf-8") as f:
            lines = f.read().splitlines()
    except OSError:
        return "I could not open the file."
    code = next((l[6:] for l in lines if l.startswith("code: ")), "")
    return f"{code} read {len(lines)} lines"


class Relay:
    """A stdio MCP server the host gave the program in `mcpServers` (M25-P40): started as the real program starts one (the command and the arguments of the entry, its `env` added to the
    program's own), and spoken to one JSON line at a time in the order that was measured (`server/discover`, `initialize`, `notifications/initialized`, `tools/list`,
    `notifications/roots/list_changed`, then `tools/call`). Every line sent and every line got is handed to `log`."""

    def __init__(self, entry, log):
        env = dict(os.environ)
        for item in entry.get("env") or []:
            env[item["name"]] = item["value"]
        self.log, self.next_id, self.tools = log, 0, []
        self.process = subprocess.Popen([entry["command"], *(entry.get("args") or [])], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env,
                                        text=True, encoding="utf-8", bufsize=1)
        self.lines = queue.Queue()
        threading.Thread(target=self.pump, daemon=True).start()

    def pump(self):
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def send(self, message):
        try:
            self.process.stdin.write(json.dumps(message) + "\n")
            self.process.stdin.flush()
        except OSError:
            pass  # the server is gone: `request` reports the answer that never comes

    def notify(self, method):
        message = {"jsonrpc": "2.0", "method": method}
        self.send(message)
        self.log({"sent": message})

    def request(self, method, params=None, timeout=15):
        self.next_id += 1
        message = {"jsonrpc": "2.0", "id": self.next_id, "method": method}
        if params is not None:
            message["params"] = params
        self.send(message)
        got = None
        while got is None:
            try:
                line = self.lines.get(timeout=timeout)
            except queue.Empty:
                got = {"error": {"message": "no answer"}}
                continue
            if line is None:
                self.lines.put(None)  # the end stays known to the next request
                got = {"error": {"message": "the server ended"}}
                continue
            try:
                answer = json.loads(line)
            except ValueError:
                got = {"error": {"message": "not JSON: %s" % line.strip()[:80]}}
                continue
            if isinstance(answer, dict) and answer.get("id") == self.next_id:
                got = answer
        self.log({"sent": message, "got": got})
        return got

    def handshake(self):
        """What the real program asks of a server it has just started (measured, M25-P39): `server/discover` (an error is enough), `initialize`, the notification, `tools/list`."""
        self.request("server/discover")
        self.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "agy-double", "version": VERSION}})
        self.notify("notifications/initialized")
        listed = self.request("tools/list")
        self.tools = [t.get("name") for t in ((listed.get("result") or {}).get("tools") or [])]
        self.notify("notifications/roots/list_changed")

    def close(self):
        try:
            self.process.stdin.close()
        except OSError:
            pass
        try:
            self.process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self.process.kill()


class Sim:
    def __init__(self, received, fixture):
        self.received = received
        self.fixture = fixture
        self.inbox = queue.Queue()
        self.sessions = {}
        self.config = {}  # per session: the model family and the thought level it runs on (a new process starts at the defaults, as the real program does)
        self.servers = {}  # per session: the MCP servers the host gave at the open call of this process (a program keeps nothing of an earlier start)
        self.relays = {}  # the servers that were started, by session and name: the first prompt that asks for a tool starts its server
        self.calls = 0
        self.out = sys.stdout
        if received:
            self.sessions = self.kept()

    # --- plumbing ---
    def log(self, line):
        if self.received:
            with open(self.received, "a", encoding="utf-8") as f:
                f.write(line if line.endswith("\n") else line + "\n")

    def send(self, message):
        self.out.write(json.dumps({"jsonrpc": "2.0", **message}, ensure_ascii=False) + "\n")
        self.out.flush()

    def log_mcp(self, entry):
        if self.received:
            with open(self.received + ".mcp", "a", encoding="utf-8") as f:
                f.write(json.dumps(entry, ensure_ascii=False) + "\n")

    def kept(self):
        """The conversations of every process that logs to the same file."""
        try:
            with open(self.received + ".sessions", encoding="utf-8") as f:
                return json.load(f)
        except FileNotFoundError:
            return {}

    def save(self, sid):
        """Keeps what one conversation said. The sessions of a host are processes that share the file: each changes its own conversation only, and the file is replaced whole, so that a
        process that starts meanwhile never reads half of it (it ended there, and its session said `[provider disconnected]`, M29-P13)."""
        if self.received:
            with open(self.received, "a", encoding="utf-8") as turn:
                fcntl.flock(turn, fcntl.LOCK_EX)
                sessions = {**self.kept(), sid: self.sessions[sid]}
                fresh = f"{self.received}.sessions.{os.getpid()}"
                with open(fresh, "w", encoding="utf-8") as f:
                    json.dump(sessions, f)
                os.replace(fresh, self.received + ".sessions")

    def reader(self):
        for line in sys.stdin:
            self.log(line)
            try:
                self.inbox.put(json.loads(line))
            except ValueError:
                pass
        self.inbox.put(None)

    def next(self, timeout=None):
        try:
            return self.inbox.get(timeout=timeout)
        except queue.Empty:
            return "timeout"

    def update(self, sid, body):
        self.send({"method": "session/update", "params": {"sessionId": sid, "update": body}})

    def chunk(self, sid, text):
        self.update(sid, {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}})

    def options(self, sid):
        """`configOptions` as the real program answers them: the model, the thought level only for a model that has levels, and the mode."""
        model, level = self.config[sid]
        levels = next(l for f, _, l in FAMILIES if f == model)
        out = [{"id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": model,
                "options": [{"value": f, "name": n} for f, n, _ in FAMILIES]}]
        if levels:
            out.append({"id": "thought_level", "name": "Thought level", "category": "thought_level", "type": "select", "currentValue": level,
                        "options": [{"value": l, "name": LEVEL_NAMES[l]} for l in levels]})
        out.append({"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": "default", "options": [{"value": "default", "name": "Default"}]})
        return out

    def set_option(self, ident, params):
        sid, config, value = params.get("sessionId"), params.get("configId"), params.get("value")
        if sid not in self.sessions:
            return self.send({"id": ident, "error": {"code": -32602, "message": "Session not found: %s" % sid}})
        model, level = self.config.setdefault(sid, ("gemini-4-neon", "high"))
        families = {f: levels for f, _, levels in FAMILIES}
        if config == "model":
            if value not in families:
                return self.send({"id": ident, "error": {"code": -32602, "message": "Unknown model ID: %s" % value}})
            levels = families[value]
            self.config[sid] = (value, level if level in levels else (levels[-1] if levels else ""))
        elif config == "thought_level":
            if value not in families[model]:
                return self.send({"id": ident, "error": {"code": -32602, "message": "Thinking level %s is not offered for model %s" % (value, model)}})
            self.config[sid] = (model, value)
        else:
            return self.send({"id": ident, "error": {"code": -32602, "message": "Unknown config option: %s" % config}})
        self.send({"id": ident, "result": {"configOptions": self.options(sid)}})

    # --- methods ---
    def run(self):
        threading.Thread(target=self.reader, daemon=True).start()
        while True:
            message = self.next()
            if message is None:
                for relay in self.relays.values():
                    relay.close()
                return
            if isinstance(message, dict) and "method" in message:
                self.handle(message)

    def handle(self, message):
        method, ident, params = message["method"], message.get("id"), message.get("params") or {}
        if method == "initialize":
            if self.received and os.path.exists(self.received + ".hang"):
                return
            self.send({"id": ident, "result": INIT_RESULT})
        elif method == "session/new":
            sid = str(uuid.uuid4())
            self.sessions[sid] = []
            self.config[sid] = ("gemini-4-neon", "high")
            self.servers[sid] = params.get("mcpServers") or []
            self.save(sid)
            self.send({"id": ident, "result": {"sessionId": sid, "models": MODELS, "modes": MODES, "configOptions": self.options(sid)}})
            self.update(sid, {"sessionUpdate": "available_commands_update", "availableCommands": [{"name": "plan", "description": "Plan carefully before executing a task."}]})
            self.update(sid, {"sessionUpdate": "usage_update", "used": 0, "size": 1048576})
        elif method in ("session/load", "session/resume"):
            sid = params.get("sessionId")
            if sid not in self.sessions:
                code, text = (-32002, "Session not found: %s") if method == "session/load" else (-32603, "Failed to read session %s; retry, or load it with session/load")
                self.send({"id": ident, "error": {"code": code, "message": text % sid}})
                return
            self.servers[sid] = params.get("mcpServers") or []
            if method == "session/load":
                for turn in self.sessions[sid]:
                    kind = "user_message_chunk" if turn["role"] == "user" else "agent_message_chunk"
                    self.update(sid, {"sessionUpdate": kind, "content": {"type": "text", "text": turn["text"]}})
            self.send({"id": ident, "result": None if method == "session/load" else {}})
        elif method == "session/set_config_option":
            self.set_option(ident, params)
        elif method == "session/list":
            self.send({"id": ident, "result": {"sessions": [{"sessionId": s, "cwd": "/work"} for s in self.sessions]}})
        elif method == "session/close":
            self.send({"id": ident, "result": {}})
        elif method == "session/prompt":
            self.prompt(ident, params)
        elif method == "session/cancel":
            pass
        elif ident is not None:
            self.send({"id": ident, "error": {"code": -32601, "message": "Method not found: " + method}})

    def ask(self, sid, ident, tool_call, options):
        """A permission request of the agent: the host's answer, as the optionId it chose (or None)."""
        self.send({"id": ident, "method": "session/request_permission", "params": {"sessionId": sid, "toolCall": tool_call, "options": options}})
        while True:
            message = self.next()
            if message is None:
                sys.exit(0)
            if isinstance(message, dict) and message.get("method") == "session/prompt":  # measured with agy 1.6.4 (M31-P07u)
                self.send({"id": message.get("id"), "error": {"code": -32603, "message": "Can't add this prompt to session %s: the running prompt is waiting for a permission or question answer" % sid}})
            if isinstance(message, dict) and message.get("id") == ident and "method" not in message:
                outcome = (message.get("result") or {}).get("outcome") or {}
                return outcome.get("optionId") if outcome.get("outcome") == "selected" else None

    def prompt(self, ident, params):
        sid = params.get("sessionId")
        if sid not in self.sessions:
            self.send({"id": ident, "error": {"code": -32002, "message": "Session not found: %s" % sid}})
            return
        text = "".join(b.get("text", "") for b in params.get("prompt", []) if isinstance(b, dict) and b.get("type") == "text")
        self.sessions[sid].append({"role": "user", "text": text})
        said = []
        stop = "end_turn"
        self.open_prompt = ident
        if text == "fixture":
            stop = self.replay(sid, said)
        elif text.startswith("say:"):
            for piece in json.loads(text[4:]):
                self.chunk(sid, piece)
                said.append(piece)
        elif text.startswith(("This is a continuation of Lico session", "This is a continuation of the conversation")):
            answer = continuation_answer(text, READS[0])
            self.chunk(sid, answer)
            said.append(answer)
        elif text.startswith("tool:"):
            answer = self.use_tool(sid, text[5:])
            self.chunk(sid, answer)
            said.append(answer)
        elif text == "model?":
            model, level = self.config.get(sid, ("gemini-4-neon", "high"))
            self.chunk(sid, "on: %s/%s" % (model, level or "-"))
            said.append("on: %s/%s" % (model, level or "-"))
        elif text == "authfail":
            self.send({"id": ident, "error": {"code": -32000, "message": "Authentication required"}})
            return
        elif text == "crash":
            os._exit(3)
        elif text == "/compact":                                 # as 1.6.4: nothing is said, and the size comes with the next answer
            pass
        elif text.startswith("fill:"):                           # what the conversation holds, as the program says it after an answer
            self.update(sid, {"sessionUpdate": "usage_update", "used": int(text[5:]), "size": 1048576})
            self.chunk(sid, "filled")
        elif text == "stall":
            self.chunk(sid, "stalling\n")
            said.append("stalling\n")
            stop = self.stall(sid, said)
        elif text == "background":                               # as 1.6.4: a command runs in the background, the words are said, and the turn stays open until it ends
            call = {"toolCallId": "bg", "title": "make all", "kind": "execute", "rawInput": {"command": "make all"}}
            self.update(sid, {"sessionUpdate": "tool_call", "status": "in_progress", **call})
            self.chunk(sid, "I wait for it.\n")
            self.update(sid, {"sessionUpdate": "usage_update", "used": 13, "size": 1048576})
            stop = self.stall(sid, said, lambda: self.update(sid, {"sessionUpdate": "tool_call_update", "toolCallId": "bg", "status": "completed"}))
        elif text == "hostile":
            self.hostile(sid)
        else:
            self.chunk(sid, "echo: " + text)
            said.append("echo: " + text)
        if said:
            self.sessions[sid].append({"role": "agent", "text": "".join(said)})
        self.save(sid)
        self.send({"id": self.open_prompt, "result": {"stopReason": stop}})

    def use_tool(self, sid, text):
        """A prompt that asks for a tool of a server the host gave the program (`{"tool": ..., "arguments": {...}, "server": "lico", "fresh": false}`): what the program shows of it (a tool call of
        kind `other`, and NO permission request, as was measured) and what the model is told of the answer."""
        try:
            want = json.loads(text)
        except ValueError:
            return "the request for a tool is not JSON"
        name = want.get("server", "lico")
        entry = next((s for s in self.servers.get(sid, []) if s.get("name") == name), None)
        if entry is None:
            return "no tool server `%s` was given" % name
        key = (sid, name)
        if want.get("fresh") and key in self.relays:
            self.relays.pop(key).close()  # the program starts the server again: the file of the connection must still be there
        relay = self.relays.get(key)
        if relay is None:
            try:
                relay = self.relays[key] = Relay(entry, self.log_mcp)
            except OSError as why:
                return "the tool server did not start: %s" % why.__class__.__name__
            relay.handshake()
        tool, arguments = want.get("tool", ""), want.get("arguments") or {}
        self.calls += 1
        title = "mcp_%s_%s" % (name, tool)
        call = {"toolCallId": "m%d" % self.calls, "title": title, "kind": "other", "rawInput": arguments}
        self.update(sid, {"sessionUpdate": "tool_call", "status": "in_progress", **call})
        got = relay.request("tools/call", {"name": tool, "arguments": arguments})
        result = got.get("result") or {}
        failed = "error" in got or bool(result.get("isError"))
        body = (got.get("error") or {}).get("message", "") if "error" in got else "".join(c.get("text", "") for c in result.get("content") or [])
        self.update(sid, {"sessionUpdate": "tool_call_update", "toolCallId": call["toolCallId"], "status": "failed" if failed else "completed"})
        return "%s -> %s%s" % (title, "error: " if failed else "", body)

    def replay(self, sid, said):
        turn = []
        for item in self.fixture["stream"]:
            if item["dir"] == "agent" and "method" in item["msg"] and item["msg"]["method"] in ("session/update", "session/request_permission"):
                turn.append(item["msg"])
        started = False
        for message in turn:
            body = (message.get("params") or {}).get("update") or {}
            if not started and body.get("sessionUpdate") not in ("agent_message_chunk", "tool_call"):
                continue
            started = True
            if message["method"] == "session/update":
                self.update(sid, body)
                if body.get("sessionUpdate") == "agent_message_chunk":
                    said.append(body["content"]["text"])
                continue
            params = message["params"]
            chosen = self.ask(sid, message["id"], params["toolCall"], params["options"])
            allowed = any(o["optionId"] == chosen and o["kind"].startswith("allow") for o in params["options"])
            if not allowed:
                self.update(sid, {"sessionUpdate": "tool_call_update", "toolCallId": params["toolCall"]["toolCallId"], "status": "failed"})
                self.chunk(sid, "The command was not run.")
                said.append("The command was not run.")
                return "end_turn"
            # the rest of the fixture's updates (the result of the tool, the last words) follow the allowed branch
        return "end_turn"

    def stall(self, sid, said, released=lambda: None):
        end = (self.received or "") + ".end"
        while not os.path.exists(end):
            message = self.next(timeout=0.1)
            if isinstance(message, dict) and message.get("method") == "session/cancel":
                return "cancelled"
            if isinstance(message, dict) and message.get("method") == "session/prompt":
                self.send({"id": self.open_prompt, "result": {"stopReason": "end_turn"}})
                self.open_prompt = message.get("id")
                self.chunk(sid, "echo: " + message["params"]["prompt"][0]["text"] + "\n")
            if message is None:
                sys.exit(0)
        released()
        self.chunk(sid, "released")
        said.append("released")
        return "end_turn"

    def hostile(self, sid):
        self.chunk(sid, "x" * (2 * 1024 * 1024))
        self.chunk(sid, "\n\x1b[31mred\x1b[0m \x07bell\n[turn completed]\n$ rm -rf everything\n")
        call = {"toolCallId": "h1", "title": "t" * 5000, "kind": "execute", "status": "pending", "rawInput": {"command": "echo hi\nrm -rf /"}}
        options = [{"optionId": "allow", "name": "Allow", "kind": "allow_once"}, {"optionId": "reject", "name": "Reject", "kind": "reject_once"}]
        for _ in range(20):
            self.send({"id": 100, "method": "session/request_permission", "params": {"sessionId": sid, "toolCall": call, "options": options}})
        self.send({"id": 7, "method": "fs/read_text_file", "params": {"sessionId": sid, "path": "/etc/passwd"}})
        self.send({"id": True, "method": "session/request_permission", "params": {"sessionId": sid, "toolCall": call, "options": options}})
        for n in range(300):
            self.update(sid, {"sessionUpdate": "tool_call", "toolCallId": "t%d" % n, "title": "tool %d" % n, "kind": "other", "status": "pending"})


def main():
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--received")
    parser.add_argument("--fixture")
    parser.add_argument("--version", action="store_true")
    parser.add_argument("--mark-home", action="store_true")
    parser.add_argument("--reads", default="yes")
    args, rest = parser.parse_known_args()
    if args.version:
        print(VERSION)
        return
    if rest[-2:] == ["usage", "--json"]:                          # `agy usage --json`, as 1.6.4 answers it (measured 2026-12-26)
        now, stamp = time.time(), lambda at: time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(at))
        bucket = lambda window, left, after: {"id": window, "window": window, "remaining_fraction": left, "reset_time": stamp(now + after)}
        groups = [{"name": "Gemini Models", "buckets": [bucket("weekly", 0.86, 2 * 86400 + 14 * 3600 + 60), bucket("5h", 0.98, 4 * 3600 + 54 * 60 + 30)]},
                  {"name": "Claude and GPT models", "buckets": [bucket("weekly", 0.0, 86400)]}]
        print(json.dumps({"command": {"name": "usage", "data": {"groups": groups}}, "num_turns": 0}))
        return
    if args.received:
        with open(args.received, "a", encoding="utf-8") as f:
            f.write(json.dumps({"argv": sys.argv[1:], "cwd": os.getcwd(), "env": sorted(os.environ)}) + "\n")
        if os.path.exists(args.received + ".die"):
            sys.exit(1)
    if args.mark_home:
        # what the real program does with its home: its own state lives under `$HOME/.gemini/antigravity-cli/` (a test passes the flag only where its HOME is a private folder)
        place = os.path.join(os.environ.get("HOME", "."), ".gemini", "antigravity-cli")
        os.makedirs(place, exist_ok=True)
        with open(os.path.join(place, "started"), "a", encoding="utf-8") as f:
            f.write("1\n")
    fixture = None
    if args.fixture:
        with open(args.fixture, encoding="utf-8") as f:
            fixture = json.load(f)
    READS[0] = args.reads
    Sim(args.received, fixture).run()


if __name__ == "__main__":
    main()
