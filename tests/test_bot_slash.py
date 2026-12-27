"""M25-P28c-3: the listener of slash commands, the host's part. A text a person sends to a session whose first word is `/name` (`/compact`, `/clear`, `/new`, any command a program adds) is heard by the host after it
was sent, and every pinned Bot whose folder holds the session's folder is asked to bring its own note up to date (a notice of the host, `[from lico | HH:MM | note update]`): never about its own session, not more
than once in the spacing, only when its program is idle, and an ask that waits too long is dropped and gives the Bot's turn back. `bot.refresh` / `lico bot refresh` is the same ask by the person's own word. Tried
with the doubles of the programs through the real host, in a private HOME; the spacing and the patience are shortened by the two environment variables of the host that can only shorten them. What a real model
does with the ask is the owner's hands-on check (G3)."""

import itertools
import json
import re
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli, start
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_clipboard_read import make_png
from tests.adapter_helpers import usual_umask, wait_for
from tests.domain_helpers import lines, program_args
from tests.test_pin_session import new
from tests.test_picture_input import fill, slot
from tests.test_pinned_bot import entry, folders, pin

HEAD = re.compile(r">> \[from lico \| \d\d:\d\d \| note update\]")
BY_HAND = ">> The person asked you to bring your note up to date now (lico bot refresh)"
REQUESTS = itertools.count(1)


def slash_host(directory, spacing_ms, patience_ms):
    """A host with the doubles as its programs, and the spacing between two asks of a Bot and the patience of an ask shortened (the host's own are ten minutes and two)."""
    env = {"LICO_BOT_ASK_SPACING_MS": str(spacing_ms), "LICO_BOT_ASK_PATIENCE_MS": str(patience_ms)}
    with usual_umask():
        return start(directory, extra=program_args(directory), sessions=0, producing=0, history=0, retain=100000, env_overrides=env)


def says(conn, log, sid, text, **more):
    """The person sends `text` to the session, and the double has echoed exactly it (what reached the program is what was typed). `/compact` alone is not echoed: the double, as the program,
    shortens the conversation for exactly that text, and the host writes that it did (M31-P07v). `/clear` alone is answered with a new conversation and no words (M33-P24)."""
    mark = {"/compact": "[compacted] ", "/clear": "[session started] "}.get(text)
    done = (lambda: sum(line.startswith(mark) for line in lines(log, sid))) if mark else (lambda: lines(log, sid).count(f"echo: {text}"))
    before = done()
    reply = conn.call(op="input", session=sid, generation=entry(conn, sid)["generation"], request_id=f"slash-{next(REQUESTS)}", text=text, **more)
    assert reply["ok"] == 1 and reply["duplicate"] is False, reply
    wait_for(lambda: done() > before, timeout=20)


def asks(log, sid):
    """The note updates the session was sent: the line that follows each head `[from lico | HH:MM | note update]`. The host records a notice of its own after the line `[host notice]`: a text that
    only looks like one, or that came from a person, is none."""
    found = lines(log, sid)
    return [found[at + 1] for at, line in enumerate(found) if HEAD.fullmatch(line) and at > 0 and found[at - 1] == "[host notice]" and at + 1 < len(found)]


def refresh(conn, address):
    request = {"op": "bot.refresh", "bot": address}
    assert v1.validate_request("bot.refresh", request) == [], request
    reply = conn.call(**request)
    if reply["ok"] == 1:
        assert v1.validate_response("bot.refresh", reply) == [], reply
    return reply


def dropped(directory):
    """The lines the host wrote about the asks it dropped."""
    return [line for line in (Path(directory) / "host.err").read_text().splitlines() if "note update dropped" in line]


def test_a_command_in_a_folder_of_a_bot_asks_it_for_its_note_once_in_the_spacing_and_the_input_is_left_as_it_was():
    with private_dir() as directory:
        host, log = slash_host(directory, spacing_ms=3000, patience_ms=2000)
        try:
            conn = Conn(host.socket)
            a, b = folders(directory, "alpha", "beta")
            sub = a / "sub"
            sub.mkdir()
            made = pin(conn, a)
            bot = made["session"]
            inside, outside = new(conn, cwd=str(sub)), new(conn, cwd=str(b))

            # no command, a command in a session outside the folder, a command typed to the Bot's own session, a command that carries a picture: nobody is asked, and each text reaches its program as typed
            for text in ("hello there", "please run /compact now", "/etc/hosts", " /compact", "/Compact", "//compact", "/", "/compact.", "/a:b", "/컴팩트"):
                says(conn, log, inside, text)
            says(conn, log, outside, "/compact")
            says(conn, log, bot, "/compact")
            name, path = slot(conn)
            fill(path, make_png(8, 8)[0])
            says(conn, log, inside, "/clear", attachment=name)
            assert any(line.endswith("] /clear") and line.startswith(">> [picture ") for line in lines(log, inside)), "the picture went with the text"

            # the Bot's turn is untouched by all of that: the person's own ask is the first, and it says so
            first_at = time.monotonic()
            first = refresh(conn, made["address"])
            assert (first["asked"], first["wait"], first["bot"], first["address"]) == (True, 0, made["bot"], made["address"]), first
            got = wait_for(lambda: asks(log, bot), timeout=20)
            assert len(got) == 1 and got[0].startswith(BY_HAND), got

            # a second ask at once is told how long to wait, by the operation and by the command line
            again = refresh(conn, made["address"])
            assert again["asked"] is False and 1 <= again["wait"] <= 3 and again["bot"] == made["bot"], again
            printed = cli(host, "bot", "refresh", made["address"])
            said = json.loads(printed.stdout)
            assert printed.returncode == 0 and said["asked"] is False and 1 <= said["wait"] <= 3, (printed.stdout, printed.stderr)

            # after the spacing a command in a folder inside the Bot's folder asks it, with the words that name the command, the session, the program and the folder
            time.sleep(max(0.0, 3.2 - (time.monotonic() - first_at)))
            says(conn, log, inside, "/compact now")
            got = wait_for(lambda: len(asks(log, bot)) == 2 and asks(log, bot), timeout=20)
            for needed in (f">> The person ran /compact in session {inside} (claude, folder {sub}).", "action memory", "action remember", "do nothing else"):
                assert needed in got[1], (needed, got[1])
            assert any(re.fullmatch(r"echo: \[from lico \| \d\d:\d\d \| note update\]", line) for line in lines(log, bot)), "the program got the ask as a notice of the host"

            # a second command at once makes no second ask (a beat of the host is enough to have sent it) and the Bot is told to wait
            says(conn, log, inside, "/clear")
            time.sleep(1.2)
            assert len(asks(log, bot)) == 2, asks(log, bot)
            late = refresh(conn, made["address"])
            assert late["asked"] is False and 1 <= late["wait"] <= 3, late
            assert dropped(directory) == []
        finally:
            host.stop()


def test_every_bot_whose_folder_holds_the_session_is_asked_and_a_bot_the_person_closed_or_a_bad_address_is_told():
    with private_dir() as directory:
        host, log = slash_host(directory, spacing_ms=60000, patience_ms=5000)
        try:
            conn = Conn(host.socket)
            a, c, d = folders(directory, "alpha", "gamma", "delta")
            sub = a / "sub"
            deep = sub / "deep"
            deep.mkdir(parents=True)
            outer, inner, apart, closed = pin(conn, a), pin(conn, sub), pin(conn, c), pin(conn, d)
            in_deep = new(conn, cwd=str(deep))

            # one command, two Bots: the one of the folder and the one of the folder inside it, each once; the others are not asked
            says(conn, log, in_deep, "/compact now")
            both = wait_for(lambda: asks(log, outer["session"]) and asks(log, inner["session"]) and (asks(log, outer["session"]), asks(log, inner["session"])), timeout=20)
            for found in both:
                assert len(found) == 1 and f">> The person ran /compact in session {in_deep} (claude, folder {deep})." in found[0], found
            assert [refresh(conn, x["address"])["asked"] for x in (outer, inner)] == [False, False], "both turns were taken by the one command"

            # a command typed into the Bot's own session asks nobody, not even that Bot: its turn is free for the person's own ask
            says(conn, log, apart["session"], "/compact")
            assert refresh(conn, apart["address"])["asked"] is True
            wait_for(lambda: len(asks(log, apart["session"])) == 1, timeout=20)
            assert asks(log, apart["session"])[0].startswith(BY_HAND)

            # a Bot the person closed has no program to ask: the person's own ask is refused, and a command in its folder asks nobody
            says(conn, log, closed["session"], "hello")
            assert conn.call(op="session.close", session=closed["session"], generation=entry(conn, closed["session"])["generation"])["ok"] == 1
            assert [x["paused"] for x in conn.call(op="bot.list")["bots"] if x["bot"] == closed["bot"]] == [True]
            assert refresh(conn, closed["address"])["error"] == "session_disconnected"
            says(conn, log, new(conn, cwd=str(d)), "/compact")

            # a bad address has its own word: the address of no Bot, and what is no address
            assert refresh(conn, "lico://bot/000000000000")["error"] == "unknown_bot"
            for bad in ("nonsense", "lico://bot/ABCDEF123456", "lico://bot/00000000000", "lico://bot/000000000000/memory/x", ""):
                assert conn.call(op="bot.refresh", bot=bad)["error"] == "bad_request", bad
            for request in ({"op": "bot.refresh"}, {"op": "bot.refresh", "bot": 5}, {"op": "bot.refresh", "bot": "lico://bot/000000000000", "more": 1}):
                assert v1.validate_request("bot.refresh", request) != [], request
            assert conn.call(op="bot.refresh")["error"] == "bad_request"

            # nothing else was sent: the Bots that were not asked have no note update, and no ask was dropped
            time.sleep(1.2)
            assert [len(asks(log, x["session"])) for x in (outer, inner, apart, closed)] == [1, 1, 1, 0]
            assert dropped(directory) == []
        finally:
            host.stop()


def test_an_ask_waits_for_a_busy_bot_and_is_dropped_when_it_is_not_idle_in_time_and_the_turn_is_given_back():
    with private_dir() as directory:
        host, log = slash_host(directory, spacing_ms=60000, patience_ms=2200)
        try:
            conn = Conn(host.socket)
            p, q = folders(directory, "papa", "quebec")
            short, held = pin(conn, p), pin(conn, q)
            in_p, in_q = new(conn, cwd=str(p)), new(conn, cwd=str(q))
            for bot, text in ((short, "quiet:15"), (held, "stall")):  # one program thinks for a second and a half, the other until the test lets it end
                reply = conn.call(op="input", session=bot["session"], generation=entry(conn, bot["session"])["generation"], request_id=f"turn-{next(REQUESTS)}", text=text)
                assert reply["ok"] == 1, reply
            wait_for(lambda: entry(conn, held["session"]).get("activity") == "working", timeout=20)
            says(conn, log, in_p, "/compact")
            says(conn, log, in_q, "/compact")

            # the one that thinks for a second and a half is asked when its turn is over (within the patience): the ask follows the end of the turn in its record
            got = wait_for(lambda: asks(log, short["session"]), timeout=20)
            found = lines(log, short["session"])
            assert len(got) == 1 and f"The person ran /compact in session {in_p}" in got[0], got
            assert found.index("[turn completed]") < [at for at, line in enumerate(found) if HEAD.fullmatch(line)][0], "after the turn it was busy with"

            # the one that is held is not idle within the patience: the ask is dropped (and said so), it is not sent when the program is idle later, and the Bot's turn is free again
            wait_for(lambda: len(dropped(directory)) == 1, timeout=20)
            assert dropped(directory)[0].endswith(f"bot={held['bot']} cause=the program was not idle in time"), dropped(directory)
            Path(directory, "claude_received.txt.end").write_text("")
            wait_for(lambda: entry(conn, held["session"]).get("activity") == "idle", timeout=20)
            time.sleep(1.2)
            assert asks(log, held["session"]) == [], "a dropped ask is never sent later"
            assert refresh(conn, held["address"])["asked"] is True, "the turn was given back, so the person's own ask is made now"
            wait_for(lambda: len(asks(log, held["session"])) == 1, timeout=20)
            assert asks(log, held["session"])[0].startswith(BY_HAND)
            assert refresh(conn, short["address"])["asked"] is False, "the Bot that was asked keeps its turn for the spacing"
            assert len(dropped(directory)) == 1
        finally:
            host.stop()
