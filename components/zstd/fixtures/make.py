"""Makes the zstd frames that the reader of compressed records (the component `lico-zstd`, components/zstd/) is tested with, by the real `zstd` program (any 1.5), and `manifest.txt`.

Each line of the manifest is `name length sha256 how`: the length and the SHA-256 are of the plain bytes the frame decodes to, computed here and not by the program under test; the unit
tests decode each file with the reader of the host and compare. Run: `python3 components/zstd/fixtures/make.py` (the files are written next to this one).
"""
import hashlib
import json
import random
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
WORDS = ("the build old new test record answer question about conversation program file folder window session reply tool call result error none some "
         "which what where when how because after before while during again still only every other first last next previous resume continue start stop "
         "open close read write list show hide move copy paste select search find replace rename delete create update remove check run pass fail").split()


def lines(seed, size):
    rng = random.Random(seed)
    out = bytearray()
    n = 0
    while len(out) < size:
        text = " ".join(rng.choice(WORDS) for _ in range(rng.randrange(4, 60)))
        doc = {"timestamp": f"2026-11-{1 + n % 28:02d}T10:{n % 60:02d}:{(n * 7) % 60:02d}Z", "type": "response_item", "payload": {"type": "message", "role": rng.choice(["user", "assistant"]), "content": [{"type": "input_text", "text": text}], "n": n}}
        out += (json.dumps(doc, separators=(",", ":")) + "\n").encode()
        n += 1
    return bytes(out)


ID = "0f3a9c52-1111-4222-8333-444455556666"


def meta(version="0.167.0"):
    return json.dumps({"timestamp": "2026-11-01T10:00:00Z", "type": "session_meta", "payload": {"id": ID, "cli_version": version, "cwd": "/work/proj", "originator": "codex-tui"}}, separators=(",", ":"))


def message(role, kind, text, at):
    return json.dumps({"timestamp": at, "type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}}, separators=(",", ":"))


def question(k):
    return message("user", "input_text", f"question number {k} about the old build", "2026-11-01T10:00:00Z")


def answer(k):
    return message("assistant", "output_text", f"answer number {k} about the old build", "2026-11-01T10:00:05Z")


def record(pairs):
    """A record of Codex as the reader of the host knows it: the line that names the version, then each question with its answer."""
    return ("\n".join([meta()] + [line for k in range(pairs) for line in (question(k), answer(k))]) + "\n").encode()


def lines_of(*docs):
    return ("\n".join(docs) + "\n").encode()


def noise(seed, size):
    return random.Random(seed).randbytes(size)


def zstd(data, *flags, stdin=True, name="x"):
    """The frames of `data` by the program: through a pipe (the size of the content is then not known to it) or from a file (it is)."""
    if stdin:
        return subprocess.run(["zstd", "-q", "-c", *flags], input=data, stdout=subprocess.PIPE, check=True).stdout
    tmp = HERE / f"{name}.plain.tmp"
    tmp.write_bytes(data)
    try:
        return subprocess.run(["zstd", "-q", "-c", *flags, str(tmp)], stdout=subprocess.PIPE, check=True).stdout
    finally:
        tmp.unlink()


def main():
    text = lines(20261201, 150_000)
    mixed = lines(1, 30_000) + noise(2, 4_000) + b"x" * 50_000 + lines(3, 20_000) + noise(4, 3_000) + b"y z " * 8_000 + lines(5, 20_000)
    pattern = noise(7, 200)
    tiny = lambda n: (b'{"a":1}\n{"b":"two"}\n{"c":[3,4,5]}\n' * 40)[:n]
    plans = [
        ("lines_fast5", text, ["--fast=5", "-C"], False, "level -5, checksum, size known"),
        ("lines_1", text, ["-1", "-C"], False, "level 1, checksum, size known"),
        ("lines_3", text, ["-3", "-C"], False, "level 3, checksum, size known"),
        ("lines_3_stream", text, ["-3", "-C"], True, "level 3, checksum, size not known (as Codex writes it)"),
        ("lines_9", text, ["-9", "-C"], False, "level 9, checksum, size known"),
        ("lines_19", text, ["-19", "-C"], False, "level 19, checksum, size known"),
        ("lines_3_nocheck", text, ["-3", "--no-check"], True, "level 3, no checksum, size not known"),
        ("mixed_3", mixed, ["-3", "-C"], True, "text, noise and runs, level 3"),
        ("tiny_10", tiny(10), ["-3", "-C"], True, "10 bytes"),
        ("tiny_100", tiny(100), ["-3", "-C"], True, "100 bytes"),
        ("tiny_1000", tiny(1000), ["-3", "-C"], True, "1000 bytes"),
        ("run_300k", b"a" * 300_000, ["-3", "-C"], True, "one byte, 300000 times"),
        ("period7_210k", b"abcdefg" * 30_000, ["-3", "-C"], True, "a period of 7 bytes: matches that overlap themselves"),
        ("noise_20k", noise(9, 20_000), ["-3", "-C"], True, "bytes that do not compress: raw blocks"),
        ("codex_2000", record(2000), ["-3", "-C"], True, "a record of Codex of 2000 questions and 2000 answers (4000 sayings), as Codex writes it"),
        ("codex_400", record(400), ["-3", "-C"], True, "a record of Codex of 400 questions and 400 answers"),
        ("codex_one", lines_of(meta(), message("user", "input_text", "a secret question", "2026-11-01T10:00:00Z")), ["-3", "-C"], True, "a record of Codex of one question"),
        ("codex_part_a", lines_of(meta(), question(0)), ["-3", "-C"], True, "the first lines of a record of two pairs, in a frame of their own"),
        ("codex_part_b", lines_of(answer(0), question(1)), ["-3", "-C"], True, "the middle lines of it"),
        ("codex_part_c", lines_of(answer(1)), ["-3", "-C"], True, "the last line of it"),
        ("trim_6m", pattern * 30_000, ["-19", "-C", "--zstd=wlog=17"], True, "6000000 bytes in a window of 128 KiB: the history is cut back many times"),
        ("window_8m", b"z" * (12 << 20), ["-19", "-C"], False, "12 MiB in a window of 8 MiB (level 19), which is the bound and is decoded"),
        ("window_16m", b"z" * (12 << 20), ["--ultra", "-22", "-C"], False, "12 MiB in one segment of 16 MiB: a window over the bound"),
        ("window_128m", b"z" * (12 << 20), ["-19", "-C", "--long=27"], True, "a window of 128 MiB"),
    ]
    rows = []
    for name, data, flags, stdin, how in plans:
        (HERE / f"{name}.zst").write_bytes(zstd(data, *flags, stdin=stdin, name=name))
        rows.append(f"{name} {len(data)} {hashlib.sha256(data).hexdigest()} {how}")
    # a frame that wants a dictionary
    samples = [lines(100 + k, 1200) for k in range(300)]
    work = HERE / "dict.tmp"
    work.mkdir(exist_ok=True)
    try:
        for k, sample in enumerate(samples):
            (work / f"s{k}").write_bytes(sample)
        subprocess.run(["zstd", "-q", "--train", *[str(work / f"s{k}") for k in range(len(samples))], "-o", str(work / "dict"), "--maxdict=2048"], check=True, stderr=subprocess.DEVNULL)
        data = lines(999, 3000)
        framed = subprocess.run(["zstd", "-q", "-c", "-3", "-C", "-D", str(work / "dict")], input=data, stdout=subprocess.PIPE, check=True).stdout
    finally:
        for path in work.iterdir():
            path.unlink()
        work.rmdir()
    (HERE / "with_dictionary.zst").write_bytes(framed)
    rows.append(f"with_dictionary {len(data)} {hashlib.sha256(data).hexdigest()} a frame made with a dictionary of a few KB (the reader has none)")
    (HERE / "manifest.txt").write_text("\n".join(rows) + "\n")
    print("\n".join(rows))


if __name__ == "__main__":
    sys.exit(main())
