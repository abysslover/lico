"""M25-P28c-2: a pinned Bot keeps one note of its own, the host's part. The note is the one thing a Bot writes (the owner's answer to OD-174): one plain text at `lico://bot/<id>/memory`, kept in the state
folder of the host and never in the owner's folder, written whole by the Bot itself through the tool `bot` (`remember`), read back by the Bot (`memory`) and by the person (`bot.memory`, `lico bot memory`),
with the version before it kept once. A session that is no pinned Bot has no note and cannot touch another Bot's. Tried with the doubles of the programs through the real host, in a private HOME. Whether a
real program writes a good note is the owner's hands-on check (G3)."""

import json
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_bot_librarian import call_tool
from tests.test_continue import three_programs
from tests.test_pin_session import new, note_of, settled, starts
from tests.test_pinned_bot import folders, pin, say
from tests.test_tool_connection import config_of, rpc

FIRST = "2026-12-02 decided: the Bot only reads and keeps this note.\n2026-12-02 done: the search, where it is written: the plan of the librarian.\n"
SECOND = FIRST + "2026-12-02 open: the listener of slash commands.\n"


def memory(conn, bot, **more):
    request = {"op": "bot.memory", "bot": bot, **more}
    assert v1.validate_request("bot.memory", request) == [], request
    reply = conn.call(**request)
    if reply["ok"] == 1:
        assert v1.validate_response("bot.memory", reply) == [], reply
    return reply


def the_file(directory, bot, before=False):
    return Path(directory) / "bot_memory" / f"{bot}{'.before' if before else ''}.txt"


def test_a_pinned_bot_writes_its_one_note_whole_through_the_tool_and_the_person_reads_it_and_the_version_before():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            a, b = folders(directory, "alpha", "beta")
            made, other = pin(conn, a), pin(conn, b)
            as_bot, as_other = config_of(directory, made["session"]), config_of(directory, other["session"])
            tool = [t for t in rpc(as_bot, "tools/list", {})[1]["result"]["tools"] if t["name"] == "bot"][0]
            assert set(tool["inputSchema"]["properties"]) == {"action", "dir", "query", "kind", "chat", "before", "text"}, tool["inputSchema"]
            assert "memory|remember" in tool["inputSchema"]["properties"]["action"]["description"], tool["inputSchema"]

            # no note yet: the tool says so in words that are no note, the op answers with an empty text, the list has no size
            error, text = call_tool(as_bot, action="memory")
            assert error is False and text.startswith("There is no note yet"), text
            empty = memory(conn, made["address"])
            assert (empty["text"], empty["bytes"], empty["at"], empty["pinned"], empty["previous"], empty["address"]) == ("", 0, None, True, False, made["address"] + "/memory"), empty
            listed = conn.call(op="bot.list")
            assert v1.validate_response("bot.list", listed) == [] and all("memory_bytes" not in item for item in listed["bots"]), listed
            printed = cli(host, "bot", "memory", made["address"])
            assert printed.returncode == 0 and json.loads(printed.stdout)["bytes"] == 0, (printed.stdout, printed.stderr)

            # the Bot writes the note whole
            error, text = call_tool(as_bot, action="remember", text=FIRST)
            assert (error, json.loads(text)) == (False, {"saved": True, "changed": True, "bytes": len(FIRST.encode()), "address": made["address"] + "/memory"}), text
            assert call_tool(as_bot, action="memory") == (False, FIRST), "the tool gives the note back exactly as it was written"
            got = memory(conn, made["address"])
            assert (got["text"], got["bytes"], got["pinned"], got["previous"]) == (FIRST, len(FIRST.encode()), True, False), got
            assert abs(got["at"] - time.time()) < 60, got
            assert memory(conn, made["address"] + "/memory")["text"] == FIRST and memory(conn, made["bot"])["text"] == FIRST, "the id, the address of the Bot and the address of its note name the same note"
            assert memory(conn, made["address"], previous=True)["text"] == "", "no version before the first note"
            assert the_file(directory, made["bot"]).stat().st_mode & 0o777 == 0o600 and the_file(directory, made["bot"]).parent.stat().st_mode & 0o777 == 0o700
            listed = conn.call(op="bot.list")
            assert v1.validate_response("bot.list", listed) == [], listed
            by_bot = {item["bot"]: item for item in listed["bots"]}
            assert (by_bot[made["bot"]]["memory_bytes"], "memory_bytes" in by_bot[other["bot"]]) == (len(FIRST.encode()), False), by_bot

            # the second note replaces the first whole and the first is kept as the version before; the same text again changes nothing
            error, text = call_tool(as_bot, action="remember", text=SECOND)
            assert error is False and json.loads(text)["changed"] is True, text
            assert memory(conn, made["address"])["text"] == SECOND and memory(conn, made["address"], previous=True)["text"] == FIRST
            error, text = call_tool(as_bot, action="remember", text=SECOND)
            assert error is False and json.loads(text)["changed"] is False and memory(conn, made["address"], previous=True)["text"] == FIRST, text
            assert the_file(directory, made["bot"], before=True).read_text() == FIRST and the_file(directory, made["bot"]).read_text() == SECOND

            # what is refused leaves the note as it was, and the words say what to do
            for arguments, why in (({"action": "remember"}, "bad_request"), ({"action": "remember", "text": "  \n"}, "empty"), ({"action": "remember", "text": "a\u0000b"}, "bad_text"),
                                   ({"action": "remember", "text": "a\u001b[31mb"}, "bad_text"), ({"action": "remember", "text": "x" * 65537}, "too_long")):
                error, text = call_tool(as_bot, **arguments)
                assert error is True and why in text, (arguments.get("action"), why, text[:200])
            assert call_tool(as_bot, action="memory") == (False, SECOND), "a refused write changed nothing"
            for size, advised in ((49152, False), (49153, True)):  # the advice to condense starts past 48 KiB
                error, text = call_tool(as_bot, action="remember", text="m" * size)
                assert (error, "advice" in json.loads(text), json.loads(text)["bytes"]) == (False, advised, size), text
            error, text = call_tool(as_bot, action="remember", text="n" * 65536)
            assert error is False and "advice" in json.loads(text) and json.loads(text)["bytes"] == 65536, "exactly 64 KiB is kept, with the advice to condense it"
            assert memory(conn, made["address"], previous=True)["text"] == "m" * 49153, "the version before is the note that was replaced, whatever its size"
            assert call_tool(as_bot, action="remember", text=SECOND)[0] is False and call_tool(as_bot, action="remember", text=FIRST)[0] is False
            assert (memory(conn, made["address"])["text"], memory(conn, made["address"], previous=True)["text"]) == (FIRST, SECOND)

            # the other Bot has a note of its own that does not meet this one; a session that is no Bot has none and cannot write one
            assert call_tool(as_other, action="memory")[1].startswith("There is no note yet")
            assert call_tool(as_other, action="remember", text="the note of beta\n")[0] is False
            assert (call_tool(as_bot, action="memory")[1], call_tool(as_other, action="memory")[1]) == (FIRST, "the note of beta\n")
            assert the_file(directory, other["bot"]).read_text() == "the note of beta\n"
            in_folder = new(conn, "claude", cwd=str(a))
            assert "unknown tool" in call_tool(config_of(directory, in_folder), action="memory")[1], "a session in a folder that is no Bot's is not offered the tool"
            place = new(conn, "claude")
            for arguments in ({"action": "memory"}, {"action": "remember", "text": "mine now"}):
                error, text = call_tool(config_of(directory, place), **arguments)
                assert error is True and "unknown_bot" in text, (arguments, text)
            assert not (Path(directory) / "bot_memory" / f"{place}.txt").exists()

            # the person's reads: the command prints the note and ends with 0, the version before with --previous, a refusal is printed and ends with 2
            printed = cli(host, "bot", "memory", made["address"])
            assert printed.returncode == 0 and printed.stdout == FIRST, (printed.stdout, printed.stderr)
            printed = cli(host, "bot", "memory", made["address"] + "/memory", "--previous")
            assert printed.returncode == 0 and printed.stdout == SECOND, (printed.stdout, printed.stderr)
            refused = cli(host, "bot", "memory", "lico://bot/000000000000")
            assert refused.returncode == 2 and json.loads(refused.stdout)["error"] == "unknown_bot", (refused.stdout, refused.stderr)
            assert cli(host, "bot", "memory").returncode != 0 and cli(host, "bot", "memory", made["address"], "--other").returncode != 0
            assert conn.call(op="bot.memory", bot="lico://bot/xyz")["error"] == "bad_request"
            assert conn.call(op="bot.memory", bot=made["address"], text="x")["error"] == "bad_request", "an op that only reads takes no text"
            assert conn.call(op="bot.memory", bot=made["address"], previous="yes")["error"] == "bad_request"

            # a note stays when its Bot is let go and is read by its address; an address with no Bot and no note is unknown
            assert conn.call(op="bot.unpin", bot=other["address"])["ok"] == 1
            kept = memory(conn, other["address"])
            assert (kept["ok"], kept["text"], kept["pinned"]) == (1, "the note of beta\n", False), kept
            assert conn.call(op="bot.memory", bot="lico://bot/000000000000/memory")["error"] == "unknown_bot"
            say(conn, log, made["session"], "hello")
            time.sleep(1.5)  # the host writes its registry within a second of a change: a restart before that finds a session with nothing to resume
            count = settled(directory)
        finally:
            host.stop()

        # a new host on the same folder: the note is there, and the program that is brought back is told how big it is and how old
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            kept = memory(conn, made["address"])
            assert (kept["ok"], kept["text"]) == (1, FIRST), kept
            assert memory(conn, made["address"], previous=True)["text"] == SECOND
            deadline = time.time() + 20
            while len(starts(directory)) <= count and time.time() < deadline:
                time.sleep(0.2)
            note = note_of(starts(directory)[-1])
            assert made["address"] + "/memory" in note and f"the note is {len(FIRST.encode())} bytes, written " in note and 'action="remember"' in note, note
        finally:
            host.stop()
