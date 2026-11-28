"""M25-P20: the survey of the programs' past records keeps their structure and never a word of them.

The tool (`lico_measure.record_survey`) is run on a private home that holds small invented records of the three programs, with words planted in every place a word could leak from (message
text, a key that is a path, a value that is not an enum word, a cell of a store, the line of a log, a conversation number); the output must hold the shapes, the versions and the counts and none of
the planted words.
"""

import json
import shutil
import sqlite3
import subprocess
from pathlib import Path

import pytest

from lico_measure import record_survey
from lico_measure.rig import private_dir

PLANTED = ["zebra_table_key_17", "zebra-secret-words", "alpha-project-name", "secret-user-file.txt", "conversation-number-0042", "a-sentence-that-is-not-an-enum-word with spaces"]


def lines(*docs):
    return "".join(json.dumps(doc) + "\n" for doc in docs)


def a_home(root: Path) -> Path:
    home = root / "home"
    claude = home / ".claude" / "projects" / "alpha-project-name"
    claude.mkdir(parents=True)
    (claude / "conversation-number-0042.jsonl").write_text(lines(
        {"type": "user", "version": "2.1.330", "timestamp": "2026-11-01T10:00:00Z", "cwd": "/work/alpha-project-name", "sessionId": "conversation-number-0042", "message": {"role": "user", "content": "zebra-secret-words"}},
        {"type": "assistant", "version": "2.1.330", "timestamp": "2026-11-01T10:00:05Z", "message": {"role": "assistant", "content": [{"type": "text", "text": "zebra-secret-words"}, {"type": "tool_use", "input": {"secret-user-file.txt": {"type": "a-sentence-that-is-not-an-enum-word with spaces"}}}]}},
        {"type": "attachment", "version": "not a version zebra-secret-words", "attachment": {"type": "hook_success"}},
    ) + "this line is not json zebra-secret-words\n")
    (claude / "second.jsonl").write_text(lines({"type": "user", "version": "2.1.296", "message": {"role": "user", "content": "x"}}, {"type": "assistant", "version": "2.1.332", "message": {"role": "assistant", "content": "y"}}, {"type": "mode", "table": {f"zebra_table_key_{i}": 1 for i in range(45)}}))
    codex = home / ".codex" / "sessions" / "2026" / "11" / "01"
    codex.mkdir(parents=True)
    (codex / "rollout-one.jsonl").write_text(lines(
        {"timestamp": "2026-11-01T10:00:00Z", "type": "session_meta", "payload": {"id": "conversation-number-0042", "cli_version": "0.167.0", "cwd": "/work/alpha-project-name", "originator": "codex-tui"}},
        {"timestamp": "2026-11-01T10:00:01Z", "type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "zebra-secret-words"}]}},
    ))
    if shutil.which("zstd"):
        packed = subprocess.run(["zstd", "-q", "-c"], input=lines({"type": "session_meta", "payload": {"cli_version": "0.159.0", "cwd": "/work/alpha-project-name"}}, {"type": "event_msg", "payload": {"type": "user_message", "message": "zebra-secret-words"}}).encode(), capture_output=True, check=True).stdout
        (codex / "rollout-two.jsonl.zst").write_bytes(packed)
    agy = home / ".gemini" / "antigravity-cli"
    (agy / "conversations").mkdir(parents=True)
    db = sqlite3.connect(agy / "conversations" / "conversation-number-0042.db")
    db.execute("create table steps (idx integer, step_type integer, status integer, has_subtrajectory numeric, metadata blob, error_details blob, permissions blob, task_details blob, render_info blob, step_payload blob, step_format integer)")
    db.execute("insert into steps (idx, step_type, step_payload, step_format) values (0, 14, ?, 0)", (b"zebra-secret-words",))
    db.execute("create table trajectory_meta (trajectory_id text, cascade_id text, trajectory_type integer, source integer)")
    db.execute("insert into trajectory_meta values ('conversation-number-0042', 'c', 4, 17)")
    db.execute("pragma user_version = 1")
    db.commit()
    db.close()
    logs = agy / "brain" / "conversation-number-0042" / ".system_generated" / "logs"
    logs.mkdir(parents=True)
    (logs / "00000001.jsonl").write_text(lines({"type": "USER_INPUT", "source": "USER_EXPLICIT", "status": "DONE", "content": "zebra-secret-words", "step_index": 0}) + "text that is not json zebra-secret-words\n")
    (agy / "history.jsonl").write_text(lines({"conversationId": "conversation-number-0042", "display": "zebra-secret-words", "timestamp": 1, "workspace": "/work/alpha-project-name"}))
    return home


def survey_of(home: Path) -> dict:
    return record_survey.survey(home, 10, 10)


def test_the_survey_holds_the_shapes_the_versions_and_the_counts():
    with private_dir() as directory:
        result = survey_of(a_home(Path(directory)))
    claude = result["claude"]["records"]
    assert claude["documents"] == 6 and claude["bad_lines"] == 1, claude["documents"]
    assert claude["versions"] == {"2.1.330": 2, "2.1.296": 1, "2.1.332": 1}, "a version that is not a version is not kept, the ones that are are counted by line"
    assert claude["paths"]["message.content"] == {"str": 3, "list": 1}
    assert claude["values"]["type"]["user"] == 2 and claude["values"]["type"]["assistant"] == 2 and claude["values"]["message.role"]["user"] == 2
    assert result["claude"]["files"]["jsonl"]["files"] == 2
    codex = result["codex"]["records"]
    assert codex["versions"] == {"0.167.0": 1} and codex["values"]["payload.type"]["message"] == 1
    agy = result["agy"]
    assert agy["stores"]["count"] == 1 and agy["stores"]["schemas"][0]["tables"]["steps"]["rows"] == 1 and agy["stores"]["schemas"][0]["user_version"] == 1
    assert agy["brain_logs"]["documents"] == 1 and agy["brain_logs"]["bad_lines"] == 1 and agy["brain_logs"]["values"]["type"] == {"USER_INPUT": 1}
    assert agy["history"]["paths"]["conversationId"] == {"str": 1}


@pytest.mark.skipif(shutil.which("zstd") is None, reason="needs the zstd program to make a compressed record")
def test_a_compressed_record_is_decoded_for_the_measure_and_counted_like_a_plain_one():
    with private_dir() as directory:
        result = survey_of(a_home(Path(directory)))
    packed = result["codex"]["compressed"]
    assert packed["decoded"] == 1 and packed["documents"] == 2 and packed["versions"] == {"0.159.0": 1}
    assert packed["values"]["payload.type"] == {"user_message": 1}


def test_no_planted_word_reaches_the_output_whatever_the_place_it_was_planted_in():
    with private_dir() as directory:
        home = a_home(Path(directory))
        text = json.dumps(survey_of(home)) + json.dumps(record_survey.survey_versions(home))
    for word in PLANTED + ["/work", "/" + "home", "not a version"]:
        assert word not in text, word
    assert "<key>" in text, "a key that is a path or a name is replaced, not kept"


def test_every_file_is_counted_by_its_versions_at_the_head_and_at_the_tail():
    with private_dir() as directory:
        home = a_home(Path(directory))
        long_tail = home / ".claude" / "projects" / "alpha-project-name" / "long.jsonl"
        body = lines({"type": "user", "version": "2.1.231"}) + lines(*[{"type": "attachment", "x": "y" * 100}] * 6000) + lines({"type": "assistant", "version": "2.1.332"})
        long_tail.write_text(body)
        counted = record_survey.survey_versions(home)
    claude = counted["claude"]
    assert claude["files"] == 3 and claude["files_by_version"][".jsonl"] == {"2.1.231": 1, "2.1.296": 1, "2.1.330": 1, "2.1.332": 2}
    assert claude["versions_in_one_file"] == {1: 1, 2: 2}
    assert counted["codex"]["files_by_version"][".jsonl"] == {"0.167.0": 1}


def test_the_command_writes_a_private_file_and_prints_no_text(capsys, monkeypatch):
    with private_dir() as directory:
        home = a_home(Path(directory))
        monkeypatch.setattr(Path, "home", classmethod(lambda cls: home))
        out = Path(directory) / "out" / "survey.json"
        assert record_survey.main(["--out", str(out), "--files", "5", "--lines", "5"]) == 0
        assert oct(out.stat().st_mode & 0o777) == "0o600" and json.loads(out.read_text())["claude"]["records"]["documents"] == 6
        shown = capsys.readouterr().out
    assert str(out) in shown and not any(word in shown for word in PLANTED)
