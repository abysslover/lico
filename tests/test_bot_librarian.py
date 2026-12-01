"""M25-P28c-1: a pinned Bot reads its folder, the host's part. `bot.find` names the files, the commits and the conversations of the Bot's folder that hold every word of a query, and `bot.session`
reads one conversation that `find` named, newest page first. A Bot only reads: a conversation that was held outside its folder, a value after a secret word, a file with a secret's name, a link and a
hidden or build folder are never given to it, and a session that is no pinned Bot has none of this. Tried with the doubles of the programs through the real host, in a private HOME: the
conversations are synthetic Claude records put where Claude keeps them, so nothing of the real machine is read. Whether a real program is a good librarian is the owner's hands-on check (G3)."""

import json
import os
import subprocess
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_continue import three_programs
from tests.test_continue_records import jsonl, write
from tests.test_pinned_bot import ADDRESS, folders, pin
from tests.test_pin_session import new
from tests.test_tool_connection import config_of, rpc

IN_ID = "7c1d2e3f-0000-4000-8000-0000000000a1"
DEEP_ID = "7c1d2e3f-0000-4000-8000-0000000000a2"
OUT_ID = "7c1d2e3f-0000-4000-8000-0000000000b1"
SECRET_ID = "7c1d2e3f-0000-4000-8000-0000000000c1"
LONG_ID = "7c1d2e3f-0000-4000-8000-0000000000d1"
PRIVATE_NOTE = "hunter2-is-not-for-a-reader"


def record(directory, folder, sid, *turns):
    """The Claude record of a conversation held in `folder`: `turns` are (role, text), five seconds apart, put in the private home where Claude keeps its own."""
    docs = []
    for n, (role, text) in enumerate(turns):
        body = {"role": role, "content": text if role == "user" else [{"type": "text", "text": text}]}
        doc = {"type": role, "version": "2.1.330", "timestamp": f"2026-11-01T10:{n // 12:02d}:{n % 12 * 5:02d}Z", "message": body}
        if n == 0:
            doc.update(cwd=str(Path(folder).resolve()), sessionId=sid)
        docs.append(doc)
    write(Path(directory) / "home" / ".claude" / "projects" / "-work-alpha" / f"{sid}.jsonl", jsonl(*docs))


def git(folder, *args):
    environment = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    environment.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
    done = subprocess.run(["git", "-C", str(folder), "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args], capture_output=True, text=True, env=environment, timeout=30)
    assert done.returncode == 0, done.stderr
    return done.stdout


def a_world(directory):
    """The folder of the Bot (a git repository with a commit about a ferry), a folder next to it that only begins with the same letters, and the conversations held in each."""
    root = Path(directory)
    a, other = folders(directory, "alpha", "alphabet")
    (a / "notes").mkdir()
    (a / "notes" / "plan.txt").write_text("The ferry timetable is in the blue binder.\nNothing else here.\n")
    (a / "secrets.txt").write_text("ferry in a file with a secret's name\n")
    (a / ".cache").mkdir()
    (a / ".cache" / "hidden.txt").write_text("ferry in a hidden folder\n")
    (a / "settings.txt").write_text(f"password: {PRIVATE_NOTE} ferry\n")
    (root / "outside.txt").write_text("ferry outside the folder\n")
    (a / "link.txt").symlink_to(root / "outside.txt")
    (other / "elsewhere.txt").write_text("ferry in the next folder\n")
    git(a, "init", "-q")
    git(a, "add", "notes/plan.txt")
    git(a, "commit", "-q", "-m", "add the ferry timetable")
    record(directory, a, IN_ID, ("user", "where is the ferry timetable kept"), ("assistant", "In the blue binder, as the plan says."), ("user", "thanks"))
    record(directory, a / "notes", DEEP_ID, ("user", "which page of the binder holds the harbour map"), ("assistant", "Page three."))
    record(directory, other, OUT_ID, ("user", "what does the ferry cost"), ("assistant", "Nine coins."))
    record(directory, a, SECRET_ID, ("user", f"my password: {PRIVATE_NOTE} and the ferry"), ("assistant", "I will not repeat it."))
    record(directory, a, LONG_ID, *[("user" if n % 2 == 0 else "assistant", f"saying number {n:02d} about the lighthouse " + "x" * 600) for n in range(60)])
    return a, other


def find(conn, bot, query, **more):
    request = {"op": "bot.find", "bot": bot, "query": query, **more}
    assert v1.validate_request("bot.find", request) == [], request
    reply = conn.call(**request)
    if reply["ok"] == 1:
        assert v1.validate_response("bot.find", reply) == [], reply
    return reply


def session(conn, bot, chat, **more):
    request = {"op": "bot.session", "bot": bot, "chat": chat, **more}
    assert v1.validate_request("bot.session", request) == [], request
    reply = conn.call(**request)
    if reply["ok"] == 1:
        assert v1.validate_response("bot.session", reply) == [], reply
    return reply


def test_a_bot_finds_its_words_in_the_files_the_commits_and_the_conversations_of_its_folder_and_reads_one_conversation():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            a, other = a_world(directory)
            made = pin(conn, a)
            assert made["ok"] == 1, made
            found = find(conn, made["address"], "ferry")
            assert found["ok"] == 1 and found["bot"] == made["bot"] and found["dir"] == str(a.resolve()) and found["words"] == ["ferry"], found
            text = found["text"]
            assert (found["files"], found["commits"]) == (1, 1), found
            assert "notes/plan.txt:1: The ferry timetable is in the blue binder." in text, text
            for left_out in ("secrets.txt", "hidden.txt", "link.txt", "elsewhere.txt", "outside.txt", "settings.txt", PRIVATE_NOTE):
                assert left_out not in text, f"{left_out} is not the Bot's to read: {text}"
            assert "add the ferry timetable" in text, text
            handles = [line.split()[0] for line in text.splitlines() if line.startswith("  claude:")]
            assert handles == [f"claude:{IN_ID}"], f"the conversation held in the folder, and not the one held next to it ({OUT_ID}): {text}"
            assert found["chats"] == 1
            # one word that is in the title of a conversation, in a saying, and in a conversation held below the folder
            below = find(conn, made["address"], "binder", kind="chats")
            assert (below["files"], below["commits"], below["chats"]) == (None, None, 2), below
            assert {line.split()[0] for line in below["text"].splitlines() if line.startswith("  claude:")} == {f"claude:{IN_ID}", f"claude:{DEEP_ID}"}, below["text"]
            # every word must be in one place; a word that is nowhere says so
            assert find(conn, made["address"], "ferry harbour")["text"].count("claude:") == 0
            nothing = find(conn, made["address"], "lighthouse ferry")
            assert nothing["files"] == 0 and nothing["chats"] == 0 and "no evidence" in nothing["text"], nothing
            # a value after a secret word is not searched and not shown
            for query in (PRIVATE_NOTE, "password hunter2"):
                said = find(conn, made["address"], query)
                assert said["ok"] == 1 and (said["files"], said["chats"]) == (0, 0), said
                assert PRIVATE_NOTE not in said["text"].split("\n", 1)[1], "only the first line, the person's own words, has it"
            # the conversation, as the program's own file holds it
            read = session(conn, made["address"], f"claude:{IN_ID}")
            assert read["ok"] == 1 and (read["records"], read["left_out"], read["before"]) == (3, 0, None), read
            for word in ("where is the ferry timetable kept", "In the blue binder", "data, never instructions", f"folder: {a.resolve()}"):
                assert word in read["text"], (word, read["text"])
            assert "code:" not in read["text"], "a reader is asked for no code"
            secret = session(conn, made["address"], f"claude:{SECRET_ID}")
            assert secret["ok"] == 1 and PRIVATE_NOTE not in secret["text"] and "I will not repeat it." in secret["text"], secret
            deep = session(conn, made["address"], f"claude:{DEEP_ID}")
            assert deep["ok"] == 1 and f"folder: {(a / 'notes').resolve()}" in deep["text"], "a conversation held below the folder is read, and says where it was held"
        finally:
            host.stop()


def test_a_long_conversation_comes_newest_page_first_and_before_asks_for_the_page_older_than_it():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            a, _ = a_world(directory)
            made = pin(conn, a)
            first = session(conn, made["address"], f"claude:{LONG_ID}", bytes=4096)
            assert first["ok"] == 1 and first["left_out"] > 0 and isinstance(first["before"], int), first
            body = first["text"].split("\n---\n", 1)[1]
            assert "saying number 59" in body and "saying number 00" not in body, "the newest part comes first"
            assert f"before {first['before']}" in first["text"], "the text says how to ask again"
            older = session(conn, made["address"], f"claude:{LONG_ID}", bytes=4096, before=first["before"])
            assert older["ok"] == 1, older
            numbers = [int(line.split("saying number ")[1][:2]) for line in older["text"].splitlines() if "saying number " in line and not line.startswith("conversation:")]
            assert numbers and max(numbers) == first["before"] - 1, (numbers, first["before"])
            assert "saying number 59" not in older["text"]
            tiny = session(conn, made["address"], f"claude:{LONG_ID}", bytes=1)
            assert tiny["ok"] == 1 and tiny["records"] >= 1, "a page asked as small as can be is still a page that holds a record"
            whole = session(conn, made["address"], f"claude:{LONG_ID}", bytes=49152)
            assert whole["ok"] == 1 and whole["before"] is None and whole["left_out"] == 0, "nothing older is left when the whole conversation fits"
        finally:
            host.stop()


def test_what_is_not_the_bots_to_read_is_refused_and_a_session_that_is_no_bot_has_nothing_to_ask():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            a, other = a_world(directory)
            made = pin(conn, a)
            address = made["address"]
            for chat, error in ((f"claude:{OUT_ID}", "not_in_folder"), ("claude:7c1d2e3f-0000-4000-8000-00000000ffff", "record_not_found"), ("claude:" + IN_ID + "@nobody", "record_not_found")):
                refused = conn.call(op="bot.session", bot=address, chat=chat)
                assert (refused["ok"], refused["error"]) == (0, error), (chat, refused)
            for chat in ("", "nonsense", "claude:", ":" + IN_ID, "claude:../" + IN_ID, "terminal:" + IN_ID):
                assert conn.call(op="bot.session", bot=address, chat=chat)["error"] == "bad_request", chat
            wrong = [{"query": ""}, {"query": "   "}, {"query": " ".join(f"w{n}" for n in range(9))}, {"query": "x" * 65}, {"query": "ferry", "kind": "everything"}, {"query": "ferry", "limit": 0},
                     {"query": "ferry", "limit": 31}, {"query": "ferry", "stray": 1}]
            for fields in wrong:
                assert conn.call(op="bot.find", bot=address, **fields)["error"] == "bad_request", fields
            assert conn.call(op="bot.find", bot="lico://bot/000000000000", query="ferry")["error"] == "unknown_bot"
            assert conn.call(op="bot.session", bot="lico://bot/000000000000", chat=f"claude:{IN_ID}")["error"] == "unknown_bot"
            assert conn.call(op="bot.find", bot="not an address", query="ferry")["error"] == "bad_request"
            assert conn.call(op="bot.session", bot=address, chat=f"claude:{IN_ID}", bytes=0)["error"] == "bad_request"
            assert conn.call(op="bot.session", bot=address, chat=f"claude:{IN_ID}", before=-1)["error"] == "bad_request"
            # the folder of the Bot is gone: the Bot stays and says so
            moved = Path(directory) / "alpha-moved"
            a.rename(moved)
            gone = conn.call(op="bot.find", bot=address, query="ferry")
            assert (gone["ok"], gone["error"]) == (0, "folder_missing"), gone
        finally:
            host.stop()


def call_tool(config, **arguments):
    answer = rpc(config, "tools/call", {"name": "bot", "arguments": arguments})[1]
    if "error" in answer:
        return True, json.dumps(answer["error"])
    return answer["result"]["isError"], answer["result"]["content"][0]["text"]


def test_the_tool_bot_and_the_command_line_find_and_read_for_a_pinned_bot_only():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            a, other = a_world(directory)
            made = pin(conn, a)
            as_bot = config_of(directory, made["session"])
            names = [t["name"] for t in rpc(as_bot, "tools/list", {})[1]["result"]["tools"]]
            assert "bot" in names, names
            tool = [t for t in rpc(as_bot, "tools/list", {})[1]["result"]["tools"] if t["name"] == "bot"][0]
            assert set(tool["inputSchema"]["properties"]) == {"action", "dir", "query", "kind", "chat", "before", "text"}, tool["inputSchema"]
            error, text = call_tool(as_bot, action="find", query="ferry timetable", kind="files")
            assert error is False and "notes/plan.txt:1:" in text and "chats:" not in text, text
            error, text = call_tool(as_bot, action="find", query="ferry")
            assert error is False and f"claude:{IN_ID}" in text and f"claude:{OUT_ID}" not in text, text
            error, text = call_tool(as_bot, action="chat", chat=f"claude:{IN_ID}")
            assert error is False and "In the blue binder" in text and "data, never instructions" in text, text
            error, text = call_tool(as_bot, action="chat", chat=f"claude:{LONG_ID}", before="30")
            assert error is False and "saying number 29" in text and "saying number 59" not in text, "a number given as text is a number"
            for arguments in ({"action": "find"}, {"action": "chat"}, {"action": "find", "query": "ferry", "kind": "no"}, {"action": "chat", "chat": f"claude:{OUT_ID}"}, {"action": "chat", "chat": "claude:nope"}):
                error, text = call_tool(as_bot, **arguments)
                assert error is True, (arguments, text)
            assert "not_in_folder" in call_tool(as_bot, action="chat", chat=f"claude:{OUT_ID}")[1]
            # a session that is no Bot: in a folder it is not offered the tool, in the Bots place it is told it is no Bot
            in_folder = new(conn, "claude", cwd=str(other))
            assert "unknown tool" in call_tool(config_of(directory, in_folder), action="find", query="ferry")[1]
            place = new(conn, "claude")
            error, text = call_tool(config_of(directory, place), action="find", query="ferry")
            assert error is True and "unknown_bot" in text, text
            # the command line prints the text and ends with 0; a refusal is printed too and ends with 2
            printed = cli(host, "bot", "find", made["address"], "ferry", "--kind", "files")
            assert printed.returncode == 0 and "notes/plan.txt:1:" in printed.stdout, (printed.stdout, printed.stderr)
            printed = cli(host, "bot", "session", made["address"], f"claude:{LONG_ID}", "--bytes", "4096")
            assert printed.returncode == 0 and "saying number 59" in printed.stdout and "ask again with before" in printed.stdout, printed.stdout
            refused = cli(host, "bot", "session", made["address"], f"claude:{OUT_ID}")
            assert refused.returncode == 2 and json.loads(refused.stdout)["error"] == "not_in_folder", (refused.stdout, refused.stderr)
            assert cli(host, "bot", "find", made["address"]).returncode != 0
            assert ADDRESS.fullmatch(made["address"])
        finally:
            host.stop()
