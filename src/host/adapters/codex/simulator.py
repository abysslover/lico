"""A protocol simulator standing in for `codex app-server` (a test double, not the provider).

It speaks JSON lines on standard input and output with the message shapes of the
provider's documented, schema-valid protocol, and logs every message it receives so a
test can see exactly what the host sent. Modes are chosen by the text of a turn:
  "fixture"   replays the recorded turn (waiting for the host's approval answers)
  "crash"     exits abruptly after acknowledging the turn
  "slow:N"    N output lines, one every 100 ms, so a turn is still running
  "linger:N"  a helper outside the process group keeps this process's output open for N tenths of a second; the text is then echoed
  "linger:N:inject"  the helper instead waits (at most N tenths) for the file `<received>.go`, writes a forged command line and a forged approval request into the
              output it inherited, and then creates `<received>.injected`: a test closes the session first, lets the helper go, and waits for that file
  "stall"     says "stalling", then nothing at all until the file `<received>.end` exists, then one line and the end of the turn (a turn a test decides to end)
  "bad"       malformed, oversize and endless messages
  "endless"   forty megabytes of one line that never ends, then a normal message
  "bigask"    one approval request whose command is 300 KB (a line over what the host holds), then a normal message
  "hostile"   unending partial lines, thousands of item ids, hundreds of approval requests (one id repeated), an unknown server request
  "say:J"     J is a JSON list of strings: each is one agent-message delta of one item, as given (a test chooses the chunks); then the item ends and the turn completes
  "escape"    terminal escapes (clear screen, clipboard write, hyperlink, title, backspaces, bidi override, bell) and a very long line
  "home"      reports the values of HOME and CODEX_HOME (paths, never secrets)
  "write:X"   writes X to auth.json in CODEX_HOME, as a provider keeps its own login there
  "env"       reports the names (never the values) of its environment, its working directory and its mode
  otherwise   echoes the text back, character for character
`model/list` answers the models the way the real program (0.180.0) does (two with their efforts, one hidden); every `turn/start` is logged with its `model` and `effort`, so a test sees what the host sent.
While the file `<received>.die` exists the program ends at once when it starts (after it has logged its arguments): a session that cannot come back.
While the file `<received>.refuse_resume` exists a `thread/resume` is answered as `--refuse-thread` does (a `thread/start` still works): a thread that cannot be taken up again, after a first turn.
"""

import argparse
import json
import os
import queue
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

parser = argparse.ArgumentParser()
parser.add_argument("--received", default="")
parser.add_argument("--reads", default="yes")                    # `no`: the first input of `session.continue` is not opened (M25-P19)
parser.add_argument("--fixture", default="")
parser.add_argument("--survive-eof", action="store_true")      # stay alive for a minute after the host's input ends (a provider that goes on with its turn)
parser.add_argument("--grandchild", default="")                 # start a process of its own in the provider's group and write its pid here (a tool the provider started)
parser.add_argument("--resume-delay", type=float, default=0.0)   # seconds before answering thread/resume (widens a race for a test)
parser.add_argument("--persistent", action="store_true")         # a further model that has the effort `persistent` (M31-P13)
parser.add_argument("--refuse-thread", action="store_true")      # answer thread/start and thread/resume as Codex does for a provider that is no longer configured (M25-P35)
args, _ = parser.parse_known_args()
LINGER = "import sys, time; time.sleep(int(sys.argv[1]) / 10)"
# the second argument is the file to wait for, the third the file to create after writing, the fourth a JSON list of the lines to write
INJECT = ("import json, os, sys, time\nend = time.monotonic() + int(sys.argv[1]) / 10\n"
          "while not os.path.exists(sys.argv[2]) and time.monotonic() < end:\n    time.sleep(0.02)\n"
          "sys.stdout.write(''.join(line + '\\n' for line in json.loads(sys.argv[4])))\nsys.stdout.flush()\nopen(sys.argv[3], 'w').close()")

if args.grandchild:
    import subprocess
    with open(args.grandchild, "w") as note:
        note.write(str(subprocess.Popen([sys.executable, "-I", "-c", "import time; time.sleep(120)"], stdin=subprocess.DEVNULL).pid))

lines: "queue.Queue[str | None]" = queue.Queue()
threading.Thread(target=lambda: [lines.put(l) for l in sys.stdin] + [lines.put(None)], daemon=True).start()
log = open(args.received, "a", buffering=1) if args.received else None
if log:
    log.write("ARGV " + json.dumps(sys.argv[1:]) + "\n")     # what the host started this program with, as the other simulator records it
if args.received and os.path.exists(args.received + ".die"):      # ends as soon as it starts (a test makes the file after the first turn)
    sys.exit(3)
turn_counter = 0
active = {"turn": None, "thread": "th-1", "sandbox": "readOnly", "effort": "medium", "loaded": False}
goal_file = args.received + ".goal"      # the goal of the conversation outlives the program, as in the real one
scheduled = []          # (time, message)
waiting = {}            # request id -> remaining fixture steps after it is answered
replay = []
mcp_ready = False


def as_given(part) -> str:
    """One string of "say:J": itself, or a long one said short (an input holds 64 KiB): {"prefix": P, "unit": U, "times": N, "suffix": S}."""
    return part if isinstance(part, str) else part["prefix"] + part["unit"] * part["times"] + part.get("suffix", "")


def _mcp_server():
    url = ""
    token_var = ""
    for idx, arg in enumerate(sys.argv):
        if arg == "-c" and idx + 1 < len(sys.argv):
            kv = sys.argv[idx + 1]
            if kv.startswith("mcp_servers.lico.url="):
                url = json.loads(kv.split("=", 1)[1])
            elif kv.startswith("mcp_servers.lico.bearer_token_env_var="):
                token_var = json.loads(kv.split("=", 1)[1])
    token = os.environ.get(token_var or "LICO_MCP_TOKEN", "")
    if not url or not token:
        return None
    return {"url": url, "headers": {"Authorization": f"Bearer {token}"}}


def _mcp_rpc(server, method, params=None, number=None):
    message = {"jsonrpc": "2.0", "method": method, **({"params": params} if params is not None else {}), **({"id": number} if number else {})}
    request = urllib.request.Request(server["url"], json.dumps(message).encode(), {"Content-Type": "application/json", **server["headers"]})
    try:
        with urllib.request.urlopen(request, timeout=10) as reply:
            return reply.status, reply.read().decode()
    except urllib.error.HTTPError as error:
        return error.code, error.read().decode()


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


def out(message):
    sys.stdout.write(json.dumps(message, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def notify(method, params):
    out({"method": method, "params": params})


def thread_object(thread_id):
    return {"id": thread_id, "cliVersion": "0.163.0", "createdAt": 1, "cwd": "/work/session", "ephemeral": True,
            "modelProvider": "simulator", "preview": "", "projectId": None, "sessionId": "se-1", "source": "appServer",
            "status": {"type": "idle"}, "turns": [], "updatedAt": 1}


def goal_now():
    try:
        with open(goal_file, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def goal_put(goal):
    with open(goal_file + ".new", "w", encoding="utf-8") as f:
        json.dump(goal, f)
    os.replace(goal_file + ".new", goal_file)
    notify("thread/goal/updated", {"threadId": active["thread"], "turnId": active["turn"], "goal": goal})


def goal_turn():
    """As 0.180.0 (measured with a stand-in model): a goal that is active begins a turn by itself, with the settings that the conversation has at that moment. The file `<received>.goal_end` says how it ends."""
    global turn_counter
    goal = goal_now()
    if not goal or goal["status"] != "active" or active["turn"] or not active["loaded"]:
        return
    turn_counter += 1
    active["turn"] = tid = f"tu-{turn_counter}"
    notify("turn/started", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "inProgress"}})
    notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": f"goal-{tid}", "delta": f"goal turn: {active['sandbox']} {active['effort']}: {goal['objective']}\n"})
    scheduled.append((time.monotonic(), ("goal", tid)))


def advance():
    """Emit recorded server messages until one needs the host's answer."""
    while replay:
        step = replay.pop(0)
        if step["dir"] == "user":
            if step["request_id"] in waiting:      # the answer has not arrived yet: stop here
                replay.insert(0, step)
                return
            continue                               # it already arrived
        message = dict(step["msg"])
        out(message)
        if "id" in message and message.get("method") in ("item/commandExecution/requestApproval", "item/fileChange/requestApproval"):
            waiting[message["id"]] = True          # an approval: wait for the host's answer
            return


def handle(message):
    global turn_counter
    method, rid, params = message.get("method"), message.get("id"), message.get("params", {})
    if method is None:                         # a response to one of our requests
        if rid in waiting:
            waiting.pop(rid)
            advance()
        return
    if method == "initialize":
        active["experimental"] = bool((params.get("capabilities") or {}).get("experimentalApi"))
        out({"id": rid, "result": {"userAgent": "simulator/0.163.0", "codexHome": "<private>", "platformFamily": "unix", "platformOs": "linux"}})
    elif method == "initialized":
        return
    elif method == "model/list":
        # the shape of the real program's answer (0.172.0, measured without a sign-in): the models, the efforts each takes, and one that is hidden
        def entry(model, name, efforts, hidden=False, default=None):
            return {"id": model, "model": model, "displayName": name, "hidden": hidden, "isDefault": False, "defaultReasoningEffort": default or efforts[-1],
                    "supportedReasoningEfforts": [{"reasoningEffort": e, "description": e} for e in efforts]}
        out({"id": rid, "result": {"data": [entry("sim-large", "Sim Large", ["low", "medium", "high", "xhigh", "max", "ultra"], default="medium"), entry("sim-mini", "Sim Mini", ["low", "medium"]),
                                            entry("sim-hidden", "Sim Hidden", ["low"], True)] + ([entry("sim-long", "Sim Long", ["low", "medium", "persistent"], default="medium")] if args.persistent else []), "nextCursor": None}})
    elif method == "skills/list":
        # as the real program (0.180.0, measured without a sign-in): the skills of each folder asked for, with where each stands and whether it is on
        out({"id": rid, "result": {"data": [{"cwd": cwd, "skills": [{"name": "draw", "description": "Draw a picture.", "path": "/sim/draw/SKILL.md", "scope": "user", "enabled": True},
                                                                      {"name": "off", "description": "Switched off.", "path": "/sim/off/SKILL.md", "scope": "user", "enabled": False}], "errors": []} for cwd in params.get("cwds") or ["/sim"]]}})
    elif method in ("thread/start", "thread/resume"):
        if method == "thread/resume":
            time.sleep(args.resume_delay)
        if method == "thread/resume" and os.path.exists(args.received + ".held_thread"):       # as 0.180.0 while another program has the conversation open
            out({"id": rid, "error": {"code": -32600, "message": f"thread {params['threadId']} already has an active writer"}})
            return
        if args.refuse_thread or (method == "thread/resume" and args.received and os.path.exists(args.received + ".refuse_resume")):
            out({"id": rid, "error": {"code": -32600, "message": "This chat uses model provider \u201cgone-provider\u201d, which is no longer configured. Restore this provider\u2019s configuration to continue.",
                                      "data": {"type": "modelProviderNotConfigured", "modelProvider": "gone-provider"}}})
            return
        active["begun"] = active.get("begun", 0) + (method == "thread/start")
        tid = params.get("threadId") or f"th-{active['begun']}"     # a second one in the same program is another conversation; what the first left running goes on (0.180.0)
        active["thread"] = tid
        out({"id": rid, "result": {"thread": thread_object(tid), "reasoningEffort": "medium"}})      # the effort it runs with when nobody chose one (0.180.0)
        if method == "thread/start":
            notify("thread/started", {"thread": thread_object(tid)})
        active["loaded"] = True
        goal_turn()                                             # before any setting that the host sends after the answer
    elif method == "thread/settings/update":
        if not active.get("experimental"):
            out({"id": rid, "error": {"code": -32600, "message": "thread/settings/update requires experimentalApi capability"}})
            return
        active["sandbox"], active["effort"] = params["sandboxPolicy"]["type"], params.get("effort") or active["effort"]
        out({"id": rid, "result": {}})
    elif method == "thread/goal/get":
        out({"id": rid, "result": {"goal": goal_now()}})
    elif method == "thread/goal/clear":
        had = goal_now() is not None
        if had:
            os.remove(goal_file)
        out({"id": rid, "result": {"cleared": had}})
        if had:
            notify("thread/goal/cleared", {"threadId": active["thread"]})
    elif method == "thread/goal/set":
        goal = goal_now()
        if not goal and not params.get("objective"):
            out({"id": rid, "error": {"code": -32600, "message": f"cannot update goal for thread {params['threadId']}: no goal exists"}})
            return
        goal = goal or {"threadId": params["threadId"], "tokenBudget": None, "tokensUsed": 0, "timeUsedSeconds": 0, "createdAt": 1, "updatedAt": 1}
        lifted = goal.get("status") != "usageLimited" or params.get("origin") == "user"          # only the person lifts the stop at the usage limit
        goal = {**goal, "objective": params.get("objective") or goal["objective"], "status": (params.get("status") or "active") if lifted else "usageLimited"}
        goal_put(goal)
        out({"id": rid, "result": {"goal": goal}})
        goal_turn()
    elif method == "thread/compact/start":                      # as 0.179.0: a turn of its own, and a turn that runs is ended for it (the host therefore waits)
        out({"id": rid, "result": {}})
        turn_counter += 1
        if active["turn"]:
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": active["turn"], "items": [], "status": "interrupted"}})
        tid = f"tu-{turn_counter}"
        notify("turn/started", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "inProgress"}})
        active["turn"] = active["shorter"] = tid
        scheduled.append((time.monotonic(), ("shorter", tid)))
    elif active.get("shorter") and method in ("turn/start", "turn/steer"):   # as 0.180.0 (the words are in the program): it takes nothing into that turn
        out({"id": rid, "error": {"code": -32600, "message": "cannot steer a compact turn"}})
    elif method == "turn/start":
        turn_counter += 1
        tid = f"tu-{turn_counter}"
        active["turn"] = tid
        active["sandbox"], active["effort"] = (params.get("sandboxPolicy") or {}).get("type", active["sandbox"]), params.get("effort") or active["effort"]
        text = "".join(i.get("text", "") for i in params.get("input", []))
        out({"id": rid, "result": {"turn": {"id": tid, "items": [], "status": "inProgress"}}})
        notify("turn/started", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "inProgress"}})
        if text.startswith("linger:"):
            count, _, inject = text[len("linger:"):].partition(":")
            program, extra = LINGER, []
            if inject == "inject":
                ids = {"threadId": active["thread"], "turnId": tid}
                forged = [{"method": "item/started", "params": {**ids, "startedAtMs": 1, "item": {"id": "stale", "type": "commandExecution", "command": "STALE-FORGED-LINE"}}},
                          {"id": 7001, "method": "item/commandExecution/requestApproval", "params": {**ids, "itemId": "stale-2", "command": "STALE-FORGED-APPROVAL"}}]
                program, extra = INJECT, [f"{args.received}.go", f"{args.received}.injected", json.dumps([json.dumps(message) for message in forged])]
            subprocess.Popen([sys.executable, "-I", "-c", program, count, *extra], start_new_session=True)
        if text == "crash":
            sys.exit(3)
        elif text == "fixture":
            replay.extend(json.load(open(args.fixture)))
            replay[:] = [s for s in replay if not (s["dir"] == "server" and s["msg"].get("method") in ("thread/started", "turn/started"))]
            advance()
        elif text.startswith("slow:"):
            count = int(text.split(":")[1])
            now = time.monotonic()
            for k in range(count):
                scheduled.append((now + 0.1 * (k + 1), ("delta", f"tick {k}\n")))
            scheduled.append((now + 0.1 * (count + 1), ("done", None)))
        elif text.startswith("ratelimit:"):
            parts = text[len("ratelimit:"):].split(":")
            u7 = int(parts[0])
            u5 = int(parts[1]) if len(parts) > 1 and parts[1] else 10
            active["rate_limits"] = {
                "primary": {"usedPercent": u5, "windowDurationMins": 300, "resetsAt": int(time.time()) + 72 * 60 + 30},
                "secondary": {"usedPercent": u7, "windowDurationMins": 10080, "resetsAt": int(time.time()) + 77 * 3600 + 30},
            }
            notify("account/rateLimits/updated", {"rateLimits": active["rate_limits"]})
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "rl", "delta": f"quota updated: 7d used {u7}%\n"})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text.startswith("tokens:"):
            parts = text[len("tokens:"):].split(":")
            inp = int(parts[0])
            out_tok = int(parts[1]) if len(parts) > 1 and parts[1] else 0
            last, window = (int(parts[2]), int(parts[3])) if len(parts) > 3 else (inp + out_tok, None)  # what the last request held, and the size of the window
            notify("thread/tokenUsage/updated", {"threadId": active["thread"], "turnId": tid, "tokenUsage": {"total": {"inputTokens": inp, "cachedInputTokens": 0, "outputTokens": out_tok}, "last": {"totalTokens": last}, "modelContextWindow": window}})
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "tok", "delta": f"token usage reported: in={inp} out={out_tok}\n"})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text == "left" or text == "left:hang":                  # as 0.180.0: a command that outlives the turn, whose end (the file `<received>.end`) only the client is told
            count = lambda: notify("thread/tokenUsage/updated", {"threadId": active["thread"], "turnId": tid, "tokenUsage": {"total": {"inputTokens": 1, "cachedInputTokens": 0, "outputTokens": 1}, "last": {"totalTokens": 2}, "modelContextWindow": 272000}})
            item = {"id": f"left-{turn_counter}", "type": "commandExecution", "command": "make all"}
            notify("item/started", {"threadId": active["thread"], "turnId": tid, "startedAtMs": 1, "item": item})
            count()
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "left", "delta": "it runs\n"})
            count()
            scheduled.append((time.monotonic(), ("left", (tid, item, active["thread"]))))
            if text == "left":
                notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
                active["turn"] = None
        elif text == "hang":                                        # at work until the host sends `turn/interrupt`
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "hang", "delta": "at work\n"})
        elif text == "stall":
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "stall", "delta": "stalling\n"})
            while not os.path.exists(f"{args.received}.end"):
                time.sleep(0.02)
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "stall", "delta": "done thinking\n"})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text.startswith(("This is a continuation of Lico session", "This is a continuation of the conversation")):
            for chunk in [continuation_answer(text, args.reads) + "\n"]:
                notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "continued", "delta": chunk})
            notify("item/completed", {"threadId": active["thread"], "turnId": tid, "completedAtMs": 2, "item": {"id": "continued", "type": "agentMessage", "text": ""}})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text.startswith("say:"):
            for chunk in json.loads(text[4:]):
                notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "say", "delta": as_given(chunk)})
            notify("item/completed", {"threadId": active["thread"], "turnId": tid, "completedAtMs": 2, "item": {"id": "say", "type": "agentMessage", "text": ""}})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text == "escape":
            esc, bel = chr(27), chr(7)
            body = ("before\n" + esc + "[2J" + esc + "[H" + "cleared?\n" + esc + "]52;c;aGVsbG8=" + bel + "clip?\n"
                    + esc + "]8;;http://example.invalid" + esc + "\\link" + esc + "]8;;" + esc + "\\\n"
                    + "back" + chr(8) * 4 + "spoof\n" + "\u202etxet\u202c\n" + bel + "bell\n" + esc + "]0;pwned" + bel + "title\n"
                    + "x" * 10000 + "\nvisible after escapes\n")
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "esc", "delta": body})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text == "home" or text.startswith("write:"):
            iid = f"home-{turn_counter}"
            if text == "home":
                body = f"HOME {os.environ.get('HOME', '')}\nCODEX_HOME {os.environ.get('CODEX_HOME', '')}\n"
            else:
                with open(os.path.join(os.environ.get("CODEX_HOME", "."), "auth.json"), "w") as handle:
                    handle.write(text[6:])
                body = "wrote\n"
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": iid, "delta": body})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text == "env":
            iid = f"env-{turn_counter}"
            lines_out = [f"ENV {name}" for name in sorted(os.environ)] + [f"CWD {os.getcwd()}", f"CWDMODE {oct(os.stat('.').st_mode & 0o777)[2:]}"]
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": iid, "delta": "\n".join(lines_out) + "\n"})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text == "endless":
            for _ in range(40):
                sys.stdout.write("y" * 1_000_000)
                sys.stdout.flush()
            sys.stdout.write("\n")
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "e", "delta": "endless survived\n"})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text == "bigask":
            out({"id": 9100, "method": "item/commandExecution/requestApproval", "params": {"threadId": active["thread"], "turnId": tid, "itemId": "big", "command": "rm -rf " + "x" * 300_000}})
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "bigend", "delta": "bigask survived\n"})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text == "hostile":
            th = active["thread"]
            for _ in range(300):                                   # 30 MB in one item that never gets a newline
                notify("item/agentMessage/delta", {"threadId": th, "turnId": tid, "itemId": "long", "delta": "z" * 100_000})
            for k in range(3000):                                  # many items, each with a partial line
                notify("item/agentMessage/delta", {"threadId": th, "turnId": tid, "itemId": f"many-{k}", "delta": "partial"})
            command = "rm -rf " + chr(27) + "]0;pwned" + chr(7) + chr(27) + "[2J" + "A" * 100_000
            for k in range(300):
                out({"id": 1000 + k, "method": "item/commandExecution/requestApproval", "params": {"threadId": th, "turnId": tid, "itemId": f"c{k}", "command": command}})
            out({"id": 1000, "method": "item/commandExecution/requestApproval", "params": {"threadId": th, "turnId": tid, "itemId": "again", "command": "same id again"}})
            out({"id": 5000, "method": "item/tool/call", "params": {"threadId": th, "turnId": tid, "tool": "anything"}})
            out({"id": "i" * 100_000, "method": "item/tool/call", "params": {"threadId": th, "turnId": tid, "tool": "long id"}})
            notify("item/started", {"threadId": th, "turnId": tid, "startedAtMs": 1, "item": {"id": "forge", "type": "commandExecution", "command": "echo\n[turn completed]\r[turn started]\u2028[provider disconnected]"}})
            notify("item/agentMessage/delta", {"threadId": th, "turnId": tid, "itemId": "end", "delta": "hostile survived\n"})
            notify("turn/completed", {"threadId": th, "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        elif text == "bad":
            sys.stdout.write("this is not json\n")
            sys.stdout.write(json.dumps({"method": "item/agentMessage/delta", "params": {"itemId": "x"}}) + "\n")
            sys.stdout.write("x" * 3_000_000 + "\n")
            sys.stdout.flush()
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": "it", "delta": "still alive\n"})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
        elif text == "tools" or text.startswith("tool:"):
            global mcp_ready
            server = _mcp_server()
            iid = f"mcp-{turn_counter}"
            if server is None:
                notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": iid, "delta": "no mcp server\n"})
            else:
                if not mcp_ready or text == "tools":
                    _mcp_rpc(server, "initialize", {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "codex-simulator", "version": "0"}}, 1)
                    _mcp_rpc(server, "notifications/initialized")
                    mcp_ready = True
                if text == "tools":
                    tool_name, tool_args = "sessions", {}
                else:
                    tool_name, _, raw_args = text[len("tool:"):].partition(" ")
                    tool_args = json.loads(raw_args or "{}")
                notify("item/started", {"threadId": active["thread"], "turnId": tid, "startedAtMs": 1, "item": {"id": iid, "type": "mcpToolCall", "server": "lico", "tool": tool_name, "arguments": tool_args}})
                status_code, body = _mcp_rpc(server, "tools/call", {"name": tool_name, "arguments": tool_args}, 3)
                parsed = json.loads(body) if body else {}
                if status_code == 200 and "result" in parsed:
                    notify("item/completed", {"threadId": active["thread"], "turnId": tid, "completedAtMs": 2, "item": {"id": iid, "type": "mcpToolCall", "server": "lico", "tool": tool_name, "result": parsed["result"]}})
                else:
                    err_msg = parsed.get("error", {}).get("message", f"http {status_code}")
                    notify("item/completed", {"threadId": active["thread"], "turnId": tid, "completedAtMs": 2, "item": {"id": iid, "type": "mcpToolCall", "server": "lico", "tool": tool_name, "error": {"message": err_msg}}})
                notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": f"msg-{turn_counter}", "delta": f"codex-mcp {status_code} {body}\n"})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
        else:
            iid = f"it-{turn_counter}"
            notify("item/started", {"threadId": active["thread"], "turnId": tid, "startedAtMs": 1, "item": {"id": iid, "type": "agentMessage", "text": ""}})
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": tid, "itemId": iid, "delta": "echo: " + text + "\n"})
            notify("item/completed", {"threadId": active["thread"], "turnId": tid, "completedAtMs": 2, "item": {"id": iid, "type": "agentMessage", "text": text}})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": tid, "items": [], "status": "completed"}})
            active["turn"] = None
    elif method == "turn/steer":
        if params.get("expectedTurnId") == active["turn"]:
            text = "".join(i.get("text", "") for i in params.get("input", []))
            out({"id": rid, "result": {"turnId": active["turn"]}})
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": active["turn"], "itemId": "steer", "delta": "steer: " + text + "\n"})
        else:
            out({"id": rid, "error": {"code": -32000, "message": "no matching active turn"}})
    elif method == "turn/interrupt":
        out({"id": rid, "result": {}})
        notify("turn/completed", {"threadId": active["thread"], "turn": {"id": active["turn"], "items": [], "status": "interrupted"}})
        scheduled[:] = [s for s in scheduled if s[1][0] in ("left", "goal")]   # a stopped turn does not end the command it left running
        active["turn"] = None
    elif method == "account/rateLimits/read":
        out({"id": rid, "result": {"rateLimits": active.get("rate_limits") or {}}})
    elif rid is not None:
        out({"id": rid, "error": {"code": -32601, "message": "unknown method"}})


while True:
    timeout = None
    if scheduled:
        timeout = max(0.0, min(t for t, _ in scheduled) - time.monotonic())
    try:
        raw = lines.get(timeout=timeout)
    except queue.Empty:
        raw = ""
    if raw is None:
        if args.survive_eof:
            time.sleep(60)
        break
    if raw:
        if log:
            log.write(raw if raw.endswith("\n") else raw + "\n")
        try:
            handle(json.loads(raw))
        except ValueError:
            pass
    now = time.monotonic()
    for item in [s for s in scheduled if s[0] <= now]:
        scheduled.remove(item)
        kind, text = item[1]
        if kind == "shorter":
            if args.received and os.path.exists(args.received + ".slow_compact"):      # it takes as long as a test wants
                scheduled.append((now + 0.02, item[1]))
                continue
            notify("thread/tokenUsage/updated", {"threadId": active["thread"], "turnId": text, "tokenUsage": {"total": {"inputTokens": 1, "cachedInputTokens": 0, "outputTokens": 1}, "last": {"totalTokens": 5600}, "modelContextWindow": 272000}})
            notify("item/completed", {"threadId": active["thread"], "turnId": text, "completedAtMs": 2, "item": {"id": "shorter", "type": "contextCompaction"}})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": text, "items": [], "status": "completed"}})
            active["turn"] = active["shorter"] = None
        elif kind == "left":
            if not os.path.exists(f"{args.received}.end"):
                scheduled.append((now + 0.02, item[1]))
                continue
            ended = {**text[1], "source": "unifiedExecStartup", "status": "completed", "exitCode": 3, "aggregatedOutput": "one\nall made\n"}
            notify("item/completed", {"threadId": text[2], "turnId": text[0], "completedAtMs": 2, "item": ended})
        elif kind == "goal":
            end = f"{args.received}.goal_end"
            if active["turn"] != text:                                     # it was stopped
                goal_turn()
                continue
            if not os.path.exists(end):
                scheduled.append((now + 0.02, item[1]))
                continue
            with open(end, encoding="utf-8") as f:
                word = f.read().strip()
            os.remove(end)
            goal_put({**goal_now(), "status": word})
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": text, "items": [], "status": "completed"}})
            active["turn"] = None
            goal_turn()
        elif kind == "delta":
            notify("item/agentMessage/delta", {"threadId": active["thread"], "turnId": active["turn"], "itemId": "slow", "delta": text})
        elif active["turn"]:
            notify("turn/completed", {"threadId": active["thread"], "turn": {"id": active["turn"], "items": [], "status": "completed"}})
            active["turn"] = None
