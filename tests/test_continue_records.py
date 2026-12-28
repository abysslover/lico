"""M25-P20: a conversation that began outside Lico goes on in a new session of another program, from the program's own files (`session.continue` with `conversation`), tried with the doubles.

The test host has a private HOME, so the records of the three programs are put where each program keeps them (`.claude/projects`, `.codex/sessions`, `.gemini/antigravity-cli/conversations`) and
nothing of the real machine is read. The adapters read them (`records/`), `session.continue` makes the same file as for a session of Lico (with a header that says the conversation was
held outside Lico), and the doubles open it and begin their first answer with the code inside, which is the verdict the host writes. Whether a real program uses the file well is the owner's
hands-on check (gate G3).
"""

import json
import os
import shutil
from pathlib import Path

from lico_measure.p02 import cli
from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import REPO, private_dir

from tests.domain_helpers import lines, provider_of, three_programs, verdict
from tests.http_helpers import _http

CLAUDE_ID = "4e1b7d2a-0000-4000-8000-00000000c1a0"
CODEX_ID = "5f2c8e3b-0000-4000-8000-00000000c0de"
AGY_ID = "6a3d9f4c-0000-4000-8000-0000000000a9"
MEASURED = REPO / "components" / "agy-store" / "fixtures" / "measured.db"


def jsonl(*docs):
    return "".join(json.dumps(doc) + "\n" for doc in docs).encode()


def write(path: Path, data: bytes):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    path.chmod(0o600)


def claude_record(folder, version="2.1.330", said="fix the old build"):
    return jsonl(
        {"type": "user", "version": version, "timestamp": "2026-11-01T10:00:00Z", "cwd": str(folder), "sessionId": CLAUDE_ID, "message": {"role": "user", "content": said}},
        {"type": "assistant", "version": version, "timestamp": "2026-11-01T10:00:05Z", "message": {"role": "assistant", "content": [{"type": "text", "text": "I looked at the old build."}]}},
        {"type": "ai-title", "aiTitle": "Old build talk"},
    )


def codex_record(folder, version="0.167.0"):
    return jsonl(
        {"timestamp": "2026-11-01T10:00:00Z", "type": "session_meta", "payload": {"id": CODEX_ID, "cli_version": version, "cwd": str(folder), "originator": "codex-tui"}},
        {"timestamp": "2026-11-01T10:00:01Z", "type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "fix the old build"}]}},
        {"timestamp": "2026-11-01T10:00:09Z", "type": "response_item", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "I looked at the old build."}]}},
    )


PACKED_ID = "8b5e1a6d-0000-4000-8000-00000000pack"
NEEDS_DICTIONARY = bytes([0x28, 0xB5, 0x2F, 0xFD, 0x21, 0x07, 0x00, 0x01, 0x00, 0x00])  # a frame whose header names a dictionary (id 7)


def zstd_frames(data, cut):
    """The data as zstd frames of raw blocks (what the format allows, no encoder needed), each frame `cut` bytes of data, with a skippable frame between two of them."""
    out = b""
    for start in range(0, len(data), cut):
        part = data[start:start + cut]
        out += bytes([0x28, 0xB5, 0x2F, 0xFD, 0xA0]) + len(part).to_bytes(4, "little") + ((len(part) << 3) | 1).to_bytes(3, "little") + part
        if start == 0:
            out += bytes([0x50, 0x2A, 0x4D, 0x18]) + (5).to_bytes(4, "little") + b"extra"
    return out


def put_records(directory, folder):
    """The three programs' own records, as each leaves them in the private home of the test host."""
    home = Path(directory) / "home"
    write(home / ".claude" / "projects" / "-work-old" / f"{CLAUDE_ID}.jsonl", claude_record(folder, version="2.1.358"))
    write(home / ".claude" / "projects" / "-work-old" / "aaaa-version.jsonl", claude_record(folder, version="3.0.0"))
    write(home / ".claude" / "projects" / "-work-old" / "aaaa-silent.jsonl", jsonl({"type": "ai-title", "aiTitle": "nothing said"}))
    write(home / ".codex" / "sessions" / "2026" / "11" / "01" / f"rollout-2026-11-01T10-00-00-{CODEX_ID}.jsonl", codex_record(folder))
    write(home / ".codex" / "sessions" / "2026" / "11" / "01" / "rollout-2026-11-01T10-00-00-7a4e0a5d-0000-4000-8000-00000000zst0.jsonl.zst", NEEDS_DICTIONARY)
    packed = codex_record(folder).replace(CODEX_ID.encode(), PACKED_ID.encode())
    write(home / ".codex" / "sessions" / "2026" / "09" / "01" / f"rollout-2026-09-01T10-00-00-{PACKED_ID}.jsonl.zst", zstd_frames(packed, 200))
    store = home / ".gemini" / "antigravity-cli" / "conversations" / f"{AGY_ID}.db"
    store.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(MEASURED, store)
    store.chmod(0o600)


CONVERSATIONS = {"claude": CLAUDE_ID, "codex": CODEX_ID, "agy": AGY_ID}
NAMES = {"claude": "Old build talk", "codex": "fix the old build", "agy": "first question"}
SAID = {"claude": "I looked at the old build.", "codex": "I looked at the old build.", "agy": "second answer"}


def test_each_program_s_own_conversation_goes_on_in_each_other_program_with_the_name_the_folder_the_file_and_a_yes():
    with private_dir() as directory:
        folder = (Path(directory) / "work").resolve()
        folder.mkdir()
        put_records(directory, folder)
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            for source, number in CONVERSATIONS.items():
                for target in [k for k in CONVERSATIONS if k != source]:
                    reply = conn.call(op="session.continue", conversation={"program": source, "id": number}, kind=target)
                    assert reply["ok"] == 1, (source, target, reply)
                    new = reply["session"]
                    assert reply["outside"] is True and reply["from"] == number and reply["kind"] == target and reply["pending"] is True and reply["again"] is False, reply
                    assert reply["records"] >= 2 and reply["left_out"] == 0, reply
                    path = Path(reply["path"])
                    assert path.is_file() and oct(path.stat().st_mode & 0o777) == "0o600" and str(path).startswith(str(Path(directory))), path
                    text = path.read_text()
                    assert text.startswith("# Conversation record, read by Lico from the program's own files\n"), text[:300]
                    assert f"conversation: \"{NAMES[source]}\" (id {number[:7]}" in text or NAMES[source] in text, text[:400]
                    assert ">> " + ("first question" if source == "agy" else "fix the old build") in text and SAID[source] in text, text
                    code = [l[6:] for l in text.splitlines() if l.startswith("code: ")][0]
                    assert len(code) == 8
                    assert verdict(log, new) == ["[continued yes]"], (source, target, lines(log, new))
                    record = lines(log, new)
                    assert any(l.startswith(">> This is a continuation of the conversation") and "held outside Lico" in l for l in record) and not any(code in l for l in record if l.startswith(">>")), record
                    assert any(l.startswith(code + " read ") for l in record), "the double's first answer begins with the code that was inside the file"
                    listed = provider_of(conn, new)
                    assert (listed["provider"], listed.get("name")) == (target, NAMES[source]), listed
                    if source != "agy":
                        assert listed.get("cwd") == str(folder), listed
        finally:
            host.stop()


def test_a_codex_record_that_codex_compressed_goes_on_in_another_program_like_a_plain_one_whole_across_its_frames():
    with private_dir() as directory:
        folder = (Path(directory) / "work").resolve()
        folder.mkdir()
        put_records(directory, folder)
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            reply = conn.call(op="session.continue", conversation={"program": "codex", "id": PACKED_ID}, kind="claude")
            assert reply["ok"] == 1 and reply["outside"] is True and reply["records"] >= 2 and reply["left_out"] == 0, reply
            text = Path(reply["path"]).read_text()
            assert ">> fix the old build" in text and "I looked at the old build." in text, text
            assert verdict(log, reply["session"]) == ["[continued yes]"], lines(log, reply["session"])
        finally:
            host.stop()


REAL_ID = "0f3a9c52-1111-4222-8333-444455556666"
REAL_FIXTURE = REPO / "components" / "zstd" / "fixtures" / "codex_400.zst"  # made by the real zstd program (level 3, with the checksum), 800 sayings


def test_a_codex_record_made_by_the_real_zstd_program_goes_on_in_another_program_from_its_first_saying_to_its_last():
    with private_dir() as directory:
        folder = (Path(directory) / "work").resolve()
        folder.mkdir()
        put_records(directory, folder)
        home = Path(directory) / "home"
        write(home / ".codex" / "sessions" / "2026" / "11" / "01" / f"rollout-2026-11-01T10-00-00-{REAL_ID}.jsonl.zst", REAL_FIXTURE.read_bytes())
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            reply = conn.call(op="session.continue", conversation={"program": "codex", "id": REAL_ID}, kind="claude")
            assert reply["ok"] == 1 and reply["outside"] is True and reply["left_out"] == 0, reply
            text = Path(reply["path"]).read_text()
            assert ">> question number 0 about the old build" in text and "answer number 399 about the old build" in text, text[:400]
            assert text.count(">> question number ") == 400, text.count(">> question number ")
            assert verdict(log, reply["session"]) == ["[continued yes]"], lines(log, reply["session"])
        finally:
            host.stop()


def test_a_conversation_that_cannot_be_read_is_refused_by_name_over_the_socket_the_http_door_and_the_command_line_and_no_session_is_made():
    with private_dir() as directory:
        folder = (Path(directory) / "work").resolve()
        folder.mkdir()
        put_records(directory, folder)
        token_file = os.path.join(directory, "http.token")
        host, log = three_programs(directory, extra=["--http-port", "auto", "--http-token-file", token_file])
        try:
            conn = Conn(host.socket)
            token = Path(token_file).read_text().strip()
            asked = [
                ({"conversation": {"program": "claude", "id": "aaaa-9"}, "kind": "codex"}, "record_not_found"),
                ({"conversation": {"program": "claude", "id": "aaaa-version"}, "kind": "codex"}, "unknown_record_version"),
                ({"conversation": {"program": "claude", "id": "aaaa-silent"}, "kind": "codex"}, "no_conversation_yet"),
                ({"conversation": {"program": "codex", "id": "7a4e0a5d-0000-4000-8000-00000000zst0"}, "kind": "claude"}, "record_compressed"),
                ({"conversation": {"program": "claude", "id": CLAUDE_ID}, "kind": "claude"}, "bad_request"),       # its own program
                ({"conversation": {"program": "claude", "id": CLAUDE_ID, "account": "anobody"}, "kind": "codex"}, "unknown_account"),
                ({"conversation": {"program": "claude", "id": "../x"}, "kind": "codex"}, "bad_request"),
                ({"conversation": {"program": "claude", "id": CLAUDE_ID, "folder": "work"}, "kind": "codex"}, "bad_request"),
                ({"conversation": {"program": "claude", "id": CLAUDE_ID}, "session": "s0000000000000000", "kind": "codex"}, "bad_request"),
                ({"conversation": {"program": "claude", "id": CLAUDE_ID}, "kind": "codex", "again": "s0000000000000000"}, "bad_request"),
                ({"kind": "codex"}, "bad_request"),
            ]
            for request, error in asked:
                over_socket = conn.call(op="session.continue", **request)
                assert over_socket.get("error") == error, (request, over_socket)
                status, over_http = _http(host.http_port, "POST", "/v1", token, {"op": "session.continue", **request})
                assert over_http is not None and over_http.get("error") == error, (request, status, over_http)
            assert conn.call(op="session.list")["sessions"] == [], "a refused request made no session"
            by_cli = cli(host, "session", "continue", "--conversation", "claude:aaaa-version", "codex")
            assert by_cli.returncode == 2 and "unknown_record_version" in by_cli.stdout, (by_cli.returncode, by_cli.stdout, by_cli.stderr)
            for usage in (["--conversation"], ["--conversation", "claude:x"], ["--conversation", "claude", "codex"], ["--conversation", "claude:x", "codex", "--again", "s1"]):
                assert cli(host, "session", "continue", *usage).returncode == 1, usage
            status, over_http = _http(host.http_port, "POST", "/v1", token, {"op": "session.continue", "conversation": {"program": "codex", "id": CODEX_ID}, "kind": "agy"})
            assert status == 200 and over_http["ok"] == 1 and over_http["outside"] is True and over_http["from"] == CODEX_ID and over_http["kind"] == "agy", (status, over_http)
            made = json.loads(cli(host, "session", "continue", "--conversation", f"claude:{CLAUDE_ID}", "agy", "--name", "Chosen name").stdout)
            assert made["ok"] == 1 and made["outside"] is True and made["kind"] == "agy", made
            assert provider_of(conn, made["session"]).get("name") == "Chosen name", "the name the person gave is the one the new session takes"
        finally:
            host.stop()
