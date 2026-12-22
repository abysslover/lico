import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import time
from pathlib import Path

import pytest

from lico_measure import notices
from lico_measure.p02 import HOSTD_DIR
from lico_measure.rig import REPO, Xvfb, private_dir, short_base

EXE = HOSTD_DIR / "lico"
ALLOWED_LIBRARIES = {"linux-vdso.so.1", "libgcc_s.so.1", "libm.so.6", "libc.so.6", "/lib64/ld-linux-x86-64.so.2"}


def alone(directory):
    """The program copied into an otherwise empty directory, and the plain environment it is run with."""
    folder = Path(directory) / "only-this"
    folder.mkdir()
    exe = folder / "lico"
    shutil.copy2(EXE, exe)
    home = Path(directory) / "home"
    for name in ("home", "state"):
        (Path(directory) / name).mkdir(mode=0o700)
    runtime = short_base("rt") / Path(directory).name[-6:]                  # a short path: a socket's path may not be longer than about 100 bytes
    runtime.mkdir(mode=0o700, parents=True, exist_ok=True)
    env = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": str(home), "XDG_RUNTIME_DIR": str(runtime), "XDG_STATE_HOME": str(Path(directory) / "state")}
    return exe, env


def run(exe, env, *args, timeout=30):
    return subprocess.run([str(exe), *args], env=env, capture_output=True, text=True, timeout=timeout)


def test_the_single_executable_runs_every_role_alone_in_an_empty_directory():
    with private_dir() as directory:
        exe, env = alone(directory)
        assert sorted(p.name for p in exe.parent.iterdir()) == ["lico"]
        # it needs the C library and nothing else on disk; the display libraries are loaded by name when the client starts
        libraries = {line.split()[0] for line in subprocess.run(["ldd", str(exe)], capture_output=True, text=True).stdout.splitlines()}
        assert libraries <= ALLOWED_LIBRARIES, libraries
        for form in ("version", "--version"):
            line = run(exe, env, form).stdout.strip()                       # the package version as it is, the commit it was built from, and the build id
            assert re.fullmatch(r"lico \S+ \(commit ([0-9a-f]{7,}(-dirty)?|unknown), build [0-9a-f]{16}\)", line), line
            assert line.startswith("lico 0.9.94 (commit "), line             # 0.9.94: a tab is moved by dragging it into a gap of the strip, and the host keeps the order (`session.place`, M29-P18); 0.9.93: the tabs stand in the order in which their sessions were opened and nothing a session says or does moves one, only a pinned Bot goes to the front (M29-P17); 0.9.92: a pasted picture over 3 MiB is made smaller like a dropped one, a copy refused for its size no longer leaves the other program silent, and a change of the ssh component selects the ssh tests (M29-P16); 0.9.91: files dropped onto a chat that works on another computer are copied there and their paths go into its box, and a picture over 3 MiB is made smaller (M29-P15); 0.9.90: pictures, files and text dragged from another program are put into the open chat, pictures of a web page too, and a picture may be a JPEG, a WebP or a GIF (M29-P14); 0.9.89: the gate builds run the hash of the program (`lico-core`) and the pixel loops (`lico-gui-primitives`) at the speed of the product and carry no debug lines of outside libraries, the unit tests of the window open the regular faces only, the memory sampler reads a stranger once, the selection reads a source once, every run of the suite leaves a `summary.json` (M29-P13); 0.9.88: `--kind local` Vision/multimodal support & capability probing (`lico-llm-wire 0.1.2`, `lico-convo 0.1.1`, `lico-toolloop 0.1.2`, `lico-local 0.0.7`), CLI multimodal `--image` + synchronous `--wait` (`lico-cli 0.0.2`, `lico-calls 0.0.3`, `lico-screen 0.0.3`, `lico-screen-tools 0.0.2`), `--llm-ssh-host` / `--pane-host` separation (`lico-driver 0.0.4`, `lico-host-fs 0.0.4`), `--effort`/`--thinking`/`--no-thinking`/`--response-format` inference controls, and CLI `--help`/`history latest`/live `turn_start` busy fixes (M29-P12); 0.9.87: build/link unification (`host_hostd` + `rust-lld` + `--profile gate` in `xtask` & `suite.py`), test-selection blast-radius reduction (shared non-`test_*` helpers, AST-normalized receipts, `#[cfg(test)]` & component scoping, `scan_index`), `lico-gui` `FontSystem` DB cache + `clip` stall tuning (`275.8 MiB` RSS / `53.59 s` at `TEST_THREADS=4`), `lico-screen 0.0.2` / `lico-png 1.0.1` speedups (`21.97 -> 17.99 s`), worker-pooled `Xvfb` + `PixelReader.root_gray()`, Rank 4 runtime speedups, and `--workers 5` default (`peak <= 1536 MiB`) (M29-P11); 0.9.86: default expanded chat-only (`fold_answers: false`, `chat_verbosity: "chat"`, `lico-host-fs 0.0.3`), add `fold_answers` toolbar toggle beside `chat_verbosity` (`lico-gui-primitives 0.0.3`, `Icon::Fold`/`Icon::Unfold`), and hide `[waiting for the person]` as `ControlEvent` (`lico-gui-transcript 0.0.4`) (M29-P10); 0.9.85: ground Local LLM ssh_host/cwd from the viewed directory, refuse vision tools/blocks to prevent screen/path hallucination, and pass session ssh_host/cwd to `pane open terminal` (`lico-driver 0.0.3`, `lico-local 0.0.6`) (M29-P09); 0.9.84: emit expandable Local LLM tool args/results (`lico-toolloop 0.1.1`, `lico-local 0.0.5`, `lico-gui-transcript 0.0.3`) and `chat_verbosity` toolbar toggle left of `Theme` (`lico-gui-primitives 0.0.2`, `lico-host-fs 0.0.2`, `"chat"` default vs `"detail"`) (M29-P08); 0.9.83: fold Local LLM `[tool <name>] ...` transcript lines (`lico-gui-transcript 0.0.2`), reserve `tool ` stem (`lico-text 0.0.2`), align continuation (`lico-calls 0.0.2`), and flush pre-tool text (`lico-local 0.0.4`) (M29-P07); 0.9.82: hostd component split (lico-chats, lico-screen-tools, lico-cli, lico-calls) (M28-P14); 0.9.81: GUI component split (lico-gui-primitives, lico-gui-editor, lico-gui-files, lico-gui-terminal, lico-gui-transcript) (M28-P13); 0.9.80: fast gate selection (Wave 1A narrowed domain fan-out) and `[profile.gate]` + bundled `rust-lld` fast dev/gate builds (M28-P12); 0.9.79: interactive SSH remote terminals (`ssh_terminal_command`, `Open terminal` toolbar & dirmenu, `lico terminal open --ssh-host`), `lico-local 0.0.3` system prompt grounding, and `Local LLM` `path_bar` no-folder clarity (`M29-P06`); 0.9.78: Local LLM SSH host picker UX, Step 2 server-card click advance, and `OD-226 B` Terminal toolbar icon (`M29-P05`); 0.9.77: M28-P11 destructive modular split (0 host cycles, 5 new domain crates, receipt-backed gates); 0.9.76: GUI Sandbox Runner modal (`More -> Tools -> Sandbox Runner...`), Terminal TUI launch (`TermJob::OpenAndRun`), and M29 docs (`M29-P04`); 0.9.75: public MIT sandbox runner component (`lico-sandbox-runner 0.0.1`), socket-only `sandbox.*` ops (`lico-core 0.0.4`), and `lico sandbox ...` CLI (`M29-P03`); 0.9.74: GUI + New session -> Local LLM remote SSH host picker (`M29-P02`); 0.9.73: remote Local LLM sessions over SSH loopback tunnels (`lico-driver 0.0.2`, `lico-llm-wire 0.1.1`, `lico-local 0.0.2`, `M29-P01`); 0.9.72: group A of the 31-module cycle cut to 15 modules and 7 two-way pairs (6 inside plus `login`/`signin`), `lico-core 0.0.3`, pure leaves and owner moves with no port (`folder_check`, `safe_open`, `png_head`, `host_settings`, `settings_record`, `native_entries`, `capture_files`, `client`, `real_screen_cli`, `call_limits`) (M28-P10); 0.9.71: the gate tells the truth: the selection reads the re-exports of the root, the job folders where the machine says, a receipt as a file passes, a build that warns is refused, the toolbar button is its name, the record of the Bots read is the one on the disk, nine budgets lowered (M28-P09); 0.9.70: the host tests look once more, the system runner runs its entries, the test state has one builder, the build-size account (M28-P08); 0.9.69: the window's ui.rs is split under 800 lines (M28-P07g); 0.9.68: the kernel of the host is the component `lico-core` (M28-P07f); 0.9.67: the kernel of the host (core, session and what they hold) names nothing of the cycle above it (M28-P07e); 0.9.66: the top of the host (the socket server, the control API over loopback, the tools `bot` and `decision`, the listeners of slash commands and the waiting answers) is named by no module below it, which reach it through the registry `hooks` and the leaf `wire`, and the tools server shares only the primitives of `http` (M28-P07d); 0.9.65: what the shared state of the host holds for the modules that own it (the accounts, the sign-ins, the clipboard relay, the call rooms and the pane touches) is a slot that each module takes its own value out of, so that the core names no type of theirs (M28-P07c); 0.9.64: what takes a share in the life of a session without the kernel naming it (the keys of a status line and of the account list, what is asked before a session is closed or deleted and what is done after, who may refuse an input) is a registry of parts that the host owns, `hooks`, filled at the start (M28-P07b); 0.9.63: the two provider programs (Claude Code and Codex) are behind one port of the host, `Program`, that they implement and the hubs call, so that no hub names either of them (M28-P07a); 0.9.62: the browser tab's adapter (the engine started only when a tab asks, its sandbox and fetch guard, the installer, the tabs and their operations) is the component `lico-browser`, and the host keeps the glue that tells it where the state directory is and which version of the program it is (M28-P06i); 0.9.61: the remembered pages (address, title and time of the pages a tab showed, in an owner-only file) are the component `lico-pages` (M28-P06h); 0.9.60: the agy session (the protocol, the mapping, the queue, the process and its threads; the environment it gets) is the component `lico-agy`, and the host keeps the glue that gives it one session (M28-P06g); 0.9.59: what a live session offers for its model and its effort (the lists of the three programs, the check of a choice, the places where the answer of a program to a switch is waited for) is the component `lico-offered` (M28-P06f); 0.9.58: the local LLM session (its loop, its record, its window and its end lines) is the component `lico-local`; the host implements the port the component owns and plugs it into the driver port (M28-P06e); 0.9.57: the terminals (the shell on a pty, the emulator that reads it, the seven operations and the short environment of a shell) are the component `lico-terminal`; the host keeps a module of its own that plugs it into the driver port (M28-P06d); 0.9.56: the driver port (how a kind of session and an adapter's operations plug into the hubs of the host) is the component `lico-driver` (M28-P06c); 0.9.55: the copy of every conversation the programs keep (`lico archive`, its schedule and the SHA-256 it fingerprints with) is the component `lico-archive`, and the calendar conversion of a unix time (`civil`, `utc_offset`) is in `lico-util` (M28-P06b); 0.9.54: the processes a host starts for the programs it hosts (the spawner thread, the list of providers with their start times, the stop of a group) are the component `lico-procs` (M28-P06a); 0.9.53: the readers of the programs' own past records (one adapter for each of Claude Code, Codex and agy, the registry that picks one, the pieces of a long record, the deadline of a read and the lists of measured versions) are the component `lico-records` (M28-P05f); 0.9.52: what a saying is in a record of Claude Code or Codex (what a person typed against what a program wrote for them, the message of each program, the collector with its byte bound) is the component `lico-sayings`, and the time parser went down to `lico-util` (M28-P05e); 0.9.51: the reader of Claude's record (the conversation of a session turned into the text a receiver reads) is the component `lico-claude-record`, and the two `open` flags went down to `lico-util` (M28-P05d); 0.9.50: the store that agy keeps (the SQLite reader with its write-ahead log and the cursor files) is the component `lico-agy-store` (M28-P05c); 0.9.49: the text of what the programs say (the line reader, the marks, the leads and the cleaning and clipping of text) is the component `lico-text` (M28-P05b); 0.9.48: the zstd decoder of the compressed records is the component `lico-zstd` (M28-P05); 0.9.47: the pinned Bots (record, note, command request) are the component `lico-bots` (M28-P04); 0.9.46: the decision board (store, tool, telling rules) is the component `lico-board` (M28-P03); 0.9.45: the words search is the component `lico-search` (M28-P02); 0.9.44: the small shared leaves are the component `lico-util` (M28-P01); 0.9.43: the window is the crate `lico-gui`, the host the library `lico-host` and the program a thin third package (M26-P03); 0.9.42: the 800-line check counts `components/` and `tools/`, and the two component files that stood over it are split (M26-P02); 0.9.41: `fmindex` is the component `lico-fmindex 0.0.1`, and the identity of the build sees `components/` (M26-P01); 0.9.40: the Dashboard and the word search are a board (four tabs, columns, an accordion, round choices, drawn buttons) over the same text lines, on a host list that pages by a cursor and tells the open screen when the board changes (M27-P04c); 0.9.39: the browser icon shows its tab at once; 0.9.38: the project window, the Dashboard, the Bots tab and the one-step answer that can be changed (M27-P04); 0.9.37: decision cards that reach the agents (M27-P02); 0.9.36: the board and the project (M27-P01); 0.9.35: the tab of the active session stays in view when the order of the tabs changes (M25-P41); 0.9.34: the directory of a pinned Bot moves with its Bot (`lico bot move`, M25-P28d); 0.9.33: the conversations of this machine are searched by their words in a window (the sixth button of the bar) and by `lico find`, the title is judged with the folder, and a conversation record over 64 MiB is cut into pieces of 32 MiB of the record that the index holds one by one, so that a word said anywhere in a record of a gigabyte or more is found and a search reads only the piece the index names (M25-P28e); 0.9.32: a search of a pinned Bot finds words inside conversation records over 64 MiB, read as a stream inside the budget and the time of the call, and a unit of the index whose pages are not in memory is left to the warm-up (M25-P28c-5); 0.9.31: the conversations of a pinned Bot are in one index of the machine, made in the background from the text said in them, and a search reads only the ones that can hold every word, with the same answer (M25-P28c-4b); 0.9.30: the files of a pinned Bot are indexed in the background by an FM-index brought over from the owner's CBOT project, and a search reads only the files that can hold every word, with the same answer (M25-P28c-4a); 0.9.29: one global listener of slash commands asks a pinned Bot to bring its own note up to date, and `bot.refresh` is the same ask by the person's own word (M25-P28c-3); 0.9.28: a pinned Bot keeps one note of its own, the one thing it writes, through the actions `memory` and `remember` of the tool `bot` and `bot.memory` (M25-P28c-2); 0.9.27: a pinned Bot reads its folder and the conversations held in it, through `bot.find` and `bot.session` and the actions `find` and `chat` of the tool `bot`, and only reads (M25-P28c-1); 0.9.26: an agy session of the Bots place or of a pinned Bot has the tool `bot` through a small relay of the one executable and a key that reaches that one tool, so that it can pin itself after a yes (M25-P40); 0.9.25: an agy session of the Bots place or of a pinned Bot is told where it is, in a block of embedded context in front of the words of its first prompt, and the reader of the program's store cuts the note out of what the person said (M25-P39); 0.9.24: the agy picture of New Bot session makes a session of the Bots place, so that an agy tab has the pin switch (M25-P38); 0.9.23: a session of Codex or of agy is moved into the folder by a pin and back by an unpin, as one of Claude is, after the move was measured with the real programs (M25-P37 step S2); 0.9.22: the slide switch on the tab of a Bot pins and unpins it from the window, and the pinned Bots are the first tabs (M25-P37b); 0.9.21: a session that is there is pinned into the folder the person is in and unpinned back (M25-P37a); 0.9.20: a work directory can have a pinned Bot, a session with an address of its own that the host keeps alive and the memory guard never closes (M25-P28a); 0.9.19: a conversation that Codex will not resume still opens, disconnected, with what was said and the program's words, and the index keeps up to 100,000 records of a home (M25-P35); 0.9.18: the Chats list shows the Codex conversations that Codex compressed, and a click on one resumes it (M25-P34); 0.9.17: a conversation that began outside Lico goes on from the programs' own past records, read by one adapter for each program and refused by name when a version was not measured (M25-P20); 0.9.16: a conversation goes on in a new session of another program, and the strip says Reading, Continued or Not read (M25-P19); 0.9.15: the sub-agents of a conversation are a number on its card, not cards of their own (M25-P27); 0.9.14: the times of the lines on the screen are asked for first and at once, and the patch rises with every phase (M25-P33); 0.9.1: answers and peers begin folded, agy begins in auto, a Bot session, the `~` of an estimated time, accounts of agy chosen by a picture (M25); 0.9.0: agy is a session of Lico's over agy acp (its own transcript, approvals, resume, Send to and rooms; M25); 0.8.2: the transcript view (time, colours, whole-block select and fold, a file under the pointer opens), the theme button, the status at the bottom, the Directories menu (M24); 0.8.1: the one-touch window and every pane driven by an agent (M24); 0.8.0: the simple window, the browser bar, the search and the remembered pages (M22), the terminal tab (M23); 0.7.0: Moli is the engine of the tab and its frames are JPEG (M20); 0.6.2: stealth as the owner's option (M17-P12); 0.6.1: the page looks alive (M17-P11); 0.6.0: the memory guard (M19); 0.5.1: the engine installs itself (M17-P10); 0.5.0 was the first release with the browser tab (M17); 0.4.0 had the Local LLM session (M16)
        text = run(exe, env, "licenses").stdout
        assert "Permission is hereby granted, free of charge" in text and "THIRD-PARTY NOTICES" in text and len(text) > 100_000   # its own and every crate's, inside the file
        status = run(exe, env, "cred", "--data-dir", str(Path(directory) / "creds"), "status")
        assert status.returncode == 3 and json.loads(status.stdout)["keyring"] == "unavailable"   # a role of the same file, and it fails closed
        # the client finds no host, starts one itself with a state directory of its own, and shows the first view
        xvfb = Xvfb()
        client = None
        try:
            display_env = dict(env, DISPLAY=xvfb.display)
            client = subprocess.Popen([str(exe), "gui"], env=display_env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            ready = json.loads(client.stdout.readline())
            assert ready["ev"] == "ready"
            client.stdin.write("ui\n")
            client.stdin.flush()
            view = {}
            while view.get("ev") != "ui":                      # the window also prints `state` events
                view = json.loads(client.stdout.readline())
            assert view["rows"] == [] and view["header"] == "select a session"
            socket = Path(env["XDG_RUNTIME_DIR"]) / "lico" / "host.sock"
            assert socket.exists() and oct(socket.parent.stat().st_mode & 0o777) == "0o700"
            state = Path(directory) / "state" / "lico"
            assert state.is_dir() and oct(state.stat().st_mode & 0o777) == "0o700"
            pid = json.loads(run(exe, env, "--socket", str(socket), "status").stdout)["pid"]        # the command line answers from the same file
            # accounts and sessions are managed from the same command line, which finds the host by itself
            made = json.loads(run(exe, env, "account", "create", "--provider", "codex", "--label", "Work").stdout)
            account = made["account"]
            listed = json.loads(run(exe, env, "account", "list").stdout)
            assert [(a["account"], a["label"]) for a in listed["accounts"]] == [(account, "Work")]
            assert json.loads(run(exe, env, "account", "affected", account).stdout)["sessions"] == []
            assert run(exe, env, "account", "remove", account, "detach").returncode == 0
            assert json.loads(run(exe, env, "account", "list").stdout)["accounts"] == []
            # closing the window does not end the host: it was started in a session of its own
            client.stdin.write("quit\n")
            client.stdin.flush()
            client.wait(timeout=10)
            time.sleep(0.5)
            assert Path(f"/proc/{pid}").exists() and run(exe, env, "--socket", str(socket), "status").returncode == 0
            os.kill(pid, signal.SIGTERM)                       # the host this test started, by its own pid
            time.sleep(0.5)
            shutil.rmtree(env["XDG_RUNTIME_DIR"], ignore_errors=True)
        finally:
            if client and client.poll() is None:
                client.kill()
            xvfb.stop()


@pytest.mark.acceptance                                          # two clean release builds: a property of the build recipe, run by `pytest -m acceptance tests`
def test_a_clean_clone_builds_the_same_executable_twice_without_private_or_host_content():
    with private_dir() as directory:
        digests = []
        for number in (1, 2):
            clone = Path(directory) / f"clone-{number}-in-a-differently-named-place"
            subprocess.run(["git", "clone", "-q", "--no-hardlinks", str(REPO), str(clone)], check=True, capture_output=True)
            out = Path(directory) / f"out-{number}"
            env = {k: v for k, v in os.environ.items() if k != "CARGO_TARGET_DIR"}                  # its own target directory: never the shared one, whose binary other tests use
            env.update(CARGO_NET_OFFLINE="true", CARGO_HOME=str(REPO / "private" / "cargo-home"), CARGO_BUILD_JOBS="6")
            subprocess.run(["sh", str(clone / "src" / "host" / "hostd" / "build-release.sh"), str(out)], check=True, capture_output=True, env=env, timeout=1500)
            digests.append(hashlib.sha256((out / "lico").read_bytes()).hexdigest())
            assert (out / "lico.sha256").read_text().split()[0] == digests[-1]
            content = (out / "lico").read_bytes()
            for forbidden in (str(REPO).encode(), str(clone).encode(), str(Path.home()).encode(), str(REPO.parent).encode(), b"/private/"):
                assert forbidden not in content, forbidden       # nothing of where it was built (only LICENSE and NOTICES are compiled in besides the sources)
            shutil.rmtree(clone, ignore_errors=True)
            shutil.rmtree(out / "target", ignore_errors=True)
        assert digests[0] == digests[1], digests                # two builds, two places, one file


def test_every_bundled_dependency_has_its_license_notice():
    assert notices.problems() == []                              # each crate listed, each license one the project accepts, each attributable
    committed = (notices.HOSTD / "NOTICES.txt").read_text()
    assert committed == notices.build(), "NOTICES.txt is out of date: run `python -m lico_measure notices`"
    packages = notices.locked_packages()
    assert len(packages) > 50 and all(f"{n} {v} | " in committed for n, v in packages)
    text = subprocess.run([str(EXE), "licenses"], capture_output=True, text=True).stdout
    assert text.endswith(committed) and (REPO / "LICENSE").read_text() in text    # what the program prints is what is committed, after its own license
