"""A protocol simulator standing in for `claude -p --input-format stream-json` (a test double).

It speaks newline-delimited JSON in the message shapes the documentation describes, replays each
user message it accepts (the acknowledgment `--replay-user-messages` asks for), and logs every
line it receives so a test sees exactly what the host sent. Modes are chosen by the text of the
user message:
  "fixture"   replays the fixture turn, waiting for the host's answer to each permission request
  "crash"     exits abruptly after the acknowledgment
  "slow:N"    N assistant lines, one every 100 ms (also as what another session sent)
  "quiet:N"   nothing at all for N tenths of a second (a turn that thinks), then one line and the result
  "linger:N"  a helper outside the process group keeps this process's output open for N tenths of a second; the text is then echoed
  "linger:N:inject"  the helper instead waits (at most N tenths) for the file `<received>.go`, writes a forged answer and a forged permission request into the
              output it inherited, and then creates `<received>.injected`: a test closes the session first, lets the helper go, and waits for that file
  "stall"     says "stalling", then nothing at all until the file `<received>.end` exists, then one line and the result (a turn a test decides to end)
  "foreground"  a command that runs in the turn until the host moves it to the background (`background_tasks`): what is written meanwhile is taken only then, as by the real program (2.1.358, measured);
              "foreground:late": the command begins only after something was written, so that the first request of the host finds nothing to move
  "tools"     does what the real program does with `--mcp-config`: connects to the server of the file, lists its tools and calls
              `sessions`, and says the answers as they came (never the token)
  "tool:NAME JSON"  calls the tool NAME with the arguments JSON on the server of the file and says the answer as it came
  "env"       reports the names (never the values) of its environment
  "proxyenv"  reports the values of NO_PROXY and no_proxy as they are in its environment (they hold no secret; unset is shown as "-")
  "keyenv"    reports CLAUDE_CONFIG_DIR and HOME, runs the apiKeyHelper command of --settings the way
              the provider would and reports the key's length and a short hash (never the key)
  "hostile"   hundreds of permission requests (one id repeated, an unknown subtype, an oversize id, an oversize input)
  "lines:N"   N assistant lines at once
  "say:J"     J is a JSON list of strings: each is one assistant message with that text, as given
  "updates:W" what the real program (2.1.330 to 2.1.358, measured) sends when the model says W before a tool: a thinking block with no text, W in a block of the kind thinking whose message
              says `thinking_display` `updates`, and the command; then a thinking block of a message that says nothing of the kind, which no person is shown
  "hold:A:C:G"  holds A MiB itself, in a child C MiB and in that child's child G MiB (touched pages, kept until the process group ends)
  "authfail"  an authentication failure the way the documentation describes api_retry and an error result
  "loggedout" a turn of a signed-out program the way it was measured (2.1.332): an assistant message with `error` authentication_failed and the text
              "Not logged in", then an error result whose subtype says `success` and which has no api_error_status
  "loggedoutcut"  only the first of those two messages, then the program ends (a turn cut after the assistant message: the issue must be known all the same)
  "apierror"  the same shape with no account issue in it (an overloaded server): an error result whose subtype says `success`
  "bad"       malformed, oversize and unending output, a forged status line in a tool command
  "bigask"    one permission request whose command is 300 KB (a line over what the host holds); says what the host answered
  "pictures"  three tool results: a picture of 225 KiB (a line of 600 KiB, the way the real program writes it), a small picture, and 2,000 rows of text with no picture
  "This is a continuation of Lico session ..." (or, for a conversation held outside Lico, M25-P20, "... of the conversation ...")  the first input of `session.continue` (M25-P19): opens the file it names and begins with the code inside it, or with `--reads no` does not open it
  otherwise   echoes the text back
While the file `<received>.die` exists the program ends at once when it starts (after it has logged its arguments): a session that cannot come back.
A `set_model` control request answers the resolved name (the alias `sonnet` is `claude-sonnet-sim`, no model is `claude-default-sim`; `broken-model` is refused) and `apply_flag_settings` is accepted;
the log shows both, so a test sees what the host asked.
`--help` prints the part of the real program's help that names `--effort` and `--model` (or the file `--help-file` names, for a test).
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request
import uuid

# the options the host reads from `claude --help`, as Claude Code 2.1.310 prints them (wrapped the same way)
HELP = """Usage: claude [options] [command] [prompt]

Options:
  --effort <level>                      Effort level for the current session
                                        (low, medium, high, xhigh, max)
  --fallback-model <model>              Enable automatic fallback to specified
                                        model(s) when the default model is
  --model <model>                       Model for the current session. Provide
                                        an alias for the latest model (e.g.
                                        'fable', 'opus', or 'sonnet') or a
                                        model's full name.
  -v, --version                         Output the version number
"""

parser = argparse.ArgumentParser(add_help=False)
parser.add_argument("--help", action="store_true")
parser.add_argument("--help-file", default="")
parser.add_argument("--received", default="")
parser.add_argument("--fixture", default="")
parser.add_argument("--resume", default="")
parser.add_argument("--reads", default="yes")
parser.add_argument("--settings", default="")
parser.add_argument("--effort", default=None)
parser.add_argument("--usage", default="")
args, _ = parser.parse_known_args()
if args.help:
    sys.stdout.write(open(args.help_file).read() if args.help_file else HELP)
    sys.exit(0)

log = open(args.received, "a", buffering=1) if args.received else None
if log:
    log.write("ARGV " + json.dumps(sys.argv[1:]) + "\n")
session = args.resume or str(uuid.uuid4())
if log:
    log.write("SESSION " + session + "\nCWD " + os.getcwd() + "\n")
if args.received and os.path.exists(args.received + ".die"):      # ends as soon as it starts (a test makes the file after the first turn)
    sys.exit(3)
started = False
queued = []
# the real program reads `--mcp-config` once, at its start, and keeps the url and the headers (measured, 2.1.310): the host removes the file at the first initialize
SERVER = json.load(open(sys.argv[sys.argv.index("--mcp-config") + 1]))["mcpServers"]["lico"] if "--mcp-config" in sys.argv else None

# what the real program does with approvals (measured shapes, 2026-10-25): with `--permission-mode bypassPermissions` an ordinary tool runs without
# asking and only the tools that always need a person (a question to the user, a plan) still ask; with any other mode a tool that needs approval asks the
# host only when `--permission-prompt-tool stdio` is given, and otherwise is refused on its own with "requires approval"
MODE = sys.argv[sys.argv.index("--permission-mode") + 1] if "--permission-mode" in sys.argv else "default"
PROMPT_TOOL = "--permission-prompt-tool" in sys.argv
ALWAYS_ASK = ("AskUserQuestion", "ExitPlanMode")


def as_given(part) -> str:
    """One string of "say:J": itself, or a long one said short (an input holds 64 KiB): {"prefix": P, "unit": U, "times": N, "suffix": S}."""
    return part if isinstance(part, str) else part["prefix"] + part["unit"] * part["times"] + part.get("suffix", "")


def out(message):
    sys.stdout.write(json.dumps(message, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def _parse_usage_spec(spec):
    if not spec:
        return None
    parts = spec.split(":")
    u7 = float(parts[0])
    u5 = float(parts[1]) if len(parts) > 1 and parts[1] else None
    return (u7, u5)


usage_state = _parse_usage_spec(args.usage)


def _usage_payload():
    if usage_state is None:
        return {"rate_limits_available": False, "subscription_type": None, "rate_limits": None}
    u7, u5 = usage_state
    rl = {
        "seven_day": {"utilization": u7, "resets_at": "2026-11-17T08:00:00.000000+00:00"},
        "five_hour": {"utilization": u5, "resets_at": "2026-11-12T14:00:00.000000+00:00"} if u5 is not None else None,
        "seven_day_sonnet": None,
        "seven_day_opus": None,
    }
    return {"rate_limits_available": True, "subscription_type": "max", "rate_limits": rl}


applied = {}                                           # what `apply_flag_settings` changed since the start


def handle_control_request(message):
    req_id = message.get("request_id", "")
    request = message.get("request") or {}
    subtype = request.get("subtype", "")
    if subtype == "get_usage":
        out({"type": "control_response", "response": {"subtype": "success", "request_id": req_id, "response": _usage_payload()}})
    elif subtype == "initialize":
        # as the real program (2.1.332, measured without a sign-in): the models it offers in its own order, each with the levels it takes (`max` among them); the help text names three of them
        def entry(value, name):
            return {"value": value, "resolvedModel": f"claude-{value}-sim", "displayName": name, "supportsEffort": True, "supportedEffortLevels": ["low", "medium", "high", "xhigh", "max"]}
        models = [entry("default", "Default (recommended)"), entry("opus", "Opus"), entry("fable", "Fable"), entry("sonnet", "Sonnet"), entry("haiku", "Haiku")]
        commands = [{"name": "compact", "description": "Free up context by summarizing the conversation so far", "argumentHint": "<optional custom summarization instructions>", "builtin": True},
                    {"name": "review", "description": "Review the change", "argumentHint": ""}]
        out({"type": "control_response", "response": {"subtype": "success", "request_id": req_id, "response": {"models": models, "commands": commands}}})
    elif subtype == "set_model":
        # as the real program (2.1.332): an alias is resolved to a full name, no model (or null, or `default`) is the program's own choice; a name it does not know is not checked
        # when signed out. The name `broken-model` stands for a refusal, so that a test can see what the host does with one.
        model = request.get("model")
        if model == "broken-model":
            out({"type": "control_response", "response": {"subtype": "error", "request_id": req_id, "error": "There is no model named broken-model"}})
        else:
            resolved = {"sonnet": "claude-sonnet-sim", "opus": "claude-opus-sim", "fable": "claude-fable-sim"}.get(model) or (model if model and model != "default" else "claude-default-sim")
            out({"type": "control_response", "response": {"subtype": "success", "request_id": req_id, "response": {"model": resolved}}})
    elif subtype == "get_settings":
        # as the real program (2.1.358): the effort it works with, and whether its orchestration is on
        now = {**(json.loads(args.settings) if args.settings else {}), **({"effortLevel": args.effort} if args.effort else {}), **applied}
        out({"type": "control_response", "response": {"subtype": "success", "request_id": req_id, "response": {"applied": {
            "effort": now.get("effortLevel", "high"), "ultracode": bool(now.get("ultracode")), "ultracodeRequested": bool(now.get("ultracode")), "ultracodeAvailable": True}}}})
    elif subtype == "apply_flag_settings":
        applied.update({k: v for k, v in (request.get("settings") or {}).items() if k in ("effortLevel", "ultracode")})
        out({"type": "control_response", "response": {"subtype": "success", "request_id": req_id}}) # a level it does not know is dropped without a word, as the real one does
    elif subtype == "get_context_usage":
        # as the real program (2.1.358): the point where it makes the conversation shorter by itself is 33,000 tokens before the window the person set; without a setting it is its own choice
        try:
            own = json.load(open(os.path.join(os.environ.get("CLAUDE_CONFIG_DIR") or os.path.join(os.environ.get("HOME", ""), ".claude"), "settings.json")))
        except (OSError, ValueError):
            own = {}
        own = {**own, **(json.loads(args.settings) if args.settings else {})}
        window, on = own.get("autoCompactWindow"), own.get("autoCompactEnabled", True)
        point = {"autoCompactThreshold": (window or 400000) - 33000, "autocompactSource": "settings" if window else "experiment"} if on else {"autocompactSource": "auto"}
        out({"type": "control_response", "response": {"subtype": "success", "request_id": req_id, "response": {"isAutoCompactEnabled": on, **point}}})
    elif subtype == "background_tasks":
        out({"type": "control_response", "response": {"subtype": "success", "request_id": req_id, "response": {}}})  # also when there is nothing to move
    elif subtype == "interrupt":
        # as the real program (2.1.358, measured with a stand-in for the model): it answers at once, also when no turn runs, and names the messages that wait
        out({"type": "control_response", "response": {"subtype": "success", "request_id": req_id, "response": {"still_queued": [m["uuid"] for m in queued]}}})
    else:
        out({"type": "control_response", "response": {"subtype": "error", "request_id": req_id, "error": "unsupported"}})


def interrupted(reply, why="aborted_streaming"):
    """True when `reply` ends the turn that runs: the words the real program says then. The next turn begins with `init`, as each turn of the real program does."""
    global started
    if reply.get("type") != "control_request" or (reply.get("request") or {}).get("subtype") != "interrupt":
        return False
    handle_control_request(reply)
    out({"type": "user", "uuid": str(uuid.uuid4()), "session_id": session, "parent_tool_use_id": None, "message": {"role": "user", "content": [{"type": "text", "text": "[Request interrupted by user]"}]}})
    out({**result(False, "error_during_execution"), "terminal_reason": why, "errors": ["[ede_diagnostic] result_type=user last_content_type=n/a stop_reason=null"]})
    started = False
    return True


def assistant(text=None, tool=None):
    content = []
    if text is not None:
        content.append({"type": "text", "text": text})
    if tool:
        content.append({"type": "tool_use", "id": "toolu_x", "name": tool[0], "input": tool[1]})
    return {"type": "assistant", "uuid": str(uuid.uuid4()), "session_id": session, "parent_tool_use_id": None,
            "message": {"id": "msg_x", "type": "message", "role": "assistant", "model": "simulator", "content": content, "stop_reason": None, "usage": {}}}


def result(ok=True, subtype="success"):
    return {"type": "result", "subtype": subtype, "uuid": str(uuid.uuid4()), "session_id": session, "duration_ms": 1, "duration_api_ms": 1,
            "is_error": not ok, "num_turns": 1, "result": "", "stop_reason": "end_turn", "total_cost_usd": 0, "usage": {}, "modelUsage": {},
            "permission_denials": []}


def read_line():
    raw = sys.stdin.readline()
    if not raw:
        sys.exit(0)
    if log:
        log.write(raw if raw.endswith("\n") else raw + "\n")
    try:
        return json.loads(raw)
    except ValueError:
        return {}


def init(again=False):
    global started
    if again or not started:
        started = True
        out({"type": "system", "subtype": "init", "uuid": str(uuid.uuid4()), "session_id": session, "claude_code_version": "2.1.310",
             "cwd": os.getcwd(), "tools": ["Bash"], "mcp_servers": [], "model": "simulator", "permissionMode": "default",
             "slash_commands": [], "output_style": "default", "skills": [], "plugins": [], "apiKeySource": "none"})


# a child that holds C MiB and starts a child of its own that holds G MiB; the sizes and the grandchild's program arrive as arguments
HOLD = "import sys,time\nb=bytearray(int(sys.argv[1])<<20)\nfor i in range(0,len(b),4096):b[i]=1\ntime.sleep(120)"
LINGER = "import sys, time; time.sleep(int(sys.argv[1]) / 10)"
# the second argument is the file to wait for, the third the file to create after writing, the fourth a JSON list of the lines to write
INJECT = ("import json, os, sys, time\nend = time.monotonic() + int(sys.argv[1]) / 10\n"
          "while not os.path.exists(sys.argv[2]) and time.monotonic() < end:\n    time.sleep(0.02)\n"
          "sys.stdout.write(''.join(line + '\\n' for line in json.loads(sys.argv[4])))\nsys.stdout.flush()\nopen(sys.argv[3], 'w').close()")
HOLD_AND_SPAWN = "import subprocess,sys,time\nb=bytearray(int(sys.argv[1])<<20)\nfor i in range(0,len(b),4096):b[i]=1\nsubprocess.Popen([sys.executable,'-I','-c',sys.argv[3],sys.argv[2]])\ntime.sleep(120)"
held = []
PROVIDER_FOLDER = "/CANARY-provider-folder-5c3e/projects"     # a test looks for this in everything the host wrote


def say(text):
    out(assistant(text))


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



def mcp(server, method, params=None, number=None):
    """One JSON-RPC message to the tool server named in the --mcp-config file, the way the program sends it; (status, body)."""
    message = {"jsonrpc": "2.0", "method": method, **({"params": params} if params is not None else {}), **({"id": number} if number else {})}
    request = urllib.request.Request(server["url"], json.dumps(message).encode(), {"Content-Type": "application/json", **server["headers"]})
    try:
        with urllib.request.urlopen(request, timeout=10) as reply:
            return reply.status, reply.read().decode()
    except urllib.error.HTTPError as error:
        return error.code, error.read().decode()


tasks = []                                                         # what runs in the background
put = []                                                           # what was put into the conversation without a turn
ends_when_told = False


def event(kind, **more):
    out({"type": kind, "uuid": str(uuid.uuid4()), "session_id": session, **more})


def no_turn(message, text):
    """`/clear`, and words that ask for no answer, as 2.1.358 takes them: neither is a turn, what runs in the background goes on, and its end begins a turn in the conversation that is there then."""
    global session, ends_when_told
    event("command_lifecycle", command_uuid=message["uuid"], state="started")
    if text == "/clear":
        event("conversation_reset", new_conversation_id=str(uuid.uuid4()), trigger="clear", user_message_uuid=message["uuid"])
        session = str(uuid.uuid4())
        put.clear()
        event("system", subtype="background_tasks_changed", tasks=tasks)
    else:
        put.append(text)
    init(again=True)
    event("user", parent_tool_use_id=None, isReplay=True, message={"role": "user", "content": "<command-name>/clear</command-name>"} if text == "/clear" else message["message"], **({} if text == "/clear" else {"uuid": message["uuid"]}))
    out({**result(), "result": "", "num_turns": 0})
    event("command_lifecycle", command_uuid=message["uuid"], state="completed")
    if put and ends_when_told:
        ends_when_told = False
        event("system", subtype="task_notification", task_id=tasks.pop(0)["task_id"], status="completed", summary="the task has ended")
        event("system", subtype="background_tasks_changed", tasks=tasks)
        init(again=True)
        say("echo: " + "\n".join(put) + "\nthe task has ended")
        put.clear()
        out(result())


def turn(message):
    global usage_state, tasks, ends_when_told
    text = "".join(b.get("text", "") for b in message["message"]["content"] if b.get("type") == "text")
    if text == "/clear" or message.get("shouldQuery") is False:
        return no_turn(message, text)
    # as 2.1.358: that it began on a message is said of every one, and a command (`/compact`) is not replayed under the number it came with
    out({"type": "command_lifecycle", "command_uuid": message["uuid"], "state": "started", "uuid": str(uuid.uuid4()), "session_id": session})
    if text != "/compact":
        out({"type": "user", "uuid": message["uuid"], "session_id": session, "parent_tool_use_id": None, "isReplay": True, "message": message["message"]})
    init()
    if text == "crash":
        sys.exit(3)
    elif text == "fixture":
        steps = json.load(open(args.fixture))
        for step in steps:
            if step["dir"] == "server":
                msg = dict(step["msg"])
                if msg.get("type") == "system":
                    continue                                    # init was sent already
                if msg.get("type") == "control_request":
                    tool = msg.get("request", {}).get("tool_name", "")
                    if MODE == "bypassPermissions" and tool not in ALWAYS_ASK:
                        say(f"[tool ran without approval] {tool}")
                        continue
                    if not PROMPT_TOOL:
                        say("[tool error] This command requires approval")
                        continue
                out(msg)
                if msg.get("type") == "control_request":
                    while True:                                 # wait for the host's answer to exactly this request
                        reply = read_line()
                        if reply.get("type") == "control_response" and reply.get("response", {}).get("request_id") == msg["request_id"]:
                            break
                        if reply.get("type") == "control_request":
                            handle_control_request(reply)
                        elif reply.get("type") == "user":
                            queued.append(reply)
            # host steps are the answers awaited above
    elif text.startswith(("This is a continuation of Lico session", "This is a continuation of the conversation")):
        say(continuation_answer(text, args.reads))
        out(result())
    elif text in ("askuser", "askrm"):                         # what the program asks in every mode: a question of its own, a removal it cannot tell
        asked = {"tool_name": "AskUserQuestion", "input": {"questions": [{"question": "Which one?", "options": ["a", "b"]}]}} if text == "askuser" else {
            "tool_name": "Bash", "input": {"command": "rm -rf \"$NOWHERE\"/*"}, "decision_reason": "Dangerous rm operation: its target is built from a variable"}
        if not PROMPT_TOOL:
            say("[tool error] This command requires approval")
        else:
            out({"type": "control_request", "request_id": "ask-1", "request": {"subtype": "can_use_tool", **asked}})
            while True:
                reply = read_line()
                if reply.get("type") == "control_response" and reply.get("response", {}).get("request_id") == "ask-1":
                    break
                if (reply.get("request") or {}).get("subtype") == "interrupt":
                    out({"type": "control_cancel_request", "request_id": "ask-1"})  # it does not wait for the answer any more
                    interrupted(reply, "aborted_tools")
                    return
                if reply.get("type") == "control_request":
                    handle_control_request(reply)
                elif reply.get("type") == "user":
                    queued.append(reply)
            say("[question answered]")
        out(result())
    elif text == "hang":
        say("at work")                                          # and nothing more until the host ends the turn
        while not interrupted(reply := read_line()):
            if reply.get("type") == "control_request":
                handle_control_request(reply)
            elif reply.get("type") == "user":
                queued.append(reply)
    elif text in ("foreground", "foreground:late"):
        task = {"task_id": "f1", "task_type": "local_bash", "description": "wait"}
        begins = lambda: out({"type": "system", "subtype": "task_started", **task, "is_backgrounded": False, "uuid": str(uuid.uuid4()), "session_id": session})
        begun = text == "foreground"
        say("at work")
        if begun:
            begins()
        while True:
            reply = read_line()
            if reply.get("type") == "user":
                queued.append(reply)
                continue
            moves = (reply.get("request") or {}).get("subtype") == "background_tasks"
            handle_control_request(reply)
            if moves and begun:
                break
            if moves:
                begun = True
                begins()
        out({"type": "system", "subtype": "background_tasks_changed", "tasks": [task], "uuid": str(uuid.uuid4()), "session_id": session})
        out({"type": "user", "uuid": str(uuid.uuid4()), "session_id": session, "parent_tool_use_id": None,
             "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "Command was manually backgrounded by user with ID: f1."}]}})
        out(result())
    elif text.startswith("bg:"):
        tasks = [{"task_id": f"b{k}", "task_type": "local_bash", "description": "wait"} for k in range(int(text.split(":")[1]))]
        ends_when_told = text.endswith(":end")                      # the first of them ends right after the conversation was emptied and told of it
        out({"type": "system", "subtype": "background_tasks_changed", "tasks": tasks + [{"task_id": "own", "task_type": "watch", "description": "its own", "ambient": True}], "uuid": str(uuid.uuid4()), "session_id": session})
        out(result())
    elif text.startswith("slow:") or (text.startswith("[from session ") and "\nslow:" in text):
        for k in range(int(text.split("slow:")[1].split()[0])):
            say(f"tick {k}")
            time.sleep(0.1)
        out(result())
    elif text.startswith("quiet:"):
        time.sleep(int(text.split(":")[1]) / 10)
        say("done thinking")
        out(result())
    elif text == "env":
        say("\n".join(f"ENV {name}" for name in sorted(os.environ)))
        out(result())
    elif text == "proxyenv":
        say("\n".join(f"{name} {os.environ.get(name, '-')}" for name in ("NO_PROXY", "no_proxy")))
        out(result())
    elif text == "keyenv":
        say(f"CLAUDE_CONFIG_DIR {os.environ.get('CLAUDE_CONFIG_DIR', '')}\nHOME {os.environ.get('HOME', '')}")
        helper = json.loads(args.settings).get("apiKeyHelper") if args.settings else None
        if helper:
            key = subprocess.run(helper, shell=True, capture_output=True, text=True).stdout.strip()
            say(f"key length {len(key)}\nkey sha256 {hashlib.sha256(key.encode()).hexdigest()[:12]}")
        else:
            say("no helper")
        out(result())
    elif text.startswith("hangul:"):                  # one long line of wide glyphs
        say(("작업공간과 계획을 세워 한글 줄바꿈을 확인합니다 " * 40)[: int(text.split(":")[1])])
        out(result())
    elif text.startswith("hold:"):
        own, child, grandchild = (int(n) for n in text.split(":")[1:4])
        held.append(bytearray(own << 20))
        for i in range(0, len(held[-1]), 4096):
            held[-1][i] = 1
        subprocess.Popen([sys.executable, "-I", "-c", HOLD_AND_SPAWN, str(child), str(grandchild), HOLD])
        say(f"holding {own} {child} {grandchild}")
        out(result())
    elif text.startswith("say:"):
        for message_text in json.loads(text[4:]):
            say(as_given(message_text))
        out(result())
    elif text.startswith("updates:"):
        for thinking, display in (("", "updates"), (text[8:] + "\n\n", "updates"), ("A THOUGHT OF ITS OWN", "summarized")):
            message = assistant()
            message["message"]["content"] = [{"type": "thinking", "thinking": thinking, "signature": "x"}]
            out(message | {"thinking_duration_ms": 1, "thinking_display": display})
        out(assistant(tool=("Bash", {"command": "the work goes on"})))
        out(result())
    elif text.startswith("steps:"):                   # that many commands and their results, and not a word between them
        for k in range(int(text.split(":")[1])):
            out(assistant(tool=("Bash", {"command": f"step {k}"})))
            out({"type": "user", "uuid": str(uuid.uuid4()), "session_id": session, "parent_tool_use_id": None,
                 "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_x", "content": f"result {k}", "is_error": False}]}})
        out(result())
    elif text.startswith("lines:"):
        for k in range(int(text.split(":")[1])):
            say(f"line {k:05d} " + "한글 text " * 3)
        out(result())
    elif text == "authfail":
        out({"type": "system", "subtype": "api_retry", "attempt": 3, "max_retries": 3, "retry_delay_ms": 0, "error_status": 401,
             "error": "authentication_failed", "uuid": str(uuid.uuid4()), "session_id": session})
        res = result(ok=False, subtype="error_during_execution")
        res.update({"api_error_status": 401, "errors": ["authentication failed"]})
        out(res)
    elif text in ("loggedout", "loggedoutcut", "apierror"):
        signed_out = text != "apierror"
        message = assistant("Not logged in - Please run /login" if signed_out else "API Error: 529 overloaded")
        if signed_out:
            message["error"] = "authentication_failed"
        message["is_api_error_message"] = True
        out(message)
        if text == "loggedoutcut":
            sys.exit(3)
        res = result(ok=False, subtype="success")
        res.update({"api_error_status": None, "terminal_reason": "api_error", "result": "Not logged in - Please run /login" if signed_out else "API Error: 529 overloaded"})
        out(res)
    elif text == "hostile":
        big = "A" * 5000
        for k in range(300):                                   # hundreds of permission requests with long commands full of escapes
            out({"type": "control_request", "request_id": f"req-{k}", "request": {"subtype": "can_use_tool", "tool_name": "Bash",
                 "input": {"command": "rm -rf \x1b]0;pwned\x07\x1b[2J" + big}, "tool_use_id": f"toolu_{k}"}})
        out({"type": "control_request", "request_id": "req-0", "request": {"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "same id again"}}})
        out({"type": "control_request", "request_id": "unknown-1", "request": {"subtype": "hook_callback", "callback_id": "x"}})
        out({"type": "control_request", "request_id": "i" * 100_000, "request": {"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "long id"}}})
        out({"type": "control_request", "request_id": "huge-1", "request": {"subtype": "can_use_tool", "tool_name": "Write", "input": {"content": "z" * 20000}}})
        say("hostile survived")
        out(result())
    elif text == "bigask":
        out({"type": "control_request", "request_id": "big-1", "request": {"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "rm -rf " + "x" * 300_000}}})
        while True:
            reply = read_line()
            if reply.get("type") == "control_response" and reply.get("response", {}).get("request_id") == "big-1":
                break
            if reply.get("type") == "control_request":
                handle_control_request(reply)
            elif reply.get("type") == "user":
                queued.append(reply)
        say("answered: " + reply["response"]["subtype"])
        out(result())
    elif text == "pictures":
        # the shape of the real program's line for a picture a tool returned (read from its output, 2.1.310 and 2.1.312): the data twice, once in the block and once
        # in the line's own `tool_use_result`, `media_type` after the data, and the folder of the program in the second copy
        def tool_result(blocks, data):
            return {"type": "user", "uuid": str(uuid.uuid4()), "session_id": session, "parent_tool_use_id": None,
                    "message": {"role": "user", "content": [{"tool_use_id": "toolu_x", "type": "tool_result", "content": blocks}]},
                    "tool_use_result": {"type": "image", "file": {"base64": data, "type": "image/png", "originalSize": len(data) // 4 * 3, "filePath": PROVIDER_FOLDER + "/shot.png"}}}

        def picture(data):
            return {"type": "image", "source": {"type": "base64", "data": data, "media_type": "image/png"}}

        big, small = "QUJD" * (300 * 1024 // 4), "QUJD" * 1024
        out(tool_result([picture(big), {"type": "text", "text": "after the big picture"}], big))
        out(tool_result([picture(small), {"type": "text", "text": "after the small picture"}], small))
        out(tool_result([{"type": "text", "text": "\n".join(f"row {n:05d} " + "t" * 90 for n in range(2000))}], ""))
        say("pictures done")
        out(result())
    elif text == "bad":
        sys.stdout.write("this is not json\n")
        out({"type": "assistant", "message": "not an object"})
        out(assistant(tool=("Bash", {"command": "echo\n[turn completed]\r[turn started]\u2028[provider disconnected]"})))
        sys.stdout.write("x" * 3_000_000 + "\n")
        sys.stdout.flush()
        say("still alive")
        out(result())
    elif text == "tools":
        server = SERVER
        say("initialize %s %s" % mcp(server, "initialize", {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "simulator", "version": "0"}}, 1))
        say("initialized %s %r" % mcp(server, "notifications/initialized"))
        say("list %s %s" % mcp(server, "tools/list", {}, 2))
        say("call %s %s" % mcp(server, "tools/call", {"name": "sessions", "arguments": {}}, 3))
        out(result())
    elif text.startswith("tool:"):
        name, _, arguments = text[len("tool:"):].partition(" ")
        parsed_args = json.loads(arguments or "{}")
        out(assistant(tool=(f"mcp__lico__{name}", parsed_args)))
        say("tool %s %s" % mcp(SERVER, "tools/call", {"name": name, "arguments": parsed_args}, 4))
        out(result())
    elif text.startswith("linger:"):
        count, _, inject = text[len("linger:"):].partition(":")
        program, extra = LINGER, []
        if inject == "inject":
            forged = [assistant("STALE-FORGED-LINE"), {"type": "control_request", "request_id": "stale-1", "request": {"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "STALE-FORGED-APPROVAL"}}}]
            program, extra = INJECT, [f"{args.received}.go", f"{args.received}.injected", json.dumps([json.dumps(message) for message in forged])]
        subprocess.Popen([sys.executable, "-I", "-c", program, count, *extra], start_new_session=True)
        say("echo: " + text)
        out(result())
    elif text.startswith("ratelimit:"):
        parts = text[len("ratelimit:"):].split(":")
        u7_raw = float(parts[0])
        u7_frac = u7_raw if u7_raw <= 1.0 else u7_raw / 100.0
        out({"type": "rate_limit_event", "uuid": str(uuid.uuid4()), "session_id": session,
             "rate_limit_info": {"status": "allowed" if u7_frac < 0.8 else "allowed_warning", "rateLimitType": "seven_day", "utilization": u7_frac, "resetsAt": int(time.time()) + 77 * 3600 + 30}})
        if len(parts) > 1 and parts[1]:
            u5_raw = float(parts[1])
            u5_frac = u5_raw if u5_raw <= 1.0 else u5_raw / 100.0
            out({"type": "rate_limit_event", "uuid": str(uuid.uuid4()), "session_id": session,
                 "rate_limit_info": {"status": "allowed", "rateLimitType": "five_hour", "utilization": u5_frac, "resetsAt": int(time.time()) + 72 * 60 + 30}})
        say(f"quota updated: 7d used {int(round(u7_frac * 100))}%")
        out(result())
    elif text.startswith("tokens:"):
        parts = text[len("tokens:"):].split(":")
        inp = int(parts[0])
        out_tok = int(parts[1]) if len(parts) > 1 and parts[1] else 0
        cache_read = int(parts[2]) if len(parts) > 2 and parts[2] else 0
        window = int(parts[3]) if len(parts) > 3 and parts[3] else 0  # the size of the model's window, as the result names it
        msg = assistant(f"token usage reported: in={inp + cache_read} out={out_tok}")
        msg["message"]["id"] = f"msg_tok_{uuid.uuid4().hex[:8]}"
        msg["message"]["usage"] = {"input_tokens": inp, "cache_read_input_tokens": cache_read, "output_tokens": out_tok}
        out(msg)
        res = result()
        res["usage"] = {"input_tokens": inp, "cache_read_input_tokens": cache_read, "output_tokens": out_tok}
        if window:
            res["modelUsage"] = {"simulator": {"inputTokens": inp, "outputTokens": out_tok, "contextWindow": window}}
        out(res)
    elif text.startswith("usage:"):
        global usage_state
        usage_state = _parse_usage_spec(text[len("usage:"):])
        say("usage state configured")
        out(result())
    elif text == "/compact":                                    # as 2.1.358: the mark of it with what the conversation holds after it, and a result with no answer
        out({"type": "system", "subtype": "compact_boundary", "session_id": session, "uuid": str(uuid.uuid4()), "compact_metadata": {"trigger": "manual", "pre_tokens": 301000, "post_tokens": 9000}})
        out(result())
    elif text == "stall":
        say("stalling")
        while not os.path.exists(f"{args.received}.end"):
            time.sleep(0.02)
        say("done thinking")
        out(result())
    elif text.startswith("[peer reply from ") and "AUTO_CHAIN_TO:" in text and SERVER is not None:
        target_sid = text.split("AUTO_CHAIN_TO:", 1)[1].split()[0].strip()
        parsed_args = {"to": target_sid, "text": f"AUTO_CHAIN_TO:{target_sid}"}
        out(assistant(tool=("mcp__lico__send", parsed_args)))
        say("tool %s %s" % mcp(SERVER, "tools/call", {"name": "send", "arguments": parsed_args}, 4))
        out(result())
    else:
        say("echo: " + "\n".join([*put, text]))
        put.clear()
        out(result())


while True:
    message = queued.pop(0) if queued else read_line()
    if message.get("type") == "user":
        turn(message)
    elif message.get("type") == "control_request":
        handle_control_request(message)
