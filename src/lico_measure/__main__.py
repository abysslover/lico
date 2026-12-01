"""Command line: run the M01-P01 experiments and generate the inspection bundle."""

from __future__ import annotations

import argparse
import json
import os
import platform
import subprocess
import sys
import time
from pathlib import Path

from .experiments import EXPERIMENTS, Rig
from .report import build_report
from .real_turn import DEFAULT_PROMPT as DEFAULT_REAL_PROMPT
from .rig import REPO


ONLY_FOR = {"glyph_stress": {"a2"}, "korean_ime": {"a2"}}


def _capture(*cmd: str) -> str:
    result = subprocess.run(cmd, capture_output=True, text=True)
    return (result.stdout or result.stderr).strip().splitlines()[0] if (result.stdout or result.stderr) else ""


def _git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=REPO, capture_output=True, text=True).stdout.strip()


def environment() -> dict:
    return {
        "kernel": platform.release(), "machine": platform.machine(), "python": platform.python_version(),
        "gtk": _capture("pkg-config", "--modversion", "gtk+-3.0"), "rustc": _capture("rustc", "--version"),
        "display": "Xvfb, X11, no compositor, software rendering", "cpu_logical": os.cpu_count(),
    }


def _binary_hashes(candidates: list[str]) -> dict:
    import hashlib

    from .rig import candidate_command

    out = {}
    for name in candidates:
        with open(candidate_command(name, "x")[0], "rb") as handle:
            out[name] = hashlib.sha256(handle.read()).hexdigest()
    return out


TEXT_WORKLOAD = {"payload": 110, "history": 10000,
                 "shape": "UTF-8 lines of mixed scripts (Latin, Korean, ideographs, Hebrew, emoji, a combining accent, code), about 110 bytes"}
# the same generator, size, rate and history with an arrow and a check mark where the standard one has a Hebrew word and a combining accent: the text the 5 % limit is judged on
REALISTIC_TEXT_WORKLOAD = {"payload": 110, "history": 10000, "flag": "--realistic-text",
                           "shape": "UTF-8 lines of Latin, Korean, ideographs, symbols, emoji and code, about 110 bytes (no right-to-left or combining characters)"}


def _text_workload(args: argparse.Namespace) -> dict | None:
    """With --text, synthetic sessions produce agent-shaped UTF-8 lines and long transcripts."""
    from . import rig

    rig.TEXT_WORKLOAD = REALISTIC_TEXT_WORKLOAD if getattr(args, "realistic_text", False) else TEXT_WORKLOAD if args.text else None
    return rig.TEXT_WORKLOAD


def cmd_run(args: argparse.Namespace) -> int:
    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to measure a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    text = _text_workload(args)
    from . import rig

    rig.ACCOUNTS = args.accounts
    rig.DISPLAY_SCALE = args.scale
    client_args = ["--ui"] + (["--menu"] if args.menu else []) + (["--no-scroll-step"] if args.no_scroll_step else [])
    if args.ui:
        rig.CLIENT_ARGS = {"a2": client_args}
    names = args.only.split(",") if args.only else list(EXPERIMENTS)
    results: dict = {"candidates": {}}
    receipt = {
        "command": "python -m lico_measure " + " ".join(sys.argv[1:]), "commit": _git("rev-parse", "HEAD"),
        "tree_dirty": bool(dirty), "started": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "experiments": names,
        "candidates": args.candidates.split(","), "environment": environment(),
        "binary_sha256": _binary_hashes(args.candidates.split(",")),
        "workload": {"record_bytes": (text or {}).get("payload", 1024), "rate_per_second": 100, "stream_duration_s": 30,
                     "viewport": "1200x800", "switches": 100, "restarts": 100, "idle_interval_s": 60,
                     "text_workload": text, "accounts_on_host": args.accounts, "display_scale": args.scale, "client_args": {"a2": client_args} if args.ui else {}},
    }
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))  # kept even if a run aborts
    for candidate in receipt["candidates"]:
        results["candidates"][candidate] = {}
        print(f"[{candidate}] warm-up (fills the private font caches, not measured)", flush=True)
        with Rig(candidate, sessions=1, producing=0, history=100) as warm:
            warm.show(warm.host.sessions[0])
        for name in names:
            if candidate not in ONLY_FOR.get(name, {candidate}):
                continue  # the stress command and the input line exist only in some clients
            began = time.monotonic()
            print(f"[{candidate}] {name} ...", flush=True)
            results["candidates"][candidate][name] = EXPERIMENTS[name](candidate)
            print(f"[{candidate}] {name} done in {time.monotonic() - began:.0f}s", flush=True)
            (out / "raw.json").write_text(json.dumps(
                build_report([], receipt["environment"]) | results, indent=1))
    receipt["finished"] = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))
    return 0


def cmd_bundle(args: argparse.Namespace) -> int:
    from .bundle import build_bundle

    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to build a bundle from a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    build_bundle([Path(p) for p in args.raw], Path(args.out), "python -m lico_measure " + " ".join(sys.argv[1:]),
                 _git("rev-parse", "HEAD"))
    return 0


def cmd_p02(args: argparse.Namespace) -> int:
    """Run every M01-P02 scenario once; the receipt is written first."""
    from .bundle_p02 import collect_p02

    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to measure a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    receipt = {"command": "python -m lico_measure " + " ".join(sys.argv[1:]), "commit": _git("rev-parse", "HEAD"),
               "tree_dirty": bool(dirty), "started": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "environment": environment(),
               "binary_sha256": _p02_hashes(), "text_workload": _text_workload(args)}
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))
    results = collect_p02(out)
    (out / "p02.json").write_text(json.dumps(results, indent=1, ensure_ascii=False))
    receipt["finished"] = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))
    return 0


def cmd_p03(args: argparse.Namespace) -> int:
    """The adapter against the simulator and the provider evidence; the receipt is written first."""
    from .p03 import collect_p03

    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to measure a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    receipt = {"command": "python -m lico_measure " + " ".join(sys.argv[1:]), "commit": _git("rev-parse", "HEAD"),
               "tree_dirty": bool(dirty), "started": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "environment": environment(),
               "binary_sha256": _p02_hashes(), "provider": "scenarios: protocol simulator (a test double); provider_memory: the installed codex program, version and hash recorded in p03.json"}
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))
    (out / "p03.json").write_text(json.dumps(collect_p03(), indent=1, ensure_ascii=False))
    receipt["finished"] = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))
    return 0


def cmd_real_turn(args: argparse.Namespace) -> int:
    from . import real_turn

    return real_turn.main(args)


def cmd_move_measure(args: argparse.Namespace) -> int:
    from . import move_measure

    return move_measure.main(args)


def cmd_place_measure(args: argparse.Namespace) -> int:
    from . import place_measure

    return place_measure.main(args)


def cmd_bot_tool_measure(args: argparse.Namespace) -> int:
    from . import bot_tool_measure

    return bot_tool_measure.main(args)


def cmd_p04(args: argparse.Namespace) -> int:
    """The M01-P04 scenarios: credential store, accounts, the Claude adapter against its simulator; the receipt is written first."""
    import hashlib

    from .p04 import collect_p04

    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to measure a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    receipt = {"command": "python -m lico_measure " + " ".join(sys.argv[1:]), "commit": _git("rev-parse", "HEAD"),
               "tree_dirty": bool(dirty), "started": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "environment": environment(),
               "binary_sha256": {**_p02_hashes(), "lico-cred": hashlib.sha256(Path(_p02_hashes_path("lico-cred")).read_bytes()).hexdigest()},
               "provider": "protocol simulators (test doubles) and a throwaway private keyring with canary values"}
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))
    (out / "p04.json").write_text(json.dumps(collect_p04(), indent=1, ensure_ascii=False))
    receipt["finished"] = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))
    return 0


def cmd_p05(args: argparse.Namespace) -> int:
    """The M01-P05 collection: the executable's inventory and restart recovery at scale; the receipt is written first."""
    from .p05 import collect_p05

    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to measure a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    receipt = {"command": "python -m lico_measure " + " ".join(sys.argv[1:]), "commit": _git("rev-parse", "HEAD"),
               "tree_dirty": bool(dirty), "started": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "environment": environment(),
               "binary_sha256": _p02_hashes(), "provider": "protocol simulator (a test double); synthetic sessions"}
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))
    (out / "p05.json").write_text(json.dumps(collect_p05(), indent=1, ensure_ascii=False))
    receipt["finished"] = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    (out / "receipt.json").write_text(json.dumps(receipt, indent=1))
    return 0


def cmd_p05_bundle(args: argparse.Namespace) -> int:
    from .bundle_p05 import build

    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to build a bundle from a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    runs = {"p05": Path(args.p05), "p02 --text": Path(args.p02), "run --text scale 1": Path(args.raw1), "run --text scale 2": Path(args.raw2)}
    receipts = {name: json.loads((d / "receipt.json").read_text()) for name, d in runs.items()}
    raws = {"display scale 1": json.loads((Path(args.raw1) / "raw.json").read_text()), "display scale 2": json.loads((Path(args.raw2) / "raw.json").read_text())}
    build(raws, json.loads((Path(args.p02) / "p02.json").read_text()), json.loads((Path(args.p05) / "p05.json").read_text()),
          Path(args.tests).read_text(), Path(args.out), "python -m lico_measure " + " ".join(sys.argv[1:]), _git("rev-parse", "HEAD"), receipts, args.title)
    return 0


def _p02_hashes_path(name: str) -> str:
    from . import p02

    return str(p02.HOSTD_DIR / name)


def cmd_p04_bundle(args: argparse.Namespace) -> int:
    from .bundle_p04 import build

    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to build a bundle from a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    runs = {"p04": Path(args.p04), "p03": Path(args.p03), "p02 --text": Path(args.p02), **{f"run --text {i}": Path(p) for i, p in enumerate(args.raw)}}
    receipts = {name: json.loads((d / "receipt.json").read_text()) for name, d in runs.items()}
    build([Path(p) for p in args.raw], json.loads((Path(args.p02) / "p02.json").read_text()), json.loads((Path(args.p03) / "p03.json").read_text()),
          json.loads((Path(args.p04) / "p04.json").read_text()), Path(args.out), "python -m lico_measure " + " ".join(sys.argv[1:]),
          _git("rev-parse", "HEAD"), receipts)
    return 0


def cmd_notices(args: argparse.Namespace) -> int:
    from . import notices

    (notices.HOSTD / "NOTICES.txt").write_text(notices.build())
    found = notices.problems()
    for line in found:
        print(line, file=sys.stderr)
    return 1 if found else 0


def _p02_hashes() -> dict:
    import hashlib

    from . import p02

    hashes = {}
    for name, path in (("lico-host", p02.HOSTD), ("lico", p02.LICO), ("lico-synth-agent", p02.AGENT)):
        hashes[name] = hashlib.sha256(path.read_bytes()).hexdigest()
    hashes.update(_binary_hashes(["a2"]))
    return hashes


def cmd_p02_bundle(args: argparse.Namespace) -> int:
    from .bundle_p02 import build

    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to build a bundle from a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    run = Path(args.p02)
    results = json.loads((run / "p02.json").read_text())
    raw_dirs = [Path(p) for p in args.raw]
    receipts = [json.loads((d / "receipt.json").read_text()) for d in [run, *raw_dirs]]
    build(raw_dirs, results, Path(args.out), "python -m lico_measure " + " ".join(sys.argv[1:]), _git("rev-parse", "HEAD"), receipts)
    import shutil

    if (run / "screens").is_dir():
        shutil.copytree(run / "screens", Path(args.out) / "screens", dirs_exist_ok=True)
    return 0


def cmd_p03_bundle(args: argparse.Namespace) -> int:
    from .bundle_p03 import build, screens

    dirty = _git("status", "--porcelain")
    if dirty and not args.allow_dirty:
        print("refusing to build a bundle from a dirty tree (use --allow-dirty to record it)", file=sys.stderr)
        return 2
    runs = [Path(args.p03), Path(args.p02), *[Path(p) for p in args.raw]]
    receipts = [json.loads((d / "receipt.json").read_text()) for d in runs]
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    shots = screens(out / "screens")
    build([Path(p) for p in args.raw], json.loads((Path(args.p02) / "p02.json").read_text()),
          json.loads((Path(args.p03) / "p03.json").read_text()), shots, out,
          "python -m lico_measure " + " ".join(sys.argv[1:]), _git("rev-parse", "HEAD"), receipts)
    return 0


def cmd_providers(args: argparse.Namespace) -> int:
    from .providers import record_codex

    cap = record_codex()
    print(json.dumps({"version": cap["version"]["cli"], "server_requests": len(cap["server_requests"])}))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(prog="lico_measure", description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    run = sub.add_parser("run", help="run experiments and write raw samples")
    run.add_argument("--out", required=True)
    run.add_argument("--candidates", default="a,b")
    run.add_argument("--only", default="")
    run.add_argument("--allow-dirty", action="store_true")
    run.add_argument("--text", action="store_true", help="agent-shaped UTF-8 output and 10000-line transcripts")
    run.add_argument("--realistic-text", action="store_true", help="the same with ordinary words only (no right-to-left, no combining characters); the noisy limit is judged on this text")
    run.add_argument("--ui", action="store_true", help="run the primary client with its first view (the shipped behavior)")
    run.add_argument("--menu", action="store_true", help="with --ui: the menu bar too (the product window always has it)")
    run.add_argument("--no-scroll-step", action="store_true", help="with --ui: every frame is a full repaint (the comparison for the scroll step)")
    run.add_argument("--scale", type=int, default=1, choices=[1, 2], help="display scale of the measured clients")
    run.add_argument("--accounts", type=int, default=0, help="accounts the host holds while the clients are measured")
    run.set_defaults(func=cmd_run)
    bundle = sub.add_parser("bundle", help="generate the inspection bundle from raw output")
    bundle.add_argument("--raw", required=True, nargs="+", help="raw output directories, later ones win per candidate")
    bundle.add_argument("--out", required=True)
    bundle.add_argument("--allow-dirty", action="store_true")
    bundle.set_defaults(func=cmd_bundle)
    p02 = sub.add_parser("p02", help="run the M01-P02 scenarios and experiments")
    p02.add_argument("--out", required=True)
    p02.add_argument("--allow-dirty", action="store_true")
    p02.add_argument("--text", action="store_true", help="agent-shaped UTF-8 output and 10000-line transcripts")
    p02.set_defaults(func=cmd_p02)
    p03 = sub.add_parser("p03", help="run the M01-P03 adapter scenarios against the simulator")
    p03.add_argument("--out", required=True)
    p03.add_argument("--allow-dirty", action="store_true")
    p03.set_defaults(func=cmd_p03)
    real = sub.add_parser("real-turn", help="a real provider turn, run by the owner (can be billed)")
    real.add_argument("--out", required=True)
    real.add_argument("--turns", type=int, default=1)
    real.add_argument("--prompt", default=DEFAULT_REAL_PROMPT)
    real.add_argument("--provider-bin", default=None, help="another program speaking the same protocol (a free dry run)")
    real.add_argument("--accept-billing", action="store_true")
    real.add_argument("--provider", choices=["codex", "claude"], default="codex")
    real.add_argument("--config-dir", default=None, help="the provider's own config directory to use instead of yours (a fresh one has none of your settings or hooks; sign in there once with the provider's own command)")
    real.add_argument("--allow-unpinned-version", action="store_true", help="run although the installed version is not the one the adapter is pinned to")
    real.set_defaults(func=cmd_real_turn)
    move = sub.add_parser("move-measure", help="two real turns of Codex or agy to see whether a conversation survives a move into another folder (M25-P37 S2; can be billed)")
    move.add_argument("--out", required=True)
    move.add_argument("--provider", choices=["codex", "agy"], required=True)
    move.add_argument("--provider-bin", default=None, help="the program to run instead of the one on your PATH")
    move.add_argument("--accept-billing", action="store_true")
    move.set_defaults(func=cmd_move_measure)
    place = sub.add_parser("place-measure", help="two real turns of agy to see whether it reads a note given as embedded context and calls a stdio tool server given at session/new (M25-P39; can be billed)")
    place.add_argument("--out", required=True)
    place.add_argument("--provider-bin", default=None, help="the program to run instead of the agy on your PATH")
    place.add_argument("--accept-billing", action="store_true")
    place.set_defaults(func=cmd_place_measure)
    bot_tool = sub.add_parser("bot-tool-measure", help="two real turns of agy to see whether it calls the tool bot through the relay of a private test host, in the Bots place and after a pin (M25-P28c step 0; can be billed)")
    bot_tool.add_argument("--out", required=True)
    bot_tool.add_argument("--provider-bin", default=None, help="the program to run instead of the agy in ~/.local/bin")
    bot_tool.add_argument("--accept-billing", action="store_true")
    bot_tool.set_defaults(func=cmd_bot_tool_measure)
    p04 = sub.add_parser("p04", help="run the M01-P04 scenarios (credential store, accounts, the Claude adapter)")
    p04.add_argument("--out", required=True)
    p04.add_argument("--allow-dirty", action="store_true")
    p04.set_defaults(func=cmd_p04)
    p04b = sub.add_parser("p04-bundle", help="generate the M01-P04 inspection bundle")
    p04b.add_argument("--p04", required=True)
    p04b.add_argument("--p03", required=True, help="output directory of the p03 command (the Codex scenario)")
    p04b.add_argument("--p02", required=True, help="output directory of the p02 --text command")
    p04b.add_argument("--raw", required=True, nargs="+", help="raw output directories of the run --text command")
    p04b.add_argument("--out", required=True)
    p04b.add_argument("--allow-dirty", action="store_true")
    p04b.set_defaults(func=cmd_p04_bundle)
    p05 = sub.add_parser("p05", help="run the M01-P05 collection (single executable, restart recovery)")
    p05.add_argument("--out", required=True)
    p05.add_argument("--allow-dirty", action="store_true")
    p05.set_defaults(func=cmd_p05)
    p05b = sub.add_parser("p05-bundle", help="generate the M01-P05 inspection bundle")
    for name in ("p05", "p02", "raw1", "raw2", "tests", "out"):
        p05b.add_argument(f"--{name}", required=True)
    p05b.add_argument("--title", default="M01-P05 workflow, recovery and the single executable")
    p05b.add_argument("--allow-dirty", action="store_true")
    p05b.set_defaults(func=cmd_p05_bundle)
    notices = sub.add_parser("notices", help="write the third-party notices of the single executable")
    notices.set_defaults(func=cmd_notices)
    p02b = sub.add_parser("p02-bundle", help="generate the M01-P02 inspection bundle")
    p02b.add_argument("--p02", required=True, help="output directory of the p02 command")
    p02b.add_argument("--raw", required=True, nargs="+", help="raw output directories of the run command")
    p02b.add_argument("--out", required=True)
    p02b.add_argument("--allow-dirty", action="store_true")
    p02b.set_defaults(func=cmd_p02_bundle)
    p03b = sub.add_parser("p03-bundle", help="generate the M01-P03 inspection bundle")
    p03b.add_argument("--p03", required=True, help="output directory of the p03 command")
    p03b.add_argument("--p02", required=True, help="output directory of the p02 --text command")
    p03b.add_argument("--raw", required=True, nargs="+", help="raw output directories of the run --text command")
    p03b.add_argument("--out", required=True)
    p03b.add_argument("--allow-dirty", action="store_true")
    p03b.set_defaults(func=cmd_p03_bundle)
    prov = sub.add_parser("providers", help="record the capability data of an installed provider")
    prov.add_argument("provider", choices=["codex"])
    prov.set_defaults(func=cmd_providers)
    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
