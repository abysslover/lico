# lico-reach 0.0.1: the specification

**Purpose.** Whether a folder can be looked at without waiting for ever. A look at a folder of a network mount whose other side is gone neither fails nor comes back, and the thread that looked can be neither woken nor killed. Written in M31-P07w, after one such folder had stopped the whole host.

## Public API

| Name | Meaning |
|---|---|
| `answers(path, wait) -> bool` | At once `true` for a path of this machine. For a path that enters a network mount: whether the mount answers within `wait`, counted from the moment it was asked. |
| `is_dir(path, wait) -> Option<bool>` | Whether it is a folder; none when it does not answer. |
| `far(path) -> bool` | Whether the path enters a network mount. Nothing on the mount is touched. |
| `PATIENCE`, `GLANCE` | How long the host waits (3 s) and how long a window waits, whose own thread draws (250 ms). |
| `SILENT` | `folder_not_answering`, the refusal of an operation on such a folder. |

## Invariants

- **I1** No thread of the caller touches a network mount before the mount has answered. A path is followed name by name, its links read on local file systems only, against `/proc/self/mountinfo`.
- **I2** Only a program of its own looks (`/bin/sh` with `stat` and `ls`, standing in `/`, with no file of the caller's; the path is an argument and never a word of the script). So a silent mount holds up neither the caller nor its end.
- **I3** At most one such program for a mount is out. While it is out for longer than `wait`, every question about the mount is answered `false` at once; when it is back, the mount answers again.
- **I4** An answer holds for 200 ms. A mount that falls silent in that time can still hold the one thread that looks at it: callers hold no lock while they look.

Network mounts are the kinds that wait for another machine or program: `fuse*`, `nfs*`, `cifs`, `smb3`, `9p`, `afs`, `ceph`, `lustre`, `autofs` and the like. The root folder is never taken for one.

## Dependencies

`std` only (`depends = []`, `external = []`); at run time `/bin/sh`, `stat`, `ls` and `head`.

## Tests

`src/tests.rs` (the list of mounts, the way of a path, the one program and its silence with programs of the test's own), `tests/contract.rs` (the public names on this machine), and `tests/stage/tests/all/folders.rs` of the repository with a real mount that stops answering.

## Versioning

Another kind of file system in the list is a patch; another meaning of an answer is a minor.
