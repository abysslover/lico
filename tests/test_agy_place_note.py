"""M25-P39: a session of agy is told where it is. Measured with the real program on 2026-12-01 (`python -m lico_measure place-measure`, the plan's report): a block of embedded context in `session/prompt`
is read and kept in the conversation, a later one is the latest while the earlier one is still known, and the program has no start note of its own that the host may set. So the host gives the note of
the place (the Bots place, or a pinned Bot) in front of the words of the FIRST prompt after each start of the program (`components/agy/src/conn.rs`, `bots::note_for_agy`), and the reader of the program's own store
cuts the one line of the note out of what the person said (`agy_store`), so that what is shown of a conversation is what was said. Tried with the doubles through the real host: which start gets a note,
what the block is, that a move tells the program again, that a session in a folder that is no Bot's is told of the Dashboard alone, and that the history of a conversation that had a note shows no note."""

import json
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir

from tests import agy_store_db as db
from tests.test_agy_resume import CONVERSATION, EARLIER, opened
from tests.test_agy_session import agy_host, folder_in, records
from tests.test_agy_store_resume import open_it, put_store
from tests.adapter_helpers import wait_for
from tests.domain_helpers import lines, three_programs
from tests.test_pin_codex_agy import agy_starts, idle
from tests.test_pin_session import new, pin_session, unpin
from tests.test_pinned_bot import entry, folders, pin, say

URI = "lico://note/place"


def prompts(directory, start):
    """The blocks of each `session/prompt` that start number `start` of the agy double received, in the order it received them."""
    return [r["params"]["prompt"] for r in agy_starts(directory)[start]["requests"] if r.get("method") == "session/prompt"]


def kinds(prompt):
    return [block["type"] for block in prompt]


def given_the_tool(directory, start):
    """Whether the open call of start number `start` of the agy double carried the tool server of the host (M25-P40): the note names the tool exactly then, since it names only what the program has."""
    opened = [r for r in agy_starts(directory)[start]["requests"] if r.get("method") in ("session/new", "session/load", "session/resume")]
    assert len(opened) == 1, opened
    return bool(opened[0]["params"]["mcpServers"])


def test_an_agy_session_of_the_bots_place_is_told_where_it_is_with_its_first_prompt_and_only_that_one():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            assert entry(conn, sid)["scratch"] is True and "cwd" not in entry(conn, sid), "a session with no folder is the Bots place"
            say(conn, log, sid, "where are you?")
            first = prompts(directory, 0)
            assert len(first) == 1 and kinds(first[0]) == ["resource", "text"], first
            note = first[0][0]["resource"]
            assert (note["uri"], note["mimeType"]) == (URI, "text/plain"), note
            for word in ("Bots place", "slide switch", "first tab", "replaces any earlier Lico note"):
                assert word in note["text"], (word, note)
            assert "\n" not in note["text"], "one line"
            assert given_the_tool(directory, 0) and 'mcp_lico_bot(action="pin")' in note["text"], "this start was given the tool (M25-P40), so the note names it as the program shows it"
            assert first[0][1] == {"type": "text", "text": "where are you?"}, "the words of the person are sent as they were said"
            say(conn, log, sid, "and now")
            assert [kinds(p) for p in prompts(directory, 0)] == [["resource", "text"], ["text"]], "the program keeps the note in its conversation: it is given once for a start"
            assert not any("Lico note" in line or "Bots place" in line for line in lines(log, sid)), lines(log, sid)  # the person never reads the note in the record
        finally:
            host.stop()


def test_a_pin_and_an_unpin_tell_the_program_again_in_the_first_prompt_after_each_start_and_the_note_names_the_new_place():
    with private_dir() as directory:
        a, = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            say(conn, log, sid, "hello")
            done = pin_session(conn, sid, dir=str(a))
            assert (done["ok"], done["moved"]) == (1, True), done
            idle(conn, sid)
            say(conn, log, sid, "again")
            say(conn, log, sid, "and again")
            moved = prompts(directory, 1)
            assert [kinds(p) for p in moved] == [["resource", "text"], ["text"]], moved
            text = moved[0][0]["resource"]["text"]
            assert "this session is the pinned Bot of the folder" in text and str(a.resolve()) in text and done["address"] in text and "replaces any earlier Lico note" in text, text
            assert "\n" not in text and "Bots place" not in text, "the note of the new place says the new place, in one line"
            assert given_the_tool(directory, 1) and 'mcp_lico_bot(action="unpin")' in text, "a pinned Bot is given the tool too, and the note names it"
            gone = unpin(conn, done["address"])
            assert (gone["ok"], gone["moved"]) == (1, True), gone
            idle(conn, sid)
            say(conn, log, sid, "third")
            back = prompts(directory, 2)
            assert kinds(back[0]) == ["resource", "text"], back
            assert "this session is in the Bots place" in back[0][0]["resource"]["text"] and "this session is the pinned Bot" not in back[0][0]["resource"]["text"], back
            assert len(agy_starts(directory)) == 3, "one start for each place"
            assert not any("Lico note" in line for line in lines(log, sid)), lines(log, sid)
        finally:
            host.stop()


def test_a_pinned_agy_bot_is_told_it_is_one_and_a_session_in_a_folder_that_is_no_bots_is_told_of_the_dashboard_alone():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            made = pin(conn, a, kind="agy")
            assert made["ok"] == 1, made
            say(conn, log, made["session"], "who are you?")
            bot = prompts(directory, 0)
            assert kinds(bot[0]) == ["resource", "text"], bot
            text = bot[0][0]["resource"]["text"]
            assert "this session is the pinned Bot of the folder" in text and str(a.resolve()) in text and made["address"] in text, text
            plain = new(conn, "agy", cwd=str(b))
            say(conn, log, plain, "hello")
            [told, words] = prompts(directory, 1)[0]
            text = told["resource"]["text"]
            assert words == {"type": "text", "text": "hello"} and "mcp_lico_decision" in text and "대시보드" in text and "Bot" not in text and "\n" not in text, ("where the person decides (M31-P15), and of no place", text)
        finally:
            host.stop()


def test_the_history_of_a_conversation_that_had_a_note_shows_what_was_said_and_not_the_note():
    note = "Lico note (it replaces any earlier Lico note): this session is in the Bots place (it has no work folder). If the person asks where you are, say so."
    header = f"Content of {URI}:\n"
    now = 1_764_000_000
    rows = [
        # the first prompt of a start: the note and the words, as the program stores them (the whole text and one part for each block)
        (0, db.USER, db.payload(db.USER, now, joined=f"{header}{note}\nwhere are you?\nsecond line", blocks=[f"{header}{note}\n", "where are you?\nsecond line"])),
        (1, db.AGENT, db.payload(db.AGENT, now + 1, text="answer one", rendered="in the Bots place")),
        (2, db.USER, db.payload(db.USER, now + 5, text="and now?")),
        (3, db.AGENT, db.payload(db.AGENT, now + 6, text="answer two", rendered="still here")),
        # a start that had the note and no words (a prompt of nothing else) says nothing
        (4, db.USER, db.payload(db.USER, now + 9, joined=f"{header}{note}\n", blocks=[f"{header}{note}\n"])),
    ]
    with private_dir() as directory:
        folder = folder_in(directory)
        put_store(directory, rows)
        Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: EARLIER}), encoding="utf-8")
        host, log, received = agy_host(directory)
        try:
            conn = Conn(host.socket)
            sid = open_it(conn, folder)
            wait_for(lambda: opened(received) == [("session/resume", CONVERSATION)])
            shown = records(log, sid)
            text = "\n".join(shown)
            for said in (">> where are you?", "second line", "in the Bots place", ">> and now?", "still here"):
                assert said in text, (said, shown)
            assert "Lico note" not in text and "lico://note" not in text and "Content of" not in text, ("the note is the host's, not what was said", shown)
        finally:
            host.stop()
