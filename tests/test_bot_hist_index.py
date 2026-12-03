"""M25-P28c-4b: the index of the conversations, the host's part. A search of the conversations of a pinned Bot (`bot.find`, `lico bot find`) reads fewer of them once the host has made an index of what was
said in them: one index for every conversation on the machine, made in the background, that only rules out the conversations that cannot hold every word, so what the search finds is what the plain search
finds (and, for a conversation older than the plain search reaches, more). `history` in the reply says how it stood (`none`, `building`, `fresh`, `partial`). A conversation written after the index is read as it
is and the index is made again; a Bot narrows the one index by the folder of each conversation, so a second Bot needs no index of its own. Tried through the real host with the doubles of the programs in a
private HOME, the conversations being synthetic Claude records; the times that keep a build from starting too soon are shortened by the environment variables of the host that can only shorten them. How fast
it is on the real archive is measured by hand and written in the report."""

import json
import re
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli, start
from lico_measure.rig import private_dir

from tests.test_bot_librarian import DEEP_ID, IN_ID, OUT_ID, PRIVATE_NOTE, a_world, find, record
from tests.test_codex_adapter import usual_umask
from tests.test_continue import program_args
from tests.test_pinned_bot import pin


def hist_host(directory, more_env=None):
    """A host with the doubles as its programs and the index made as soon as it is wanted: a record is old enough at once, a build may follow a build at once, one new conversation or an index of any age asks for one."""
    env = {"LICO_HIST_INDEX_YOUNG_MS": "0", "LICO_HIST_INDEX_SPACING_MS": "0", "LICO_HIST_INDEX_MIN_NEW": "1", "LICO_HIST_INDEX_AGE_SECS": "0", **(more_env or {})}
    with usual_umask():
        return start(directory, extra=program_args(directory), sessions=0, producing=0, history=0, retain=100000, env_overrides=env)


def handles(reply):
    """The conversations a reply names, as `claude:ID`, in a fixed order."""
    return sorted(line.split()[0] for line in reply["text"].splitlines() if line.startswith("  claude:"))


def fresh(conn, address, query, timeout=30):
    """Search until the index says it holds every conversation of the Bot's folder (a search starts a build when one is wanted; it does not wait for it)."""
    end = time.monotonic() + timeout
    while True:
        reply = find(conn, address, query, kind="chats")
        assert reply["ok"] == 1, reply
        if reply["history"]["state"] == "fresh":
            return reply
        assert time.monotonic() < end, f"the index of the conversations did not become fresh: {reply['history']}"
        time.sleep(0.2)


def test_the_conversations_are_indexed_in_the_background_and_the_answer_is_the_one_the_plain_search_gives():
    with private_dir() as directory:
        host, _ = hist_host(directory)
        try:
            conn = Conn(host.socket)
            a, other = a_world(directory)
            made = pin(conn, a)
            assert made["ok"] == 1, made
            address = made["address"]
            first = find(conn, address, "binder", kind="chats")
            assert first["ok"] == 1 and first["history"]["state"] == "building" and first["history"]["covered"] == 0, first
            assert (first["files"], first["commits"], first["chats"], first["index"]) == (None, None, 2, None), "a search that does not look at the files says nothing of their index"
            assert handles(first) == [f"claude:{IN_ID}", f"claude:{DEEP_ID}"], first["text"]
            assert "history: " in first["text"] and "index: " not in first["text"], first["text"]
            assert find(conn, address, "ferry", kind="files")["history"] is None, "a search that does not look at the conversations says nothing of their index"

            second = fresh(conn, address, "binder")
            history = second["history"]
            assert (history["uncovered"], history["unusable"], history["late"], history["failed"]) == (0, 0, 0, None), history
            assert (history["covered"], history["unread"]) == (4, 2), f"the four conversations held in the folder and below it are in the index, and the two that say nothing of a binder are not read: {history}"
            assert (second["chats"], handles(second)) == (first["chats"], handles(first)), "the same answer"
            assert "history: fresh (4 conversations in it, 2 of them not read, 0 not in it)" in second["text"], second["text"]
            assert re.search(r"^chats: 2 of 2 that hold every word \(4 looked at, 1 read, 0 could not be read, 2 ruled out by the index\)$", second["text"], re.M), second["text"]

            # what the search hides, the index does not hold; a word that is nowhere says so; the answer follows the words
            for query, count in (("ferry", 1), ("ferry harbour", 0), ("lighthouse", 1), ("lighthouse ferry", 0), (PRIVATE_NOTE, 0), ("password hunter2", 0), ("nonexistentword", 0), ("blue binder", 1), ("harbour map", 1)):
                said = find(conn, address, query, kind="chats")
                assert said["chats"] == count and said["history"]["state"] == "fresh", (query, said)
                assert PRIVATE_NOTE not in said["text"].split("\n", 1)[1], "only the first line, the person's own words, may have it"

            # the one index of the machine serves a second Bot at once: it holds the conversation of the folder next door, which the first Bot never gets
            next_door = pin(conn, other)
            assert next_door["ok"] == 1, next_door
            door = find(conn, next_door["address"], "ferry", kind="chats")
            assert (door["chats"], handles(door), door["history"]["state"]) == (1, [f"claude:{OUT_ID}"], "fresh"), door
            assert handles(find(conn, address, "ferry cost", kind="chats")) == [], "and the first Bot is not told of it"

            via_cli = cli(host, "bot", "find", address, "binder", "--kind", "chats")
            assert via_cli.returncode == 0 and "history: fresh (" in via_cli.stdout and f"claude:{IN_ID}" in via_cli.stdout, (via_cli.stdout, via_cli.stderr)
        finally:
            host.stop()


def test_a_conversation_written_after_the_index_is_found_as_it_is_and_the_index_follows_it():
    with private_dir() as directory:
        host, _ = hist_host(directory)
        try:
            conn = Conn(host.socket)
            a, _other = a_world(directory)
            address = pin(conn, a)["address"]
            fresh(conn, address, "binder")

            turns = [("user", "where is the ferry timetable kept"), ("assistant", "In the blue binder, as the plan says."), ("user", "thanks"), ("assistant", "and the spare lamp is in the cellar")]
            record(directory, a, IN_ID, *turns)  # the conversation grew after the index was made
            grown = find(conn, address, "cellar", kind="chats")
            assert handles(grown) == [f"claude:{IN_ID}"], grown["text"]
            assert grown["history"]["state"] in ("building", "partial", "fresh") and grown["history"]["uncovered"] in (0, 1), grown["history"]
            settled = fresh(conn, address, "cellar")
            assert handles(settled) == [f"claude:{IN_ID}"] and settled["history"]["uncovered"] == 0, "a build that the grown conversation asked for ends with it in"
            assert handles(find(conn, address, "binder", kind="chats")) == [f"claude:{IN_ID}", f"claude:{DEEP_ID}"], "and what it said before is still found"

            new = "7c1d2e3f-0000-4000-8000-0000000000e1"
            record(directory, a, new, ("user", "is the quay open on sundays"), ("assistant", "The quay is open on sundays."))  # a conversation that did not exist when the index was made
            added = find(conn, address, "quay", kind="chats")
            assert handles(added) == [f"claude:{new}"], added["text"]
            assert fresh(conn, address, "quay")["history"]["covered"] == 5, "the four that were there and the new one"
        finally:
            host.stop()


def test_a_word_said_long_ago_in_a_long_conversation_is_found_through_the_index_which_holds_more_of_it_than_the_plain_search_reads():
    with private_dir() as directory:
        host, _ = hist_host(directory)
        try:
            conn = Conn(host.socket)
            a, _other = a_world(directory)
            long_id = "7c1d2e3f-0000-4000-8000-0000000000e2"
            filler = "bollard capstan " * 3200  # 51,200 bytes of words that are not the one asked for
            turns = [("user", "hello there"), ("assistant", "the keeper of the lighthouse is called Wilhelmina")]
            turns += [("user" if n % 2 == 0 else "assistant", f"{filler}part {n}") for n in range(6)]  # 300 KiB after it: more than the newest 256 KiB a plain search reads
            record(directory, a, long_id, *turns)
            address = pin(conn, a)["address"]
            first = find(conn, address, "wilhelmina", kind="chats")
            assert first["ok"] == 1 and first["history"]["state"] == "building" and handles(first) == [], "without the index the plain search reads the newest 256 KiB and does not reach it: " + first["text"]
            found = fresh(conn, address, "wilhelmina")
            assert handles(found) == [f"claude:{long_id}"], "the index holds all of what was said, so it names the conversation and the search reads it in depth: " + found["text"]
            assert "Wilhelmina" in found["text"], found["text"]
        finally:
            host.stop()


def test_a_record_that_is_too_long_for_a_search_is_not_tried_again_once_the_index_knows_it_and_the_search_says_how_many_it_passed_over():
    with private_dir() as directory:
        host, _ = hist_host(directory)
        try:
            conn = Conn(host.socket)
            a, _other = a_world(directory)
            big = "7c1d2e3f-0000-4000-8000-0000000000e2"
            record(directory, a, big, ("user", "the long talk about the old bridge"), ("assistant", "The old bridge is closed."))
            with open(Path(directory) / "home" / ".claude" / "projects" / "-work-alpha" / f"{big}.jsonl", "r+b") as long_record:
                long_record.truncate(2 * 1024**3 + 1)  # more than the index reads as a stream (2 GiB): a sparse file, nothing is written
            address = pin(conn, a)["address"]
            first = find(conn, address, "nonexistentword", kind="chats")
            assert first["ok"] == 1 and first["history"]["state"] == "building", first
            assert re.search(r"^chats: 0 of 0 that hold every word \(5 looked at, 5 read, 1 could not be read\)$", first["text"], re.M), "without the index the record is tried, and refused: " + first["text"]

            second = fresh(conn, address, "nonexistentword")
            assert (second["history"]["covered"], second["history"]["uncovered"], second["history"]["unread"]) == (5, 0, 4), second["history"]
            assert re.search(r"^chats: 0 of 0 that hold every word \(5 looked at, 0 read, 0 could not be read, 4 ruled out by the index, 1 too long to read\)$", second["text"], re.M), second["text"]
            kept = (Path(directory) / "hist_index" / "manifest").read_text()
            assert len(re.findall(r"^d l ", kept, re.M)) == 1 and len(re.findall(r"^d b ", kept, re.M)) == 0, "the long record is in the table as one that is long"

            # the ones that can be read are found as before, and the long one takes none of the room of the newest forty
            found = find(conn, address, "binder", kind="chats")
            assert handles(found) == [f"claude:{IN_ID}", f"claude:{DEEP_ID}"] and "1 too long to read" in found["text"], found["text"]
            # a record written again is judged anew: the index no longer knows it, so a search tries it (it is still long: refused, then passed over)
            with open(Path(directory) / "home" / ".claude" / "projects" / "-work-alpha" / f"{big}.jsonl", "r+b") as long_record:
                long_record.truncate(66 * 1024 * 1024)
            again = find(conn, address, "nonexistentword", kind="chats")
            assert "too long to read" not in again["text"] and re.search(r"1 could not be read", again["text"]), again["text"]
        finally:
            host.stop()


def a_long_record(directory, a, sid, mib=65):
    """A conversation whose record is longer than a search opens (64 MiB): what was said is at its head and the rest is a sparse file (nothing is written)."""
    record(directory, a, sid, ("user", "the long talk about the weather"), ("assistant", "The old bridge is closed since the flood."))
    with open(Path(directory) / "home" / ".claude" / "projects" / "-work-alpha" / f"{sid}.jsonl", "r+b") as long_record:
        long_record.truncate(mib * 1024 * 1024)


def test_a_record_over_64_mib_is_read_as_a_stream_when_the_index_names_it_and_is_ruled_out_by_its_words():
    with private_dir() as directory:
        host, _ = hist_host(directory)
        try:
            conn = Conn(host.socket)
            a, _other = a_world(directory)
            big = "7c1d2e3f-0000-4000-8000-0000000000e3"
            a_long_record(directory, a, big)
            address = pin(conn, a)["address"]
            first = find(conn, address, "flood", kind="chats")
            assert first["history"]["state"] == "building" and handles(first) == [], "without the index a search refuses a record that long: " + first["text"]
            assert re.search(r"1 could not be read", first["text"]), first["text"]

            found = fresh(conn, address, "flood")
            assert handles(found) == [f"claude:{big}"] and "bridge is closed" in found["text"], "the index holds what was said in it, and the search reads the record as a stream: " + found["text"]
            assert re.search(r"^chats: 1 of 1 that hold every word \(5 looked at, 1 read, 0 could not be read, 4 ruled out by the index, 1 of them long records read in depth\)$", found["text"], re.M), found["text"]
            assert "left unread" not in found["text"] and "limits:" not in found["text"], found["text"]
            kept = (Path(directory) / "hist_index" / "manifest").read_text()
            assert len(re.findall(r"^d p0/1 ", kept, re.M)) == 1 and len(re.findall(r"^d l ", kept, re.M)) == 0, "the record is in the table as one piece with its text (its sparse tail is one line, which starts in the first piece: the pieces are cut by the starts of lines)"

            # a word that is not in it rules it out: the record is not read again, and a word of another conversation does not take it
            nothing = find(conn, address, "nonexistentword", kind="chats")
            assert re.search(r"^chats: 0 of 0 that hold every word \(5 looked at, 0 read, 0 could not be read, 5 ruled out by the index\)$", nothing["text"], re.M), nothing["text"]
            assert handles(find(conn, address, "binder", kind="chats")) == [f"claude:{IN_ID}", f"claude:{DEEP_ID}"]
        finally:
            host.stop()


def a_record_with_what_is_said_far_apart(directory, a, sid):
    """A real record of about 69 MiB (not a sparse one): the head says the zeppelin (not in the title, which is the first thing the person said, or the title would find it), then lines that say nothing up to the second piece of 32 MiB, 4 MB of sayings there, lines that say nothing up to the third
    piece, and 4 MB of sayings there that end with the marzipan. Of what was said after the head there are 8 MB, which is more than the 7 MiB that 0.9.32 kept of a long record: its newest."""
    record(directory, a, sid, ("user", "the old talk about the hangar"), ("assistant", "The zeppelin hangar is closed."))
    filler = (json.dumps({"type": "attachment", "attachment": {"type": "x" * 30000}}) + "\n").encode()

    def pad_to(out, size):
        while out.tell() < size:
            out.write(filler)

    def say(out, first, last, closing):
        for n in range(first, last):
            text = f"talk {n} " + "lorem ipsum " * 330 + (closing if n == last - 1 else "")
            doc = {"type": "assistant", "version": "2.1.330", "timestamp": f"2026-11-02T10:{n // 60 % 60:02d}:{n % 60:02d}Z", "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}}
            out.write((json.dumps(doc) + "\n").encode())

    with open(Path(directory) / "home" / ".claude" / "projects" / "-work-alpha" / f"{sid}.jsonl", "ab") as out:
        pad_to(out, 33 << 20)
        say(out, 0, 1050, "")
        pad_to(out, 65 << 20)
        say(out, 1050, 2100, "marzipan")


def test_a_word_said_only_far_back_in_a_long_record_is_found_by_the_piece_that_holds_it_and_one_that_no_one_saying_holds_is_not():
    with private_dir() as directory:
        host, _ = hist_host(directory)
        try:
            conn = Conn(host.socket)
            a, _other = a_world(directory)
            far = "7c1d2e3f-0000-4000-8000-0000000000e5"
            a_record_with_what_is_said_far_apart(directory, a, far)
            address = pin(conn, a)["address"]
            old = fresh(conn, address, "zeppelin")
            assert handles(old) == [f"claude:{far}"] and "zeppelin hangar is closed" in old["text"], "the head of the record is older than the newest 7 MiB of what was said in it, and the piece that holds it is read: " + old["text"]
            assert re.search(r"1 of them long records read in depth\)$", old["text"], re.M) and "left unread" not in old["text"], old["text"]
            kept = (Path(directory) / "hist_index" / "manifest").read_text()
            assert len(re.findall(r"^d [pP][0-9]+/3 ", kept, re.M)) == 3, "the record is in the table as three pieces of 32 MiB: " + kept
            new = find(conn, address, "marzipan", kind="chats")
            assert handles(new) == [f"claude:{far}"] and "marzipan" in new["text"], new["text"]
            both = find(conn, address, "zeppelin marzipan", kind="chats")
            assert handles(both) == [] and re.search(r"0 read, 0 could not be read, 5 ruled out by the index\)$", both["text"], re.M), "the two words are in pieces of their own and in no one saying: " + both["text"]
        finally:
            host.stop()


def test_a_search_reads_long_records_only_up_to_its_budget_and_says_how_many_it_left():
    with private_dir() as directory:
        host, _ = hist_host(directory, {"LICO_HIST_HUGE_BYTES": str(1 << 20)})  # a megabyte: not even one record of 65 MiB
        try:
            conn = Conn(host.socket)
            a, _other = a_world(directory)
            big = "7c1d2e3f-0000-4000-8000-0000000000e4"
            a_long_record(directory, a, big)
            address = pin(conn, a)["address"]
            left = fresh(conn, address, "flood")
            assert handles(left) == [], "the record was named by the index and the budget did not take it: " + left["text"]
            assert re.search(r"^chats: 0 of 0 that hold every word \(5 looked at, 0 read, 0 could not be read, 4 ruled out by the index, 1 long records left unread\)$", left["text"], re.M), left["text"]
            assert any("left unread" in why for why in left["cut"]) and "limits: " in left["text"], (left["cut"], left["text"])
        finally:
            host.stop()


def test_the_files_of_the_index_of_the_conversations_are_private_to_the_owner_and_hold_no_secret():
    with private_dir() as directory:
        host, _ = hist_host(directory)
        try:
            conn = Conn(host.socket)
            a, _other = a_world(directory)
            address = pin(conn, a)["address"]
            fresh(conn, address, "binder")
            kept = Path(directory) / "hist_index"
            assert kept.is_dir() and oct(kept.stat().st_mode & 0o777) == oct(0o700), kept
            names = sorted(p.name for p in kept.iterdir())
            assert "manifest" in names and any(n.endswith(".fm") for n in names) and not any(n.endswith(".tmp") for n in names), names
            for path in kept.iterdir():
                assert oct(path.stat().st_mode & 0o777) == oct(0o600), path
            for path in kept.iterdir():
                assert PRIVATE_NOTE.encode() not in path.read_bytes(), f"the value after a secret word is in no file of the index: {path}"
        finally:
            host.stop()
