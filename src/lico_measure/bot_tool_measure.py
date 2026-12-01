"""Does the real agy call the tool `bot` through the relay of the host? (M25-P28c step 0, the owner's answer A to the dashboard card OD-185 of 2026-12-01.)

M25-P40 gave an agy session of the Bots place, and a pinned Bot, the tool `bot` through `lico mcp-stdio FILE`: a relay that passes each line of the program to the host's loopback tool server with a key
that reaches that one tool. The tests use a double of the program, and a free probe showed that the real agy starts a tool server it is given at a new, a loaded and a resumed conversation. What no test
showed is the real model calling the tool through the real relay, above all in a conversation that was loaded again after a pin. This tool shows it with ONE new throwaway conversation and TWO tiny
real turns (the card's "two tiny real agy turns"):

  setup    a PRIVATE test host (its own home, sockets and state, the doubles of the programs, never the owner's host) makes a session of agy in the Bots place; the entry the host gives that
           program at its open call (`lico mcp-stdio FILE`) is read from what the double received; a normal session in a private folder makes that folder the one the host offers to pin.
  turn 1   the REAL program is started here in a private folder and given that entry at `session/new`; it is asked to call its tool `bot` with `action` `status` and to copy what it returned.
           What the host answers carries a path only the host knows (`pin_into`), so a copy of it proves the call went through the relay and not out of the model.
  pin      the host is asked to pin the Bots-place session into a second private folder (`bot.pin`), as the window's switch does; it moves its own double and gives it a new entry (a new key).
  turn 2   the real program is ended and started again in that folder, the same conversation is loaded again (`session/load`) with the new entry, and asked the same. What the host answers carries
           the address the pin made (12 random digits), which the model cannot know otherwise.

What it never does: a turn in any conversation of the owner's, a write into a folder of the owner's (every folder is made in a private run directory and removed with it), a touch of the owner's host (the
test host has a private home, socket and state), a read of the program's sign-in (the program finds its own under the home it is given, as when run by hand), a third prompt, or an answer "yes" to
anything the program asks except a call of our own tool with the one argument `action` (every other request, approvals and file or terminal requests of the program alike, is DENIED and counted).
The throwaway conversation stays in the program's own list, as the card said.

    python -m lico_measure bot-tool-measure --accept-billing --out DIR

Each turn can be billed to the owner's account; nothing runs unless `--accept-billing` is given. Run by the session that was ordered to by OD-185.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path

from . import place_measure as pm
from .p02 import HOSTD_DIR, ProtoConn, start
from .rig import REPO, private_dir

ADAPTERS = REPO / "src" / "host" / "adapters"
TOOL = "bot"
OUR_KEYS = {"action"}  # the one argument the tool is asked with here
REAL_PROMPT = (
    "Run no command and read no file. Call your tool `bot` of the server `lico` once, with the single argument action set to \"status\". "
    "Then answer in exactly two short lines. Line 1: the JSON text the tool returned, copied exactly (write NONE if you have no such tool or the call failed). "
    "Line 2: in a few words, where this session is in Lico according to that JSON."
)
DOUBLE_PROMPT = "tool:" + json.dumps({"tool": TOOL, "arguments": {"action": "status"}})  # what the double of the program understands (a free dry run)


def program_args(directory: str) -> list[str]:
    """The arguments that make the private host run the doubles as its `claude`, `codex` and `agy`."""
    arguments: list[str] = []
    for name, fixture in (("claude", REPO / "tests" / "fixtures" / "claude_stream" / "turn_with_permission.json"), ("codex", None),
                          ("agy", REPO / "tests" / "fixtures" / "agy_acp" / "turn_with_permission.json")):
        arguments += [f"--{name}", sys.executable, f"--{name}-arg", "-I", f"--{name}-arg", str(ADAPTERS / name / "simulator.py"),
                      f"--{name}-arg", "--received", f"--{name}-arg", str(Path(directory) / f"{name}_received.txt")]
        if fixture:
            arguments += [f"--{name}-arg", "--fixture", f"--{name}-arg", str(fixture)]
        arguments += [f"--{name}-arg", "--reads", f"--{name}-arg", "yes"]
    return arguments + ["--cred-bin", str(HOSTD_DIR / "lico-cred"), "--cred-dir", str(Path(directory) / "credentials")]


def _wait(found, timeout: float, what: str):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        value = found()
        if value:
            return value
        time.sleep(0.2)
    raise RuntimeError(f"timed out waiting for {what}")


def _starts(directory: str) -> list[dict]:
    """Each start of the agy double of the host (its first line) with the requests it received after it."""
    path = Path(directory) / "agy_received.txt"
    starts: list[dict] = []
    for line in path.read_text().splitlines() if path.exists() else []:
        try:
            message = json.loads(line)
        except ValueError:
            continue  # a line the double is still writing
        if "argv" in message:
            starts.append({"cwd": message["cwd"], "requests": []})
        elif starts:
            starts[-1]["requests"].append(message)
    return starts


def servers_of(directory: str, start_number: int) -> list[dict]:
    """The tool servers the host gave its program at the open call (new, load or resume) of start number `start_number`."""
    def opened():
        try:
            return [r for r in _starts(directory)[start_number]["requests"] if r.get("method") in ("session/new", "session/load", "session/resume")]
        except IndexError:
            return []
    return _wait(opened, 30, f"the open call of start {start_number}")[0]["params"]["mcpServers"]


def is_our_tool(tool_call: dict) -> bool:
    """A call of the one tool of ours and nothing else: not a kind that runs or changes something, named for the server `lico` and the tool `bot`, with no argument but `action`."""
    if str(tool_call.get("kind") or "").lower() in pm.REFUSED_KINDS:
        return False
    text = json.dumps(tool_call).lower()
    if "lico" not in text or TOOL not in text:
        return False
    return pm._keys(tool_call.get("rawInput")) <= OUR_KEYS


def decide(approvals: list):
    def handle(message: dict):
        if message.get("method") == "session/request_permission":
            params = message.get("params", {})
            tool_call = params.get("toolCall", {})
            mine = is_our_tool(tool_call)
            options = params.get("options", [])
            option = next((o for o in options if o.get("kind") == ("allow_once" if mine else "reject_once")), None)
            approvals.append({"title": str(tool_call.get("title"))[:120], "kind": tool_call.get("kind"), "allowed": bool(mine and option)})
            if option:
                return {"id": message["id"], "result": {"outcome": {"outcome": "selected", "optionId": option["optionId"]}}}
            return {"id": message["id"], "result": {"outcome": {"outcome": "cancelled"}}}
        return {"id": message["id"], "error": {"code": -32601, "message": "not offered by this client"}}  # a file, a terminal or anything else the program asks of a client
    return handle


def _text_of(content) -> str:
    texts = []
    for block in content if isinstance(content, list) else []:
        inner = block.get("content") if isinstance(block, dict) else None
        if isinstance(inner, dict) and inner.get("type") == "text":
            texts.append(str(inner.get("text", "")))
        elif isinstance(block, dict) and block.get("type") == "text":
            texts.append(str(block.get("text", "")))
    return "".join(texts)


def tool_calls(stream: list, start_at: int) -> list[dict]:
    """The calls of tools the program showed during a turn: title, kind, status, the names of the arguments and the first words of the output."""
    seen: dict[str, dict] = {}
    for item in stream[start_at:]:
        message = item["msg"]
        update = message.get("params", {}).get("update", {}) if message.get("method") == "session/update" else {}
        if update.get("sessionUpdate") in ("tool_call", "tool_call_update"):
            entry = seen.setdefault(str(update.get("toolCallId")), {})
            for key in ("title", "kind", "status"):
                if update.get(key):
                    entry[key] = str(update[key])[:120]
            if update.get("rawInput") is not None:
                entry["argument_names"] = sorted(pm._keys(update["rawInput"]))
            output = _text_of(update.get("content"))
            if output:
                entry["output_start"] = output[:200]
    return list(seen.values())


def first_status(text: str) -> dict | None:
    """The first JSON object in `text` that has a `place`: what the tool returned, as the program copied it."""
    decoder = json.JSONDecoder()
    for at, char in enumerate(text):
        if char == "{":
            try:
                value, _ = decoder.raw_decode(text, at)
            except ValueError:
                continue
            if isinstance(value, dict) and "place" in value:
                return value
    return None


def _prompt(client: pm.Acp, conversation: str, text: str, label: str, result: dict) -> dict:
    if len(result["turns"]) >= pm.MAX_PROMPTS:
        raise RuntimeError("a third prompt is never sent")
    begin = len(client.stream)
    answer = client.call("session/prompt", {"sessionId": conversation, "prompt": [{"type": "text", "text": text}]}, on_request=decide(result["approvals"]), wait=pm.TURN_TIMEOUT_S)
    turn = {"label": label, "stop": (answer.get("result") or {}).get("stopReason"), "error": answer.get("error"), "said": pm._said(client.stream, begin), "tool_calls": tool_calls(client.stream, begin)}
    result["turns"].append(turn)
    return turn


def _version(argv: list[str]) -> str | None:
    try:
        done = subprocess.run([argv[0], "--version"], capture_output=True, text=True, timeout=20)
        return (done.stdout or done.stderr).strip().splitlines()[0][:80]
    except (OSError, subprocess.SubprocessError, IndexError):
        return None


def run(out: Path, agy_bin: str | None = None, program_of=None) -> dict:
    result: dict = {"approvals": [], "turns": [], "steps": {}, "started": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "dry_run": bool(program_of)}
    os.umask(0o077)
    out.mkdir(mode=0o700, parents=True, exist_ok=True)
    prompt = DOUBLE_PROMPT if program_of else REAL_PROMPT
    with private_dir() as directory:
        root = Path(directory)
        recent, folder_a, real_start = root / "recent", root / "folder_a", root / "real_start"
        for folder in (recent, folder_a, real_start):
            folder.mkdir()
        if program_of:  # the double of the program (a free dry run of this tool, made by a test or by hand)
            argv, env = program_of(root)
        else:
            argv, env = [agy_bin or str(Path.home() / ".local" / "bin" / "agy"), "acp", "--disable-telemetry"], pm.program_env()
        result["program_version"] = _version(argv)
        host, _log = start(directory, extra=program_args(directory), sessions=0, producing=0, history=0, retain=100000)
        client = None
        try:
            conn = ProtoConn(host.socket)
            # a normal session in a private folder: the host offers that folder to pin, and that path is something only the host can tell the program
            seeded = conn.call(op="session.create", kind="claude", cwd=str(recent), name="recent")
            result["steps"]["recent_session"] = {"ok": seeded.get("ok")}
            made = conn.call(op="session.create", kind="agy", name="from the Bots")
            if made.get("ok") != 1:
                result["steps"]["host_session"] = made
                return result
            host_session, generation = made["session"], made["generation"]
            first_entry = servers_of(directory, 0)
            result["steps"]["first_entry"] = {"names": [s.get("name") for s in first_entry], "relay_role": first_entry[0]["args"][0] if first_entry and first_entry[0].get("args") else None}
            client = pm.Acp(argv, env, real_start)
            init = client.call("initialize", pm.INIT)
            result["steps"]["initialize"] = {"error": init.get("error")}
            opened = client.call("session/new", {"cwd": str(real_start), "mcpServers": first_entry}, wait=60)
            result["steps"]["session_new"] = {"error": opened.get("error")}
            if init.get("error") or opened.get("error"):
                return result
            conversation = opened["result"]["sessionId"]
            result["conversation"] = conversation
            one = _prompt(client, conversation, prompt, "bots place", result)
            status = first_status(one["said"]) or {}
            result["first_turn"] = {
                "stop": one["stop"],
                "tool_calls": one["tool_calls"],
                "status": status,
                "place_is_bots": status.get("place") == "bots" and status.get("pinned") is False,
                "path_only_the_host_knows_came_back": status.get("pin_into") == str(recent.resolve()),
            }
            if one["stop"] != "end_turn":
                return result
            pinned = conn.call(op="bot.pin", session=host_session, generation=generation, dir=str(folder_a))
            result["steps"]["pin"] = {"ok": pinned.get("ok"), "error": pinned.get("error"), "moved": pinned.get("moved")}
            if pinned.get("ok") != 1:
                return result
            _wait(lambda: len(_starts(directory)) >= 2, 40, "the second start of the double of the host")
            second_entry = servers_of(directory, 1)
            client.close()  # the move: the program ends and comes back in the folder of the pin with the same conversation, as the host does it after a pin
            client = pm.Acp(argv, env, folder_a)
            init = client.call("initialize", pm.INIT)
            loaded = client.call("session/load", {"sessionId": conversation, "cwd": str(folder_a), "mcpServers": second_entry}, wait=90)
            result["steps"]["session_load_after_the_pin"] = {"error": loaded.get("error") or init.get("error")}
            if loaded.get("error") or init.get("error"):
                return result
            two = _prompt(client, conversation, prompt, "after the pin", result)
            status = first_status(two["said"]) or {}
            result["second_turn"] = {
                "stop": two["stop"],
                "tool_calls": two["tool_calls"],
                "status": status,
                "place_is_a_pinned_bot": status.get("place") == "bot" and status.get("pinned") is True,
                "address_made_by_the_pin_came_back": bool(pinned.get("address")) and status.get("address") == pinned.get("address"),
                "folder_of_the_pin_came_back": status.get("dir") == str(folder_a.resolve()),
            }
            return result
        finally:
            approvals = result["approvals"]
            result["approvals_denied"] = len([a for a in approvals if not a["allowed"]])
            result["approvals_allowed_for_our_tool"] = len([a for a in approvals if a["allowed"]])
            if client is not None:
                client.close()
            host.stop()
            transcript = "\n".join(f"[{t['label']}] stop={t['stop']} error={t['error']}\n{t['said']}\n tool calls: {t['tool_calls']}" for t in result["turns"])
            (out / "bot_tool_transcript.txt").write_text(transcript + "\n", encoding="utf-8")  # conversation content: owner only (umask 077)
            (out / "bot_tool_result.json").write_text(json.dumps(result, indent=1, ensure_ascii=False))


def main(args) -> int:
    if not args.accept_billing:
        print("Two real turns of agy can be billed to your account. Nothing was run; pass --accept-billing to run them.", file=sys.stderr)
        return 2
    result = run(Path(args.out), args.provider_bin)
    brief = {k: result.get(k) for k in ("conversation", "program_version", "first_turn", "second_turn", "approvals_denied", "approvals_allowed_for_our_tool")}
    print(json.dumps(brief, ensure_ascii=False))
    return 0 if result.get("second_turn") else 1
