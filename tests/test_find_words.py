"""M25-P28e: the word search of the whole machine, the host's part. `find.words` names the conversations of this machine whose title, folder or one saying holds every word of a query, a page at a time, for the
window's search panel and for `lico find`. It needs no Bot: the list is the Chats list, whatever folder a conversation was held in. Tried with the doubles of the programs through the real host, in a private HOME:
the conversations are synthetic Claude records put where Claude keeps them, so nothing of the real machine is read. Whether the panel is pleasant to use is the owner's hands-on check (G3)."""

import json

from lico_measure.p02 import ProtoConn as Conn, cli
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_bot_librarian import IN_ID, OUT_ID, PRIVATE_NOTE, SECRET_ID, record
from tests.test_continue import three_programs
from tests.test_pinned_bot import folders

GHOST_ID = "7c1d2e3f-0000-4000-8000-00000000ffff"


def words(conn, query, **more):
    request = {"op": "find.words", "query": query, **more}
    assert v1.validate_request("find.words", request) == [], request
    reply = conn.call(**request)
    if reply["ok"] == 1:
        assert v1.validate_response("find.words", reply) == [], reply
    return reply


def handles(reply):
    return [hit["handle"] for hit in reply["hits"]]


def a_world(directory):
    """Two folders whose names begin the same, and a conversation held in each (and one that says a secret)."""
    a, other = folders(directory, "alpha", "alphabet")
    record(directory, a, IN_ID, ("user", "where is the ferry timetable kept"), ("assistant", "In the blue binder, as the plan says."), ("user", "thanks"))
    record(directory, other, OUT_ID, ("user", "what does the ferry cost"), ("assistant", "Nine coins."))
    record(directory, a, SECRET_ID, ("user", f"my password: {PRIVATE_NOTE} and the ferry"), ("assistant", "I will not repeat it."))
    return a, other


def test_the_conversations_of_every_folder_are_found_by_a_word_of_the_title_of_a_saying_or_of_the_folder():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            a, other = a_world(directory)
            title = words(conn, "ferry")
            assert title["ok"] == 1 and set(handles(title)) == {f"claude:{IN_ID}", f"claude:{OUT_ID}"} and title["matched"] == 2, title
            assert title["words"] == ["ferry"] and title["next"] is None and isinstance(title["history"], dict), title
            by_id = {hit["handle"]: hit for hit in title["hits"]}
            assert by_id[f"claude:{IN_ID}"]["folder"] == str(a.resolve()) and by_id[f"claude:{OUT_ID}"]["folder"] == str(other.resolve()), "a hit says where it was held"
            assert all(hit["program"] == "claude" and hit["said"] is None for hit in title["hits"]), "the title held the word, so no saying is quoted"
            # a saying that is not the title
            said = words(conn, "binder")
            assert handles(said) == [f"claude:{IN_ID}"] and "binder" in said["hits"][0]["said"], said
            # a word of the folder only, and a word of the title with a word of the folder
            path = words(conn, "alphabet")
            assert handles(path) == [f"claude:{OUT_ID}"] and path["hits"][0]["said"] is None, path
            both = words(conn, "ferry alphabet")
            assert handles(both) == [f"claude:{OUT_ID}"], both
            assert set(handles(words(conn, "alpha"))) == {f"claude:{IN_ID}", f"claude:{OUT_ID}", f"claude:{SECRET_ID}"}, "a shorter word of the path is in both folders"
            # every word must be in one place; a word that is nowhere says so
            nothing = words(conn, "ferry lighthouse")
            assert nothing["ok"] == 1 and nothing["matched"] == 0 and nothing["hits"] == [] and "no evidence" in nothing["text"], nothing
            # a value after a secret word is neither searched nor shown
            secret = words(conn, PRIVATE_NOTE)
            assert secret["ok"] == 1 and secret["matched"] == 0 and PRIVATE_NOTE not in secret["text"].split("\n", 1)[1], secret
        finally:
            host.stop()


def test_a_page_starts_where_the_page_before_ended_and_what_is_not_a_search_is_refused():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            a_world(directory)
            first = words(conn, "ferry", limit=1)
            assert first["ok"] == 1 and len(first["hits"]) == 1 and first["matched"] == 2 and first["next"] == first["hits"][0]["handle"], first
            second = words(conn, "ferry", limit=1, after=first["next"])
            assert second["ok"] == 1 and len(second["hits"]) == 1 and second["matched"] == 1 and second["next"] is None, second
            assert {first["hits"][0]["handle"], second["hits"][0]["handle"]} == {f"claude:{IN_ID}", f"claude:{OUT_ID}"}, "every hit once, none twice"
            assert words(conn, "ferry", after=f"claude:{GHOST_ID}")["error"] == "record_not_found"
            wrong = [{"query": ""}, {"query": "   "}, {"query": " ".join(f"w{n}" for n in range(9))}, {"query": "x" * 65}, {"query": "ferry", "limit": 0}, {"query": "ferry", "limit": 31},
                     {"query": "ferry", "after": ""}, {"query": "ferry", "kind": "files"}, {"query": "ferry", "stray": 1}, {}]
            for fields in wrong:
                assert conn.call(op="find.words", **fields)["error"] == "bad_request", fields
        finally:
            host.stop()


def test_the_command_line_prints_the_text_and_ends_with_0_and_a_refusal_is_printed_and_ends_with_2():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            a_world(directory)
            printed = cli(host, "find", "binder")
            assert printed.returncode == 0 and f"claude:{IN_ID}" in printed.stdout and "binder" in printed.stdout and "chats: 1 of 1" in printed.stdout, (printed.stdout, printed.stderr)
            paged = cli(host, "find", "ferry", "--limit", "1")
            assert paged.returncode == 0 and "chats: 1 of 2" in paged.stdout, paged.stdout
            refused = cli(host, "find", "ferry", "--after", f"claude:{GHOST_ID}")
            assert refused.returncode == 2 and json.loads(refused.stdout)["error"] == "record_not_found", (refused.stdout, refused.stderr)
            for args in ([], ["--limit", "5"], ["ferry", "--limit"], ["ferry", "--limit", "x"], ["ferry", "--kind", "chats"]):
                assert cli(host, "find", *args).returncode != 0, args
        finally:
            host.stop()


def test_the_tool_bot_of_a_program_does_not_offer_the_search_of_the_whole_machine():
    from tests.test_pinned_bot import pin
    from tests.test_tool_connection import config_of, rpc

    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            a, _ = a_world(directory)
            made = pin(conn, a)
            as_bot = config_of(directory, made["session"])
            tool = [t for t in rpc(as_bot, "tools/list", {})[1]["result"]["tools"] if t["name"] == "bot"][0]
            assert "words" not in json.dumps(tool["inputSchema"]["properties"]["action"]), tool["inputSchema"]["properties"]["action"]
            for name, arguments in (("bot", {"action": "words", "query": "ferry"}), ("find.words", {"query": "ferry"}), ("words", {"query": "ferry"})):
                answer = rpc(as_bot, "tools/call", {"name": name, "arguments": arguments})[1]
                refused = "error" in answer or answer["result"]["isError"]
                assert refused, (name, answer)
        finally:
            host.stop()
