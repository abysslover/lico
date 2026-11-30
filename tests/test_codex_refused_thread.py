"""M25-P35: a conversation that Codex will not resume still opens, and a refusal is answered at once.

Codex answers `thread/resume` with an error for a conversation made with a model provider that is not configured here (330 of the 2,437 Codex records of the owner's machine). The host used to
ignore the error, wait its ten seconds and answer `busy`, and nothing opened. Now the creation from a card answers ok in about a second with a disconnected tab that shows what was said (seeded
before the program started) and the program's own words as a line of the record; a message sent in that tab (`session.resume`), a move of the tab to another account (`session.rebind`) and a new session that the program refuses are `busy` at once.
Tried with the double of the program (`--refuse-thread` answers as the real program does); the real program with a real record was tried by hand (the plan, step 6).
"""

import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, start
from lico_measure.rig import private_dir

from tests.account_helpers import account
from tests.test_accounts import status_of
from tests.test_chats_compressed_codex import PACKED, put, record
from tests.test_chats_pagination_and_resume import _records
from tests.test_codex_adapter import sent as codex_sent, usual_umask, wait_for
from tests.test_continue_records import zstd_frames
from tests.test_reconnect_window import codex_args

WORDS = "Codex would not continue this conversation"


def test_a_card_that_codex_refuses_opens_disconnected_with_what_was_said_and_the_words_and_every_other_refusal_is_busy_at_once():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        x_args, x_rec = codex_args(root)
        host, log = start(directory, extra=["--text", "--state-dir", str(root / "state"), *x_args, "--codex-arg", "--refuse-thread"], sessions=0, producing=0)
        try:
            conn = Conn(host.socket)
            acc = account(conn, "X", "codex")
            day = root / "state" / "accounts" / acc / "codex" / "sessions" / "2026" / "10" / "01"
            put(day, f"rollout-2026-10-01T10-00-00-{PACKED}.jsonl.zst", zstd_frames(record(PACKED, proj, "the old question", "the old answer"), 200), 1_760_000_100)

            begun = time.monotonic()
            made = conn.call(op="session.create", kind="codex", account=acc, cwd=str(proj), mode="auto", resume_id=PACKED)
            assert made["ok"] == 1 and time.monotonic() - begun < 5, (made, time.monotonic() - begun)    # not the ten seconds of the wait
            sid, generation = made["session"], made["generation"]
            assert status_of(conn, sid)["state"] == "disconnected"
            lines = wait_for(lambda: any(WORDS in line for line in _records(log, sid)) and _records(log, sid))
            assert any(">> the old question" in line for line in lines) and any("the old answer" in line for line in lines), lines
            assert any("gone-provider" in line and "no longer configured" in line for line in lines), "the words of the program are in the record"
            assert len([m for m in codex_sent(x_rec) if m.get("method") == "thread/resume"]) == 1

            begun = time.monotonic()
            again = conn.call(op="session.resume", session=sid, generation=generation)
            assert again["ok"] == 0 and again["error"] == "busy" and time.monotonic() - begun < 5, (again, time.monotonic() - begun)
            assert status_of(conn, sid)["state"] == "disconnected"
            assert len([ln for ln in _records(log, sid) if WORDS in ln]) == 2, "each refusal says its words"

            begun = time.monotonic()
            fresh = conn.call(op="session.create", kind="codex", account=acc, cwd=str(proj), mode="auto")
            assert fresh["ok"] == 0 and fresh["error"] == "busy" and time.monotonic() - begun < 5, (fresh, time.monotonic() - begun)

            other = account(conn, "Y", "codex")    # moving the disconnected tab to another account starts the program anew: its refusal is `busy` at once too
            begun = time.monotonic()
            moved = conn.call(op="session.rebind", session=sid, generation=generation, account=other)
            assert moved["ok"] == 0 and moved["error"] == "busy" and time.monotonic() - begun < 5, (moved, time.monotonic() - begun)
            assert status_of(conn, sid)["state"] == "disconnected"
        finally:
            host.stop()
