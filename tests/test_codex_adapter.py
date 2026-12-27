import contextlib
import json
import os
import random
import sys
import time
from pathlib import Path

import pytest

from lico_measure.p02 import ProtoConn as Conn, read_log, start
from lico_measure.p03 import _provider_messages
from lico_measure.providers import RECORDED_SCHEMA, message_errors
from lico_measure.rig import REPO, files_under, finished_lines, private_dir
from lico_protocol import v1
from tests.adapter_helpers import (
    CODEX_FIXTURE as FIXTURE,
    CODEX_SIM as SIM,
    agent_pid,
    codex_host,
    let_the_old_helper_write,
    new_session,
    sent,
    status_of,
    texts,
    usual_umask,
    wait_for,
)


def test_a_file_that_is_being_written_is_read_up_to_its_last_finished_line_even_when_it_ends_inside_a_character(tmp_path):
    """V5: the last two bytes are the first two of the three bytes of a Hangul syllable, as when a read comes between two writes of a long line."""
    path = tmp_path / "received.jsonl"
    path.write_bytes('{"a": "\ud55c"}\nsecond\n'.encode("utf-8") + "\ud55c".encode("utf-8")[:2])
    assert finished_lines(path) == ['{"a": "\ud55c"}', "second"]
    assert sent(path) == [{"a": "\ud55c"}]
    assert finished_lines(tmp_path / "none") == [] and sent(tmp_path / "none") == []


def test_a_folder_the_host_is_writing_into_is_read_file_by_file_and_a_file_that_is_gone_at_the_read_is_not_there_to_read(tmp_path, monkeypatch):
    """R5f: the host writes its registry through a temporary file and renames it, so a walk of its folder can list a file that is gone before it is read."""
    (tmp_path / "sub").mkdir()
    (tmp_path / "a").write_bytes(b"aaa")
    (tmp_path / "sub" / "b").write_bytes(b"bbb")
    assert sorted((path.name, data) for path, data in files_under(tmp_path)) == [("a", b"aaa"), ("b", b"bbb")]                          # the folders below are walked
    assert [(path.name, data) for path, data in files_under(tmp_path / "sub", tmp_path / "a", tmp_path / "none")] == [("b", b"bbb"), ("a", b"aaa")]      # each root in its order; a root that is a file is read itself; one that is not there has no files
    read = Path.read_bytes

    def read_after_the_file_is_gone(self):
        self.unlink()
        return read(self)
    monkeypatch.setattr(Path, "read_bytes", read_after_the_file_is_gone)
    with pytest.raises(FileNotFoundError):                                                    # the walk written out in the test would stop here
        [path.read_bytes() for path in tmp_path.rglob("*") if path.is_file()]
    (tmp_path / "a").write_bytes(b"aaa")
    (tmp_path / "sub" / "b").write_bytes(b"bbb")
    assert files_under(tmp_path) == []


def test_input_becomes_exactly_one_turn_and_an_ambiguous_one_is_never_resent():
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn, sid, generation = new_session(host)
            first = conn.call(op="input", session=sid, generation=generation, request_id="r-1", text="hello 한글 안녕")
            assert first["ok"] == 1 and first["duplicate"] is False
            wait_for(lambda: "echo: hello 한글 안녕" in texts(log, sid))
            turns = [m for m in sent(received) if m.get("method") == "turn/start"]
            assert len(turns) == 1, turns
            assert turns[0]["params"]["input"] == [{"type": "text", "text": "hello 한글 안녕", "text_elements": []}]
            assert conn.call(op="input.status", session=sid, request_id="r-1")["state"] in ("submitted", "observed")
            wait_for(lambda: conn.call(op="input.status", session=sid, request_id="r-1")["state"] == "observed")
            # replies lost and the same request sent again: still one turn each
            rng = random.Random(3)
            for k in range(30):
                probe = Conn(host.socket)
                probe.send(op="input", session=sid, generation=generation, request_id=f"x-{k}", text=f"t{k}")
                if rng.random() < 0.5:
                    probe.close()
                    again = Conn(host.socket)
                    assert again.call(op="input", session=sid, generation=generation, request_id=f"x-{k}", text=f"t{k}")["ok"] == 1
                    again.close()
                else:
                    probe.read()
                    probe.close()
            wait_for(lambda: all(f"echo: t{k}" in texts(log, sid) or f"steer: t{k}" in texts(log, sid) for k in range(30)))
            time.sleep(0.5)                                           # a late duplicate would show up now
            seen = texts(log, sid)
            # each input was applied by the provider exactly once: as a turn of its own, or as a steer of
            # the turn that was running (a steer the provider refused falls back to a turn, never both)
            for k in range(30):
                assert seen.count(f"echo: t{k}") + seen.count(f"steer: t{k}") == 1, k
            # an input while a turn is running steers that turn instead of starting another
            conn.call(op="input", session=sid, generation=generation, request_id="slow-1", text="slow:6")
            wait_for(lambda: "tick 0" in texts(log, sid))
            conn.call(op="input", session=sid, generation=generation, request_id="steer-1", text="mid-turn")
            wait_for(lambda: "steer: mid-turn" in texts(log, sid))
            messages = sent(received)
            mid = [m for m in messages if m.get("method") in ("turn/start", "turn/steer") and m["params"]["input"][0]["text"] == "mid-turn"]
            assert [m["method"] for m in mid] == ["turn/steer"] and mid[0]["params"]["expectedTurnId"].startswith("tu-")
            assert "echo: mid-turn" not in texts(log, sid)
        finally:
            host.stop()


def test_approval_round_trip_and_a_stale_or_forged_approval_is_refused():
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn, sid, generation = new_session(host, mode="default")
            watcher = Conn(host.socket)
            watcher.call(op="subscribe", session=sid, after=-1, snapshot=True)
            conn.call(op="input", session=sid, generation=generation, request_id="fx", text="fixture")

            def pending():
                entry = [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]
                return entry.get("approvals", [])

            first = wait_for(pending)
            assert first[0]["prompt"] == "run: ls -la"
            number = first[0]["approval_id"]
            # forged, stale and wrong-session answers send nothing to the provider
            assert conn.call(op="approval.answer", session=sid, generation=generation, approval_id=number + 50, answer="allow")["error"] == "unknown_approval"
            assert conn.call(op="approval.answer", session=sid, generation=generation + 1, approval_id=number, answer="allow")["error"] == "stale_generation"
            assert not [m for m in sent(received) if m.get("id") in (7, 11) and "result" in m]
            ok = conn.call(op="approval.answer", session=sid, generation=generation, approval_id=number, answer="allow")
            assert ok["ok"] == 1 and ok["state"] == "answered"
            # the same answer again is refused: it is never sent twice
            assert conn.call(op="approval.answer", session=sid, generation=generation, approval_id=number, answer="allow")["error"] == "unknown_approval"
            second = wait_for(lambda: [a for a in pending() if a["approval_id"] != number])
            assert second[0]["prompt"].startswith("change files")
            assert conn.call(op="approval.answer", session=sid, generation=generation, approval_id=second[0]["approval_id"], answer="deny")["ok"] == 1
            wait_for(lambda: "[turn completed]" in texts(log, sid))
            replies = [m for m in sent(received) if "result" in m or "error" in m]
            assert replies.count({"id": 7, "result": {"decision": "accept"}}) == 1
            assert replies.count({"id": 11, "result": {"decision": "decline"}}) == 1
            assert replies.count({"id": 9, "error": {"code": -32601, "message": "unsupported by this client"}}) == 1
            assert len([m for m in replies if m.get("id") in (7, 9, 11)]) == 3
            # the records are exactly what the reference mapping gives for the same recorded turn
            assert texts(log, sid) == [
                "[person]", ">> fixture", "[turn started]", "안녕하세요. 작업을 시작합니다.", "두 번째 줄 é 漢字 🙂", "hidden controls and tab done",
                "$ ls -la", "total 0", "file-한글.txt", "[exit 0]", "[error] network unavailable", "[turn completed]",
            ]
            # viewers were told about both approvals as events
            events = []
            watcher.sock.settimeout(0.5)
            try:
                while True:
                    events.append(watcher.read())
            except Exception:
                pass
            assert len([e for e in events if e.get("ev") == "approval"]) == 2
        finally:
            host.stop()


def test_provider_exit_is_disconnected_not_idle():
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn, sid, generation = new_session(host, mode="default")

            def pending():
                return [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0].get("approvals", [])

            conn.call(op="input", session=sid, generation=generation, request_id="fx", text="fixture")
            first_ids = []
            for _ in range(2):
                found = wait_for(pending)
                first_ids.append(found[0]["approval_id"])
                assert conn.call(op="approval.answer", session=sid, generation=generation, approval_id=found[0]["approval_id"], answer="allow")["ok"] == 1
            wait_for(lambda: conn.call(op="input.status", session=sid, request_id="fx")["state"] == "observed" and "[turn completed]" in texts(log, sid))
            conn.call(op="input", session=sid, generation=generation, request_id="boom", text="crash")

            def state():
                return [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]["state"]

            wait_for(lambda: state() == "disconnected")
            assert "[provider disconnected]" in texts(log, sid)
            assert conn.call(op="input", session=sid, generation=generation, request_id="after", text="x")["error"] == "session_disconnected"
            # the input that was in flight is neither resent nor forgotten
            assert conn.call(op="input.status", session=sid, request_id="boom")["state"] in ("submitted", "observed")
            resumed = conn.call(op="session.resume", session=sid, generation=generation)
            assert resumed["ok"] == 1 and resumed["generation"] == generation + 1
            assert state() == "running"
            # the old target is stale now; the new generation works
            assert conn.call(op="input", session=sid, generation=generation, request_id="old", text="x")["error"] == "stale_generation"
            assert conn.call(op="input", session=sid, generation=resumed["generation"], request_id="new", text="안녕")["ok"] == 1
            wait_for(lambda: "echo: 안녕" in texts(log, sid))
            # an approval id is never reused after a restart: the old number cannot approve a new request
            conn.call(op="input", session=sid, generation=resumed["generation"], request_id="fx2", text="fixture")
            again = wait_for(pending)
            assert again[0]["approval_id"] > max(first_ids), (first_ids, again)
            assert conn.call(op="approval.answer", session=sid, generation=resumed["generation"], approval_id=first_ids[0], answer="allow")["error"] == "unknown_approval"
            messages = sent(received)
            assert len([m for m in messages if m.get("method") == "turn/start" and m["params"]["input"][0]["text"] == "crash"]) == 1
            assert [m for m in messages if m.get("method") == "thread/resume"], "the thread was not resumed"
            assert "[provider reconnected]" in texts(log, sid)
        finally:
            host.stop()


# What a mode lets Codex do. A thread always starts and resumes `read-only`: a thread whose sandbox can write makes Codex trust the folder it was given and
# load that folder's own `.codex/config.toml` (MCP servers, notify, hooks, providers) as the owner's own settings (Codex 0.164.0). The turn-level override
# does not do that, so the mode lives in the turns.
TURN_RULES = {
    "auto": ("never", {"type": "dangerFullAccess"}),
    "default": ("untrusted", {"type": "readOnly"}),
}


def test_a_codex_thread_never_starts_or_resumes_with_a_writable_sandbox_and_every_turn_carries_the_policy_of_its_mode():
    schema = RECORDED_SCHEMA           # the schema of the pinned version: the installed Codex updates itself and is asked by the drift check, never by the commit gate
    for mode, (policy, sandbox) in TURN_RULES.items():
        with private_dir() as directory:
            host, log, received = codex_host(directory)
            try:
                conn = Conn(host.socket)
                made = conn.call(op="session.create", kind="codex", mode=mode)
                sid, generation = made["session"], made["generation"]
                for k in range(12):                                   # some of these steer a running turn, some start one, and a refused steer starts one
                    assert conn.call(op="input", session=sid, generation=generation, request_id=f"{mode}-{k}", text=f"t{k}")["ok"] == 1
                wait_for(lambda: all(f"echo: t{k}" in texts(log, sid) or f"steer: t{k}" in texts(log, sid) for k in range(12)))
                assert conn.call(op="session.close", session=sid, generation=generation)["ok"] == 1
                resumed = conn.call(op="session.resume", session=sid, generation=generation)
                assert resumed["ok"] == 1, resumed
                assert conn.call(op="input", session=sid, generation=resumed["generation"], request_id=f"{mode}-after", text="after")["ok"] == 1
                wait_for(lambda: "echo: after" in texts(log, sid))
                messages = sent(received)
                threads = [m for m in messages if m.get("method") in ("thread/start", "thread/resume")]
                turns = [m for m in messages if m.get("method") == "turn/start"]
                assert [m["method"] for m in threads] == ["thread/start", "thread/resume"], mode
                assert len(turns) >= 2, mode
                for m in threads:
                    assert (m["params"]["approvalPolicy"], m["params"]["sandbox"]) == (policy, "read-only"), (mode, m["method"], m["params"])
                for m in turns:
                    assert (m["params"]["approvalPolicy"], m["params"]["sandboxPolicy"]) == (policy, sandbox), (mode, m["params"])
                for m in threads + turns:                              # and the provider's own schema accepts what is sent
                    assert message_errors(schema, "ClientRequest.json", m["method"], m["params"]) == [], (m["method"], m["params"])
            finally:
                host.stop()


def _hwm_kb(pid):
    for line in open(f"/proc/{pid}/status"):
        if line.startswith("VmHWM:"):
            return int(line.split()[1])


def test_adapter_survives_malformed_oversize_and_hostile_provider_messages():
    canary = "CANARY-5c1e9f0a7b"
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn, sid, generation = new_session(host, mode="default")
            base = _hwm_kb(host.pid)

            def run(name, text, marker):
                assert conn.call(op="input", session=sid, generation=generation, request_id=name, text=text)["ok"] == 1
                wait_for(lambda: marker in texts(log, sid), timeout=60)

            run("bad", "bad", "still alive")                # not JSON, a message without fields, a 3 MB line
            run("endless", "endless", "endless survived")   # forty megabytes and no end of line
            run("hostile", "hostile", "hostile survived")
            run("canary", canary, "echo: " + canary)
            entry = [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]
            assert entry["state"] == "running"               # the host did not drop the provider session
            records = texts(log, sid)
            assert all(len(r.encode()) <= 4096 for r in records)
            assert not any(c < " " or c == "\x7f" or c in "\u2028\u2029" for r in records for c in r)
            # line breaks inside a command cannot forge status records: it stays one record, and no
            # record says the provider disconnected (the log keeps only the newest records)
            assert "$ echo [turn completed] [turn started][provider disconnected]" in records, [r for r in records if r.startswith("$")]
            assert "[provider disconnected]" not in records
            # approvals stay bounded, prompts are short and plain, a repeated request id is one approval
            approvals = entry.get("approvals", [])
            assert len(approvals) == 64 and all(len(a["prompt"]) <= 200 and not any(c < " " for c in a["prompt"]) for a in approvals)
            assert all(a["prompt"].endswith("…") for a in approvals), "a cut prompt says so"
            # an oversize request id is never echoed back to the provider
            assert not any(isinstance(m.get("id"), str) and len(m["id"]) > 64 for m in sent(received))
            replies = {m["id"]: m for m in sent(received) if "id" in m and "error" in m}
            assert all(replies[1000 + k]["error"]["code"] for k in range(64, 300)), "approvals beyond the bound are refused to the provider"
            assert not any(1000 + k in replies for k in range(64))
            assert replies[5000]["error"]["code"] == -32601
            # memory grew by a small constant, not with the 70 MB the provider sent
            assert _hwm_kb(host.pid) - base < 24 * 1024, (base, _hwm_kb(host.pid))
            # the canary reached the session log and the provider only: not argv, not stderr, not any other file
            for pid in [host.pid] + [int(p) for p in os.listdir("/proc") if p.isdigit() and _parent(int(p)) == host.pid]:
                assert canary.encode() not in open(f"/proc/{pid}/cmdline", "rb").read()
            holders = sorted(path.suffix for path, data in files_under(directory) if canary.encode() in data)
            assert holders == [".jsonl", ".seg"], holders      # the provider's own received log and the session log
        finally:
            host.stop()


def _parent(pid):
    try:
        return int(open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()[1])
    except (OSError, ValueError):
        return -1


def test_the_reader_of_a_closed_provider_cannot_tear_down_the_session_that_was_resumed_after_it():
    """F10: `linger:300:inject` leaves a helper outside the process group that holds the provider's output open until the test lets it go, so the closed
    provider's reader ends after the resume, as it does when a close is followed at once by a resume. The order is made by the test and not by a clock: the
    test waits for the old process to be reaped, which its reader does only after it has read the output to its end."""
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn, sid, generation = new_session(host)
            state = lambda: [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]["state"]
            assert conn.call(op="input", session=sid, generation=generation, request_id="l-1", text="linger:300:inject")["ok"] == 1
            wait_for(lambda: "echo: linger:300:inject" in texts(log, sid))
            old = agent_pid(conn, sid)
            assert conn.call(op="session.close", session=sid, generation=generation)["ok"] == 1
            resumed = conn.call(op="session.resume", session=sid, generation=generation)         # at once, no wait
            assert resumed["ok"] == 1, resumed
            let_the_old_helper_write(received, old)
            assert state() == "running", state()
            assert "[provider disconnected]" not in texts(log, sid)
            assert conn.call(op="input", session=sid, generation=resumed["generation"], request_id="l-2", text="after")["ok"] == 1
            wait_for(lambda: "echo: after" in texts(log, sid))
        finally:
            host.stop()


def test_a_helper_that_outlives_a_closed_provider_writes_nothing_into_the_closed_session():
    """V1: after `session.close` a forged command line and a forged approval request from the helper are read and ignored."""
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn, sid, generation = new_session(host)
            assert conn.call(op="input", session=sid, generation=generation, request_id="l-1", text="linger:300:inject")["ok"] == 1
            wait_for(lambda: "echo: linger:300:inject" in texts(log, sid))
            old = agent_pid(conn, sid)
            assert conn.call(op="session.close", session=sid, generation=generation)["ok"] == 1
            let_the_old_helper_write(received, old)
            assert not any("STALE-FORGED" in record for record in texts(log, sid)), texts(log, sid)
            entry = [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]
            assert entry["state"] == "disconnected" and not entry.get("approvals"), entry
        finally:
            host.stop()


def test_a_helper_that_outlives_a_provider_replaced_by_a_resume_cannot_write_into_the_new_session_and_the_new_agent_goes_on():
    """V1: the forged lines of the old provider's helper add no record, no approval and no sign of life to the session that was resumed at once after the
    close; the new agent's own turn, which is silent while the helper writes, still ends normally (the guard does not swallow what is live)."""
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn, sid, generation = new_session(host)
            entry = lambda: [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]
            assert conn.call(op="input", session=sid, generation=generation, request_id="l-1", text="linger:300:inject")["ok"] == 1
            wait_for(lambda: "echo: linger:300:inject" in texts(log, sid))
            old = agent_pid(conn, sid)
            assert conn.call(op="session.close", session=sid, generation=generation)["ok"] == 1
            resumed = conn.call(op="session.resume", session=sid, generation=generation)         # at once, no wait
            assert resumed["ok"] == 1, resumed
            assert conn.call(op="input", session=sid, generation=resumed["generation"], request_id="s-1", text="stall")["ok"] == 1
            wait_for(lambda: "stalling" in texts(log, sid))
            heard = entry()["last_event_at"]
            wait_for(lambda: int(time.time()) > heard)                           # the host counts seconds: a write that counted as a sign of life would move the number
            let_the_old_helper_write(received, old)
            assert not any("STALE-FORGED" in record for record in texts(log, sid)), texts(log, sid)
            assert not entry().get("approvals") and entry()["last_event_at"] == heard and entry()["activity"] == "working", entry()
            Path(f"{received}.end").touch()
            wait_for(lambda: "done thinking" in texts(log, sid))
            wait_for(lambda: entry()["activity"] == "idle")
        finally:
            host.stop()


def test_the_measurement_reads_the_providers_messages_up_to_the_last_finished_line_even_when_it_ends_inside_a_character(tmp_path):
    """N6: src/lico_measure/p03.py polls the file while the simulator is still writing it. A read that ends inside a line (or inside a character) must not
    reach json.loads."""
    path = tmp_path / "received.jsonl"
    path.write_bytes(b'{"id": 7, "result": {}}\n' + '{"id": 11, "result": {"text": "\ud55c"}}\n{"id": 12, "result": {"text": "\ud55c'.encode("utf-8")[:-1])
    assert _provider_messages(path) == [{"id": 7, "result": {}}, {"id": 11, "result": {"text": "\ud55c"}}]
    assert _provider_messages(tmp_path / "none") == []


def test_an_approval_request_the_reader_had_to_cut_is_refused_to_the_provider_and_never_put_to_a_person():
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn, sid, generation = new_session(host)
            conn.call(op="input", session=sid, generation=generation, request_id="bigask", text="bigask")
            wait_for(lambda: "bigask survived" in " ".join(texts(log, sid)))
            refusal = wait_for(lambda: [m for m in sent(received) if m.get("id") == 9100])[0]           # a line the host dropped whole left the provider waiting for ever
            assert refusal["error"]["code"] == -32000 and "approval_id" not in str(refusal)
            assert [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0].get("approvals", []) == []
        finally:
            host.stop()


def test_a_session_of_the_persons_own_home_is_given_the_three_names_of_the_desktop_session_and_one_bound_to_an_account_none_of_them():
    """M31-P01. The names are made up and nothing listens behind them: what is asked is what the program is given, read from its own process."""
    from tests.account_helpers import account, environ_of

    with private_dir() as directory:
        names = {"XDG_RUNTIME_DIR": str(Path(directory) / "run"), "DBUS_SESSION_BUS_ADDRESS": "unix:path=" + str(Path(directory) / "run" / "bus"),
                 "SSH_AUTH_SOCK": str(Path(directory) / "agent.sock")}
        extra = ["--codex", sys.executable, "--codex-arg", "-I", "--codex-arg", str(SIM), "--codex-arg", "--fixture", "--codex-arg", str(FIXTURE)]
        with usual_umask():
            host, _log = start(directory, extra=extra, sessions=0, producing=0, history=0, env_overrides=names)      # the host of this test alone has the three names
        try:
            conn = Conn(host.socket)
            own = conn.call(op="session.create", kind="codex")["session"]
            given = environ_of(host, conn, own)
            assert {name: given.get(name) for name in names} == names                           # with the host's values, unchanged
            assert given["LICO_SESSION"] == own                                                # and the id of its own session, a name of Lico's own (`M31-P04`)
            bound = conn.call(op="session.create", kind="codex", account=account(conn, "Work"))["session"]
            given = environ_of(host, conn, bound)
            assert not set(names) & set(given), sorted(set(names) & set(given))                 # the account's private home, and no part of the person's session
            assert given["LICO_SESSION"] == bound                                              # the id of its own session is told to the program of an account too
            assert str(Path(directory) / "accounts") in given["CODEX_HOME"]
        finally:
            host.stop()


def test_a_codex_turn_is_stopped_by_its_own_number_and_the_next_one_works():
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn, sid, generation = new_session(host)
            wait_for(lambda: conn.call(op="input", session=sid, generation=generation, request_id="a", text="hang").get("ok") == 1)
            wait_for(lambda: "at work" in texts(log, sid))
            assert conn.call(op="session.interrupt", session=sid, generation=generation).get("state") == "stopping"
            wait_for(lambda: "[turn interrupted]" in texts(log, sid))
            asked = [m for m in sent(received) if m.get("method") == "turn/interrupt"]
            assert len(asked) == 1 and set(asked[0]["params"]) == {"threadId", "turnId"} and status_of(conn, sid)["activity"] == "idle"
            assert conn.call(op="input", session=sid, generation=generation, request_id="b", text="after")["ok"] == 1
            wait_for(lambda: "echo: after" in texts(log, sid))
        finally:
            host.stop()


def test_a_shortening_waits_for_the_turn_and_words_wait_for_the_shortening():
    """M31-P07x: Codex ends a turn that runs for `thread/compact/start` and takes no words into the turn that shortens, so each waits for the other in the host."""
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        slow = Path(f"{received}.slow_compact")
        try:
            conn, sid, generation = new_session(host)
            say = lambda rid, text: conn.call(op="input", session=sid, generation=generation, request_id=rid, text=text)
            wait_for(lambda: say("a", "hang").get("ok") == 1)
            slow.touch()
            for rid in ("b", "c"):                                                          # asked for twice during one turn
                assert say(rid, "/compact")["ok"] == 1
            assert status_of(conn, sid)["compaction"] == "waits"
            wait_for(lambda: "at work" in texts(log, sid))
            conn.call(op="session.interrupt", session=sid, generation=generation)
            wait_for(lambda: status_of(conn, sid).get("compaction") == "runs")
            assert say("d", "the next thing")["ok"] == 1
            time.sleep(0.3)
            asked = [m["method"] for m in sent(received) if m.get("method", "").startswith(("turn/", "thread/compact"))]
            assert asked == ["turn/start", "turn/interrupt", "thread/compact/start"], "one shortening for both, and no words into it"
            slow.unlink()
            wait_for(lambda: "echo: the next thing" in texts(log, sid))
            wait_for(lambda: "compaction" not in status_of(conn, sid))
            assert [conn.call(op="input.status", session=sid, request_id=rid)["state"] for rid in "bcd"] == ["observed"] * 3
            assert not [line for line in texts(log, sid) if line.startswith("[input refused]")]
            # an idle session says at once that it is being made shorter, and a `/compact` right behind words waits for their turn
            slow.touch()
            assert say("e", "/compact")["ok"] == 1 and status_of(conn, sid)["compaction"] == "runs"
            slow.unlink()
            wait_for(lambda: "compaction" not in status_of(conn, sid))
            assert say("f", "slow:3")["ok"] == 1 and say("g", "/compact")["ok"] == 1
            wait_for(lambda: conn.call(op="input.status", session=sid, request_id="g")["state"] == "observed")
            wait_for(lambda: "tick 2" in texts(log, sid) and "compaction" not in status_of(conn, sid))
            assert texts(log, sid).count("[turn interrupted]") == 1, "only the turn the person stopped"
        finally:
            host.stop()


def test_the_end_of_a_command_that_codex_left_running_begins_its_next_turn_and_after_a_stop_it_does_not():
    """M31-P10: the program tells the end of such a command to its client alone, so an agent that waited for it asked again and again. The host counts it, says that the session waits, and tells the agent."""
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        end = Path(f"{received}.end")
        try:
            conn, sid, generation = new_session(host)
            say = lambda rid, text: conn.call(op="input", session=sid, generation=generation, request_id=rid, text=text)
            turns = lambda: ["".join(i.get("text", "") for i in m["params"]["input"]) for m in sent(received) if m.get("method") == "turn/start"]
            wait_for(lambda: say("a", "left").get("ok") == 1)
            row = wait_for(lambda: (r := status_of(conn, sid)).get("background") == 1 and r)
            assert (row["activity"], row["waiting"], len(turns())) == ("idle", True, 1), row
            end.touch()
            wait_for(lambda: len(turns()) == 2)
            head, _, told = turns()[1].partition("\n")
            assert head.startswith("[from lico | ") and head.endswith(" | background]"), head
            assert told == "The command you left running has ended: exit 3.\nCommand: make all\nIts output:\n    one\n    all made"
            wait_for(lambda: status_of(conn, sid)["activity"] == "idle")
            assert not {"background", "waiting"} & set(status_of(conn, sid))
            # the person stops the turn: what it left is counted until it ends, and its end wakes nobody
            end.unlink()
            assert say("b", "left:hang")["ok"] == 1
            wait_for(lambda: texts(log, sid).count("it runs") == 2)
            assert "waiting" not in status_of(conn, sid), "it works"
            conn.call(op="session.interrupt", session=sid, generation=generation)
            wait_for(lambda: status_of(conn, sid).get("background") == 1)
            end.touch()
            wait_for(lambda: "background" not in status_of(conn, sid))
            assert say("c", "after")["ok"] == 1
            wait_for(lambda: "echo: after" in texts(log, sid))
            assert len(turns()) == 4 and turns()[-1] == "after"
        finally:
            host.stop()


def test_a_goal_is_set_lifted_and_paused_by_the_person_and_its_turns_have_the_mode_of_the_session_from_the_first_one_after_an_opening():
    """M31-P13: `/goal` is a call of Codex's server and not a word to the agent, which cannot lift a goal that the usage limit stopped. A conversation is opened read-only, and a goal at work begins its first
    turn before any setting arrives: the host pauses it for the opening."""
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        end, stored = Path(f"{received}.goal_end"), Path(f"{received}.goal")
        try:
            conn, sid, generation = new_session(host)
            say = lambda rid, text: conn.call(op="input", session=sid, generation=generation, request_id=rid, text=text)
            goal = lambda: status_of(conn, sid).get("goal")
            turns = lambda: [line for line in texts(log, sid) if line.startswith("goal turn: ")]
            assert goal() is None and say("a", "/goal")["ok"] == 1
            wait_for(lambda: any(line.startswith("[goal] there is none") for line in texts(log, sid)))
            assert say("b", "/goal a better picture")["ok"] == 1
            wait_for(lambda: len(turns()) == 1)
            assert turns() == ["goal turn: dangerFullAccess medium: a better picture"] and goal() == {"state": "active", "objective": "a better picture"}
            assert v1.validate_response("status", conn.call(op="status")) == []
            end.write_text("usageLimited")                                      # the account reached its limit
            wait_for(lambda: (goal() or {}).get("state") == "usage" and status_of(conn, sid)["activity"] == "idle")
            assert any("the usage limit of the account was reached" in line for line in texts(log, sid))
            assert say("c", "/goal resume")["ok"] == 1
            wait_for(lambda: len(turns()) == 2 and goal()["state"] == "active")
            assert not [m for m in sent(received) if m.get("method") in ("turn/start", "turn/steer")], "none of the commands went to the agent"
            assert [conn.call(op="input.status", session=sid, request_id=rid)["state"] for rid in "abc"] == ["observed"] * 3
            # a stop by the person ends the work, not only the turn
            assert conn.call(op="session.interrupt", session=sid, generation=generation)["ok"] == 1
            wait_for(lambda: goal()["state"] == "paused" and status_of(conn, sid)["activity"] == "idle")
            assert say("d", "/goal resume")["ok"] == 1
            wait_for(lambda: len(turns()) == 3)
            # the conversation is closed while the goal is at work, and opened again
            assert conn.call(op="session.close", session=sid, generation=generation)["ok"] == 1
            assert json.loads(stored.read_text())["status"] == "active" and "goal" not in status_of(conn, sid)
            generation = conn.call(op="session.resume", session=sid, generation=generation)["generation"]
            wait_for(lambda: len(turns()) == 4)
            assert turns()[-1].startswith("goal turn: dangerFullAccess"), turns()
            asked = [m["method"] for m in sent(received) if m.get("method", "").startswith("thread/")]
            opening = asked[asked.index("thread/resume") - 2:]
            assert opening == ["thread/goal/get", "thread/goal/set", "thread/resume", "thread/settings/update", "thread/goal/set"], opening
            end.write_text("complete")
            wait_for(lambda: "[goal] reached: a better picture" in texts(log, sid) and goal() is None)
            assert say("e", "/goal resume")["ok"] == 1                          # a goal that was reached is not begun anew
            wait_for(lambda: sum(line.startswith("[goal] there is none") for line in texts(log, sid)) == 2)
            assert len(turns()) == 4 and conn.call(op="input.status", session=sid, request_id="e")["state"] == "observed"
            assert say("f", "after")["ok"] == 1
            wait_for(lambda: "echo: after" in texts(log, sid))
        finally:
            host.stop()


def test_the_persistent_mode_is_an_effort_that_stays_for_the_session_and_a_goal_with_it_goes_to_the_agent_as_written():
    """M31-P13: as the terminal of Codex does it (measured with 0.180.0)."""
    with private_dir() as directory:
        host, log, received = codex_host(directory, ["--persistent"])
        try:
            conn, sid, generation = new_session(host)
            say = lambda rid, text: conn.call(op="input", session=sid, generation=generation, request_id=rid, text=text)
            choices = lambda: conn.call(op="session.choices", session=sid)
            offered = wait_for(lambda: (c := choices()).get("commands") and any(x["insert"] == "/persistent" for x in c["commands"]) and c)
            assert {"/goal", "/persistent", "/compact"} <= {x["insert"] for x in offered["commands"]}
            assert say("a", "/persistence")["ok"] == 1                          # the model that runs does not have it: said, and nothing changes
            wait_for(lambda: any(line.startswith("[persistent] this model does not have") and "sim-long" in line for line in texts(log, sid)))
            assert conn.call(op="session.choose", session=sid, generation=generation, model="sim-long")["ok"] == 1
            assert say("b", "/persistence")["ok"] == 1
            wait_for(lambda: any(line.startswith("[persistent] on (sim-long persistent)") for line in texts(log, sid)))
            assert choices()["effort"] == "persistent"
            assert say("c", "/goal draw it well")["ok"] == 1
            wait_for(lambda: "echo: /goal draw it well" in texts(log, sid))
            turn = [m for m in sent(received) if m.get("method") == "turn/start"][-1]
            assert (turn["params"]["model"], turn["params"]["effort"]) == ("sim-long", "persistent")
            assert say("d", "/persistent off")["ok"] == 1
            wait_for(lambda: "[persistent] off (effort medium)" in texts(log, sid))
            assert choices()["effort"] == "medium"
        finally:
            host.stop()
