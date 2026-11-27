"""Makes the fixtures of `src/host/hostd/src/agy_store/tests.rs`: `paged.db` (small pages, so that the table is a tree of several levels and some steps overflow) and `paged.json` (what was
said in it, oldest first, which the test holds the reader to), and `other.db` (a store of another shape, which is refused). Run it from the repository root: `python tests/fixtures/agy_store/make.py`.
It is deterministic: the same files every time (no clock, no random)."""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", ".."))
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
    with open(os.path.join(HERE, "paged.json"), "w", encoding="utf-8") as f:
        json.dump({"steps": len(rows), "said": said}, f, ensure_ascii=False, indent=0)
        f.write("\n")
    import sqlite3

    other = os.path.join(HERE, "other.db")
    if os.path.exists(other):
        os.remove(other)
    db = sqlite3.connect(other)
    db.execute("CREATE TABLE steps (idx integer PRIMARY KEY, body blob)")
    db.execute("INSERT INTO steps VALUES (1, x'00')")
    db.commit()
    db.close()


main()
