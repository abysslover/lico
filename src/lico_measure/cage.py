"""A cage for a program whose source was changed on purpose. The measure of `lico_measure.solid` builds and runs a component with one small fault in it,
and a fault in a check is exactly what lets a test do what the check was there to stop: remove a folder that is not its own, or send a signal to every
process of the person (`kill(-1)`). So nothing built from a changed source runs outside this cage:

  - it writes only under the folders named with `--write`, and to a few devices (Landlock; reading is not limited);
  - a signal, or a limit set on another process, reaches only the processes that were started inside the cage (seccomp asks this program, which
    answers by the line of parents of the target); a signal to all (`-1`) is refused; asking whether a process is there (signal 0) is allowed;
  - after `--limit` seconds everything started inside is ended, and when the program ends, what it left behind is ended too.

The cage does not make a process or network space of its own: this needs rights a person does not have on every machine. What it does not keep in: a
connection to a socket of the machine. The caller gives the program an environment that names no such socket (`solid._caged`).

  python cage.py [--write DIR]... [--limit SECONDS] -- PROGRAM [ARG...]

Ends as the program ended (128 + N for signal N); 124 when the limit ended it; 97, with a line that begins `cage:`, when the cage itself could not be
made or kept, in which case nothing the program printed says anything. Linux on x86_64, a kernel with Landlock (5.13) and seccomp notifications (5.5).
"""
import ctypes
import errno
import fcntl
import os
import platform
import select
import signal
import socket
import struct
import sys
import time

NO_END, BROKEN = 124, 97
ASKED = {"kill": 62, "tkill": 200, "tgkill": 234, "rt_sigqueueinfo": 129, "rt_tgsigqueueinfo": 297, "pidfd_send_signal": 424, "prlimit64": 302}   # x86_64
SIGNAL_AT = {"kill": 1, "tkill": 1, "tgkill": 2, "rt_sigqueueinfo": 1, "rt_tgsigqueueinfo": 2, "pidfd_send_signal": 1}          # which argument is the signal
DEVICES = ("/dev/null", "/dev/zero", "/dev/full", "/dev/tty", "/dev/ptmx", "/dev/random", "/dev/urandom")
DEVICE_FOLDERS = ("/dev/pts",)                                   # the far ends of the terminals a test opens
X86_64, NOTIFY, ALLOW, END_IT = 0xC000003E, 0x7FC00000, 0x7FFF0000, 0x80000000
RECEIVE, ANSWER, GO_ON = 0xC0502100, 0xC0182101, 1               # the two requests on the listener, and "let the call go on"
READ, FILE_RIGHTS = (1 << 0) | (1 << 2) | (1 << 3), (1 << 0) | (1 << 1) | (1 << 2) | (1 << 14)

libc = ctypes.CDLL(None, use_errno=True)
libc.syscall.restype = ctypes.c_long


def _call(what, number, *args):
    got = libc.syscall(ctypes.c_long(number), *args)
    if got < 0:
        raise OSError(ctypes.get_errno(), f"{what}: {os.strerror(ctypes.get_errno())}")
    return got


def only_write_under(folders):
    """From now on this process and what it starts write only under `folders` and to the devices; everything can be read and run."""
    version = _call("Landlock", 444, None, ctypes.c_size_t(0), ctypes.c_uint(1))
    every = (1 << {1: 13, 2: 14, 3: 15, 4: 15}.get(version, 16)) - 1
    rules = _call("Landlock", 444, struct.pack("Q", every), ctypes.c_size_t(8), ctypes.c_uint(0))

    def allow(path, rights):
        fd = os.open(path, os.O_PATH | os.O_CLOEXEC)
        try:
            _call(f"Landlock rule for {path}", 445, ctypes.c_int(rules), ctypes.c_int(1), struct.pack("=Qi", rights & every, fd), ctypes.c_uint(0))
        finally:
            os.close(fd)
    allow("/", READ)
    for folder in list(folders) + [d for d in DEVICE_FOLDERS if os.path.isdir(d)]:
        allow(folder, every)
    for device in DEVICES:
        if os.path.exists(device):
            allow(device, FILE_RIGHTS)
    _call("no new rights", 157, ctypes.c_int(38), ctypes.c_long(1), ctypes.c_long(0), ctypes.c_long(0), ctypes.c_long(0))
    _call("Landlock", 446, ctypes.c_int(rules), ctypes.c_uint(0))
    os.close(rules)


def ask_before_a_signal():
    """From now on this process and what it starts ask before each call of `ASKED`. Returns the descriptor the questions come on."""
    numbers = sorted(ASKED.values())
    step = lambda code, k, jt=0, jf=0: struct.pack("HBBI", code, jt, jf, k)
    program = [step(0x20, 4), step(0x15, X86_64, 1, 0), step(0x06, END_IT),          # a call of another machine kind ends the process
               step(0x20, 0), step(0x35, 0x40000000, 0, 1), step(0x06, END_IT)]      # (the x32 numbers too)
    program += [step(0x15, number, len(numbers) - i, 0) for i, number in enumerate(numbers)]
    program += [step(0x06, ALLOW), step(0x06, NOTIFY)]
    code = ctypes.create_string_buffer(b"".join(program))
    held = struct.pack("HxxxxxxP", len(program), ctypes.addressof(code))
    _call("no new rights", 157, ctypes.c_int(38), ctypes.c_long(1), ctypes.c_long(0), ctypes.c_long(0), ctypes.c_long(0))
    return _call("seccomp", 317, ctypes.c_uint(1), ctypes.c_uint(8), held)


def _stat(pid):
    """(parent, group) of a process or a thread, or None when it is not there."""
    try:
        with open(f"/proc/{pid}/stat") as f:
            fields = f.read().rsplit(")", 1)[1].split()
        return int(fields[1]), int(fields[2])
    except (OSError, IndexError, ValueError):
        return None


def inside(pid, keeper):
    """Was this process started inside the cage: is the keeper above it in the line of its parents (what loses its parent is given to the keeper)."""
    for _ in range(128):
        got = _stat(pid)
        if got is None or got[0] <= 0:
            return False
        if got[0] == keeper:
            return True
        pid = got[0]
    return False


def _all_inside(keeper):
    return [int(name) for name in os.listdir("/proc") if name.isdigit() and inside(int(name), keeper)]


def allowed(name, caller, args, keeper):
    """May the call go on. `args` are the six arguments as the kernel gives them."""
    target = ctypes.c_int32(args[0] & 0xFFFFFFFF).value
    if name in SIGNAL_AT and args[SIGNAL_AT[name]] & 0xFFFFFFFF == 0:
        return True                                              # no signal is sent: the question is whether the process is there
    if name == "pidfd_send_signal":
        try:
            with open(f"/proc/{caller}/fdinfo/{target}") as f:
                target = next(int(line.split()[1]) for line in f if line.startswith("Pid:"))
        except (OSError, StopIteration, ValueError, IndexError):
            return False
        return inside(target, keeper)
    if name == "kill" and target < -1:                           # a group: every process of it must be of the cage
        members = [int(n) for n in os.listdir("/proc") if n.isdigit() and (_stat(int(n)) or (0, 0))[1] == -target]
        return bool(members) and all(inside(m, keeper) for m in members)
    if target == 0:
        return name in ("kill", "prlimit64")                     # the caller's own group, or the caller itself
    return target > 0 and inside(target, keeper)


def _keep(listener, child, limit):
    """Answers the questions until the program ends or the limit does. Returns how the cage ends."""
    names, keeper = {number: name for name, number in ASKED.items()}, os.getpid()
    poll, until, ended = select.poll(), None if limit is None else time.monotonic() + limit, None
    poll.register(listener, select.POLLIN)
    while ended is None:
        if until is not None and time.monotonic() > until:
            return NO_END
        if poll.poll(100):
            asked = bytearray(80)
            try:
                fcntl.ioctl(listener, RECEIVE, asked)
            except OSError as e:
                if e.errno in (errno.ENOENT, errno.EINTR):       # the asker was ended meanwhile
                    continue
                raise
            ident, caller, _flags, number, _kind, _at, *args = struct.unpack("QIIiIQ6Q", asked)
            yes = allowed(names.get(number, ""), caller, args, keeper)
            try:
                fcntl.ioctl(listener, ANSWER, struct.pack("QqiI", ident, 0, 0 if yes else -errno.EPERM, GO_ON if yes else 0))
            except OSError as e:
                if e.errno != errno.ENOENT:
                    raise
        while ended is None:
            try:
                pid, status = os.waitpid(-1, os.WNOHANG)         # the keeper is given what loses its parent, and takes its end too
            except ChildProcessError:
                return BROKEN
            if pid == 0:
                break
            if pid == child:
                ended = os.waitstatus_to_exitcode(status)
    return 128 - ended if ended < 0 else ended


def _end_all(keeper):
    for _ in range(50):
        left = _all_inside(keeper)
        if not left:
            return
        for pid in left:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        time.sleep(0.02)
        try:
            while os.waitpid(-1, os.WNOHANG)[0]:
                pass
        except ChildProcessError:
            pass


def run(command, write=(), limit=None, env=None):
    """Runs `command` in the cage and returns how it ended (see the head of this file). Call from a process with one thread."""
    if platform.machine() != "x86_64" or not sys.platform.startswith("linux"):
        raise OSError("the cage knows Linux on x86_64 only")
    _call("the keeper takes what loses its parent", 157, ctypes.c_int(36), ctypes.c_long(1), ctypes.c_long(0), ctypes.c_long(0), ctypes.c_long(0))
    ours, theirs = socket.socketpair()
    child = os.fork()
    if child == 0:
        try:
            ours.close()
            os.setsid()                                          # a signal to "my group" stays in the cage
            _call("end with the keeper", 157, ctypes.c_int(1), ctypes.c_long(signal.SIGKILL), ctypes.c_long(0), ctypes.c_long(0), ctypes.c_long(0))
            only_write_under(write)
            listener = ask_before_a_signal()
            socket.send_fds(theirs, [b"l"], [listener])
            os.close(listener)
            os.execvpe(command[0], command, os.environ if env is None else env)
        except BaseException as e:
            try:
                os.write(2, f"cage: {e}\n".encode())
                theirs.send(f"cage: {e}".encode()[:400])
            finally:
                os._exit(BROKEN)
    theirs.close()
    said, fds, _, _ = socket.recv_fds(ours, 512, 1)
    ours.close()
    if not fds:
        os.waitpid(child, 0)
        raise OSError(said.decode(errors="replace") or "cage: the program was not started")
    try:
        return _keep(fds[0], child, limit)
    finally:
        _end_all(os.getpid())
        os.close(fds[0])


def main(argv=None):
    args = list(sys.argv[1:] if argv is None else argv)
    write, limit = [], None
    while args and args[0] != "--":
        if args[0] == "--write" and len(args) > 1:
            write.append(args[1])
        elif args[0] == "--limit" and len(args) > 1:
            limit = float(args[1])
        else:
            break
        del args[:2]
    if not args or args[0] != "--" or len(args) < 2:
        print(__doc__)
        return 2
    try:
        return run(args[1:], write, limit)
    except Exception as e:
        print(f"cage: {str(e).removeprefix('cage: ')}", file=sys.stderr, flush=True)
        return BROKEN


if __name__ == "__main__":
    sys.exit(main())
