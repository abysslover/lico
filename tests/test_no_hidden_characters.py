"""F11: no tracked text file holds a character that draws as nothing, or as something other than what it is: a control character (but
tab, line feed and carriage return), a format character (zero-width, bidirectional, word joiner, byte-order mark, tags), a line or
paragraph separator, a space that is not the ASCII one, or a default-ignorable code point (variation selectors, Hangul fillers,
and the like). Such a character in a source file reads as one thing and means another, and a reviewer does not see it. When a
test or a table needs one, it writes it as an escape (`\\u202e`, `chr(0x202E)`, `\\u{3000}`). There is no allowlist.

M29-P21: no tracked text file holds the middle dot (U+00B7) either, written or spelled as an escape: the owner's rule of 2026-11-26 asks for a
slash in its place, in every document and in all code. It is no hidden character, so it is its own scan; a file that has to speak of the
character names it (`U+00B7`, `chr(0xB7)`). There is no allowlist here either.

Without a `.git` (a `git archive` export) the scan walks the tree and skips what is not source: the directories `.git`, `private`,
`target`, `build*`, `__pycache__`, `.venv`, `venv`, `node_modules` (a directory only: a file named `build-release.sh` is source),
and any file that is not UTF-8 text."""
import re
import subprocess
import unicodedata
from pathlib import Path

from lico_measure.rig import REPO

SKIPPED = {".git", "private", "target", "__pycache__", ".venv", "venv", "node_modules"}
IGNORABLE = ((0x34F, 0x34F), (0x115F, 0x1160), (0x17B4, 0x17B5), (0x180B, 0x180F), (0x200B, 0x200F), (0x202A, 0x202E), (0x2060, 0x206F), (0x3164, 0x3164),
             (0xFE00, 0xFE0F), (0xFEFF, 0xFEFF), (0xFFA0, 0xFFA0), (0xFFF0, 0xFFF8), (0x1BCA0, 0x1BCA3), (0x1D173, 0x1D17A), (0xE0000, 0xE0FFF))
ASCII_CONTROL = re.compile("[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")
SUSPECT = re.compile(r"[^\x20-\x7e\t\r\n\uac00-\ud7a3]")
MIDDLE_DOT, ITS_HEX, ITS_NAME = chr(0xB7), "b" + "7", "mid" + "dot"               # in pieces: this file is scanned too
SPELLED = re.compile(rf"\\u\{{0*{ITS_HEX}\}}|\\u00{ITS_HEX}|\\U000000{ITS_HEX}|&{ITS_NAME};|&#18[3];|&#x0*{ITS_HEX};", re.IGNORECASE)


def reason(c):
    """Why this character is refused, or None."""
    if c in "\t\r\n ":
        return None
    category = unicodedata.category(c)
    if category in ("Cc", "Cf", "Zl", "Zp", "Zs"):
        return category
    return "default-ignorable" if any(low <= ord(c) <= high for low, high in IGNORABLE) else None


def _decode_text(raw):
    if b"\0" in raw:
        return None
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        return None


def _read_disk_text(full):
    if full.is_symlink() or not full.is_file():
        return None
    return _decode_text(full.read_bytes())


def _git_tracked_text(root):
    ls = subprocess.run(["git", "-C", str(root), "ls-files", "-s", "-z"], capture_output=True, check=True).stdout
    diff = subprocess.run(["git", "-C", str(root), "diff-files", "--name-only", "-z"], capture_output=True, check=True).stdout
    dirty = {name.decode("utf-8") for name in diff.split(b"\0") if name}
    entries = []
    for raw_entry in ls.split(b"\0"):
        if not raw_entry:
            continue
        meta, raw_path = raw_entry.split(b"\t", 1)
        mode, oid, stage = meta.decode("ascii").split(" ")
        entries.append((raw_path.decode("utf-8"), mode, oid, stage))
    clean_oids = list(dict.fromkeys(
        oid for name, mode, oid, stage in entries
        if name not in dirty and stage == "0" and mode in ("100644", "100755")
    ))
    blobs = {}
    if clean_oids:
        batch = subprocess.run(
            ["git", "-C", str(root), "cat-file", "--batch"],
            input="".join(f"{oid}\n" for oid in clean_oids).encode("ascii"),
            capture_output=True,
            check=True,
        ).stdout
        pos = 0
        for oid in clean_oids:
            end = batch.index(b"\n", pos)
            parts = batch[pos:end].decode("ascii").split(" ")
            pos = end + 1
            if len(parts) < 3:
                continue
            size = int(parts[2])
            raw = batch[pos:pos + size]
            pos += size + 1
            if parts[1] == "blob":
                blobs[oid] = _decode_text(raw)
    for name, mode, oid, stage in sorted(entries, key=lambda item: item[0].split("/")):
        if name in dirty or stage != "0":
            text = _read_disk_text(root / name)
        elif mode in ("100644", "100755") and oid in blobs:
            text = blobs[oid]
        else:
            continue
        if text is not None:
            yield name, text


def _iter_tracked_text(root):
    if (root / ".git").exists():
        yield from _git_tracked_text(root)
        return
    paths = [p.relative_to(root) for p in root.rglob("*") if not any(part in SKIPPED or part.startswith("build") for part in p.relative_to(root).parts[:-1])]
    for path in sorted(paths):
        text = _read_disk_text(root / path)
        if text is not None:
            yield str(path), text


_REPO_CACHE = None


def tracked_text(root):
    global _REPO_CACHE
    if root == REPO:
        if _REPO_CACHE is None:
            _REPO_CACHE = tuple(_iter_tracked_text(root))
        return _REPO_CACHE
    return _iter_tracked_text(root)


def found_in(root):
    found = []
    for path, text in tracked_text(root):
        if text.isascii() and not ASCII_CONTROL.search(text):
            continue
        pos, number = 0, 1
        for match in SUSPECT.finditer(text):
            c = match.group(0)
            why = reason(c)
            if why:
                number += text.count("\n", pos, match.start())
                pos = match.start()
                found.append(f"{path}:{number}: U+{ord(c):04X} ({why})")
    return found


def test_suspect_fast_path_skips_only_allowed_ascii_and_hangul_syllables():
    bad = [cp for cp in (*range(0x20, 0x7F), *range(0xAC00, 0xD7A4)) if reason(chr(cp)) is not None]
    assert bad == []
    assert all(not SUSPECT.match(c) for c in ("\t", "\r", "\n"))
    assert all(SUSPECT.match(chr(cp)) for cp in (*range(0x00, 0x09), 0x0B, 0x0C, *range(0x0E, 0x20), 0x7F))


def test_no_tracked_text_file_holds_an_invisible_or_misleading_character():
    found = found_in(REPO)
    assert not found, "\n".join(found)


def test_the_scan_names_file_line_and_code_point_in_any_kind_of_file_and_leaves_escapes_and_ordinary_text_alone(tmp_path):
    (tmp_path / "tests").mkdir()
    (tmp_path / "private").mkdir()
    (tmp_path / "build").mkdir()
    (tmp_path / "tests" / "a.py").write_text("x = 1\nname = 'a" + chr(0x200B) + "b'\n")
    (tmp_path / "table.json").write_text('{"k": "' + chr(0x202E) + '"}\n')
    (tmp_path / "gui.rs").write_text("fn f() {}\nfn g() {}\nlet s = \"" + chr(0x2028) + "\";\n")
    (tmp_path / "note.md").write_text("a" + chr(0x3000) + "b and a tab\there, a bell " + chr(7) + "\n")
    (tmp_path / "escaped.py").write_text("s = '\\u202e' + chr(0x200B)\n" + "\ud55c\uae00 text, an en dash \u2013 and quotes \u201c\u201d\n")
    (tmp_path / "private" / "mine.txt").write_text(chr(0x200B) + "\n")
    (tmp_path / "build" / "x.txt").write_text(chr(0x200B) + "\n")                         # a directory named build* is skipped ...
    (tmp_path / "build-release.sh").write_text("#!/bin/sh\n" + chr(0x200B) + "echo built\n")   # ... a file of that name is source
    (tmp_path / "image.bin").write_bytes(b"\x00" + chr(0x200B).encode())
    (tmp_path / "latin.txt").write_bytes(b"\xff\xfe broken")
    assert found_in(tmp_path) == ["build-release.sh:2: U+200B (Cf)", "gui.rs:3: U+2028 (Zl)", "note.md:1: U+3000 (Zs)", "note.md:1: U+0007 (Cc)", "table.json:1: U+202E (Cf)",
                                  "tests/a.py:2: U+200B (Cf)"]


def middle_dots_in(root):
    found = []
    for path, text in tracked_text(root):
        if MIDDLE_DOT not in text and not SPELLED.search(text):
            continue
        for number, line in enumerate(text.split("\n"), 1):
            found += [f"{path}:{number}: U+00B7"] * line.count(MIDDLE_DOT)
            found += [f"{path}:{number}: U+00B7 spelled {m.group(0)}" for m in SPELLED.finditer(line)]
    return found


def test_no_tracked_text_file_holds_a_middle_dot_written_or_spelled_as_an_escape():
    found = middle_dots_in(REPO)
    assert not found, "\n".join(found)


def test_the_middle_dot_scan_names_file_and_line_and_leaves_a_slash_the_name_of_the_character_and_other_dots_alone(tmp_path):
    short, long, old = "\\u{" + ITS_HEX + "}", "\\u{00" + ITS_HEX.upper() + "}", "\\u00" + ITS_HEX
    (tmp_path / "private").mkdir()
    (tmp_path / "tab.rs").write_text(f'let a = "C{MIDDLE_DOT}name";\nlet b = "a {short} b {long} c";\n')
    (tmp_path / "test_x.py").write_text(f'assert "B{old}" in label\n')
    (tmp_path / "page.html").write_text(f"<p>a &{ITS_NAME}; b</p>\n")
    (tmp_path / "fine.md").write_text("B/name, a / b / c, U+00B7 by its name, chr(0xB7), a bullet \u2022, a full stop. \\u{25b7} and \\u{1b7}\n")
    (tmp_path / "private" / "mine.txt").write_text(MIDDLE_DOT + "\n")
    (tmp_path / "image.bin").write_bytes(b"\x00" + MIDDLE_DOT.encode())
    assert middle_dots_in(tmp_path) == [f"page.html:1: U+00B7 spelled &{ITS_NAME};", "tab.rs:1: U+00B7", f"tab.rs:2: U+00B7 spelled {short}", f"tab.rs:2: U+00B7 spelled {long}",
                                        f"test_x.py:1: U+00B7 spelled {old}"]


def test_git_scan_catches_committed_and_unstaged_dirty_files_and_skips_deleted(tmp_path):
    def git(*args):
        subprocess.run(["git", "-C", str(tmp_path), *args], capture_output=True, check=True)

    git("init")
    git("config", "user.name", "Test User")
    git("config", "user.email", "test@example.com")
    (tmp_path / "committed.txt").write_text("a" + chr(0x200B) + "b\n")
    (tmp_path / "dirty_dot.txt").write_text("ok\n")
    (tmp_path / "dirty_zwsp.txt").write_text("ok\n")
    (tmp_path / "gone.txt").write_text("ok\n")
    git("add", "committed.txt", "dirty_dot.txt", "dirty_zwsp.txt", "gone.txt")
    git("commit", "-m", "initial")

    (tmp_path / "dirty_dot.txt").write_text(f"a{MIDDLE_DOT}b\n")
    (tmp_path / "dirty_zwsp.txt").write_text("x" + chr(0x200B) + "y\n")
    (tmp_path / "gone.txt").unlink()

    assert found_in(tmp_path) == ["committed.txt:1: U+200B (Cf)", "dirty_zwsp.txt:1: U+200B (Cf)"]
    assert middle_dots_in(tmp_path) == ["dirty_dot.txt:1: U+00B7"]

    (tmp_path / "committed.txt").write_text("ab\n")
    git("add", "committed.txt")
    git("commit", "-m", "clean committed")
    git("checkout", "--", "dirty_dot.txt", "dirty_zwsp.txt", "gone.txt")

    assert found_in(tmp_path) == []
    assert middle_dots_in(tmp_path) == []
