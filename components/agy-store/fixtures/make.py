"""Makes the fixtures of `components/agy-store/src/tests.rs`: `paged.db` (small pages, so that the table is a tree of several levels and some steps overflow) and `paged.json` (what was
said in it, oldest first, which the test holds the reader to), `walled.db` with `walled.db-wal` (the same conversation as a program that is writing it leaves it: the last 14 steps are only in the
write-ahead log, which makes the bytes differ at every run), `running.db` (a conversation whose last answer the program is still writing: status 1), and `other.db` (a store of another shape, which is refused). Run it from the repository root: `python components/agy-store/fixtures/make.py`.
It is deterministic: the same files every time (no clock, no random)."""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "..", "..", "tests"))
import agy_store_db as s  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    rows, said = [], []
    idx, now = 0, 1_764_000_000
    for turn in range(40):
        for _ in range(3 + turn % 4):  # the steps of tools between the words
            rows.append((idx, s.TOOL, s.payload(s.TOOL, now, tool_text=f"TOOL-{idx} " + "t" * (turn * 37 % 900))))
            idx += 1
            now += 2
        ask = f"질문 {turn}: 이 파일을 읽고 요약해 주세요.\n두 번째 줄 {turn}" + (" 길게" * (turn * 53 % 300) if turn % 5 == 0 else "")
        rows.append((idx, s.USER, s.payload(s.USER, now, text=ask)))
        said.append({"idx": idx, "user": True, "at": now, "text": ask})
        idx += 1
        now += 5
        for part in range(1 + turn % 3):
            plain = f"answer {turn}.{part} " + "word " * (turn * 61 % 700)
            if part == 1:  # the program renders its answer: that is what the person read, the plain text is the other field
                shown = f"rendered {turn}.{part} " + "shown " * (turn * 7 % 300)
                rows.append((idx, s.AGENT, s.payload(s.AGENT, now, text=plain, rendered=shown, thinking="THINKING never said")))
                said.append({"idx": idx, "user": False, "at": now, "text": shown})
            else:
                rows.append((idx, s.AGENT, s.payload(s.AGENT, now, text=plain, thinking="THINKING never said")))
                said.append({"idx": idx, "user": False, "at": now, "text": plain})
            idx += 1
            now += 9
    # a step with no time, and an answer with nothing to say (no text): the first is said with time 0, the second is not said
    rows.append((idx, s.AGENT, s.payload(s.AGENT, None, text="no time here")))
    said.append({"idx": idx, "user": False, "at": 0, "text": "no time here"})
    idx += 1
    rows.append((idx, s.AGENT, s.payload(s.AGENT, now, text="", thinking="only thinking")))
    idx += 1
    s.make_store(os.path.join(HERE, "paged.db"), rows, page_size=512)
    # the same conversation as a program writes it: all but the last 14 steps folded into the file, each of the last 14 a transaction of its own in the write-ahead log (the log's salts are
    # random: this file differs at every run, what was said in it does not)
    s.make_walled(os.path.join(HERE, "walled.db"), rows[:-14], rows[-14:], page_size=512)
    with open(os.path.join(HERE, "paged.json"), "w", encoding="utf-8") as f:
        json.dump({"steps": len(rows), "said": said}, f, ensure_ascii=False, indent=0)
        f.write("\n")
    # a conversation that is being driven: the last answer is being written (status 1), and what comes after it is not said yet
    running = [
        (0, s.TOOL, s.payload(s.TOOL, 1_764_100_000, tool_text="TOOL-0")),
        (1, s.USER, s.payload(s.USER, 1_764_100_005, text="first question")),
        (2, s.AGENT, s.payload(s.AGENT, 1_764_100_010, text="first answer")),
        (3, s.USER, s.payload(s.USER, 1_764_100_020, text="second question")),
        (4, s.AGENT, s.payload(s.AGENT, 1_764_100_025, text="second answer, half of it"), 1),
        (5, s.TOOL, s.payload(s.TOOL, 1_764_100_026, tool_text="TOOL-5"), 1),
    ]
    s.make_store(os.path.join(HERE, "running.db"), running, page_size=512)
    import sqlite3

    other = os.path.join(HERE, "other.db")
    if os.path.exists(other):
        os.remove(other)
    db = sqlite3.connect(other)
    db.execute("CREATE TABLE steps (idx integer PRIMARY KEY, body blob)")
    db.execute("INSERT INTO steps VALUES (1, x'00')")
    db.commit()
    db.close()



def measured():
    """The stores of the records adapter (`M25-P20`): `measured.db` is in the layout that was measured on the real stores (`user_version` 1 and the table text of `agy`); `layout.db` has
    the same header and another text of the table; `format.db` is the measured one with a saying of step format 1."""
    rows = [
        (0, s.TOOL, s.payload(s.TOOL, 1_764_200_000, tool_text="TOOL-0 never said")),
        (1, s.USER, s.payload(s.USER, 1_764_200_005, text="first question")),
        (2, s.AGENT, s.payload(s.AGENT, 1_764_200_010, text="first answer", thinking="THINKING never said")),
        (3, s.USER, s.payload(s.USER, 1_764_200_030, text="second question\nin two lines")),
        (4, s.AGENT, s.payload(s.AGENT, 1_764_200_055, text="second answer")),
        (5, s.TOOL, s.payload(s.TOOL, 1_764_200_056, tool_text="TOOL-5 never said")),
        (6, s.AGENT, s.payload(s.AGENT, None, text="an answer with no time")),
    ]
    s.make_store(os.path.join(HERE, "measured.db"), rows, user_version=1)
    s.make_store(os.path.join(HERE, "format.db"), rows, user_version=1)
    import sqlite3

    db = sqlite3.connect(os.path.join(HERE, "format.db"))
    db.execute("UPDATE steps SET step_format=1 WHERE idx=3")
    db.commit()
    db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    db.close()
    other = os.path.join(HERE, "layout.db")
    if os.path.exists(other):
        os.remove(other)
    db = sqlite3.connect(other)
    db.execute("CREATE TABLE steps (idx integer, step_type integer, step_payload blob, step_format integer, PRIMARY KEY (idx))")
    db.execute("INSERT INTO steps VALUES (1, 14, ?, 0)", (s.payload(s.USER, 1_764_200_005, text="first question"),))
    db.execute("PRAGMA user_version=1")
    db.commit()
    db.close()


if sys.argv[1:] == ["measured"]:  # only the stores of the records adapter (the others differ at every run and are not remade)
    measured()
else:
    main()
    measured()
