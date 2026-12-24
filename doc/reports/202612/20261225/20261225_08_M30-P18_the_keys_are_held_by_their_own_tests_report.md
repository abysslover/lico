# M30-P18 Report: The keys are held by their own tests

- Status: done (2026-12-25, `lico 0.10.17`)
- Version: 1.0.1
- Plan: [M30-P18 plan](../../../plans/202612/20261225/20261225_07_M30-P18_the_keys_are_held_by_their_own_tests_plan.md) (1.0.1)
- Branch: `phase/M30-P18-the-keys-are-solid`
- Verdict: pending (nothing of the window changed; the measure log is the evidence)
- Published: 2026-12-25, pull request #58 (with the other of the two), `main` at `03fb4331`

## What a person sees

Nothing. No word of the command `lico cred` and no picture of the window changed. One answer of a bus that no service is known to send is refused where it was read without an end.

## What was asked, and what was found

The owner's word on the report of M30-P16: after the faster measure (M30-P17), go on with `lico-creds`. It is the component a secret passes through: the wire to the Secret Service of the desktop, the keyring, the list of references, the command. The measure of M30-P13 found it the weakest: its own tests noticed 10 of 102 small faults (0 of 18 in the command, 8 of 9 in the list, 2 of 61 in the wire, 0 of 14 in the keyring). It had two unit tests and three tests of the contract, all of values; nothing tested a call, an answer or the command, since each needs a bus and the command ends the process it runs in.

Two things were found by reading the sources for the tests, before any test ran:

- **A defect: an answer that was read without an end.** The reader of the wire took a structure without a member (`()`) as a value. A member of nothing takes no byte, so an array of such structures with a length that is not zero never reached its end: the reader made one empty value after the other and kept each. A service that sent it, by a fault or on purpose, would have held the command until the memory of the process was used up. No service is known to send it, and the Secret Service does not. The reader refuses the structure now by the word `empty struct`; the rule of the wire has no such structure.
- **A hazard for the measure.** The reading of an address (`%xx` as a byte) counted its place by hand (`i += 3`, `i += 1`). A small fault there (` += ` made ` -= `) reads the same bytes for ever while writing them out. It is written over the rest of the bytes now, with no place to count.

A third thing was found by the gate of this phase, and it is not of this component:

- **A test of the suite passed by the state of the tree, and fails on the tree as committed.** `tests/test_selection.py` asks what a change of `core.rs` selects in the real tree and expects the modules of the host that use the kernel. Since M30-P15 `core.rs` has a record, and a file with a record selects its own tests only when the tests of its component are as the last commit has them. M30-P15, M30-P16 and M30-P17 each changed tests of the kernel, so the gate, which runs before the commit, saw a kernel that was not held and the test passed; after the commit it was skipped by its receipt. This phase does not touch the kernel, and the test failed in the guard tests and in the gate. On a clean checkout it fails at the commits of `0.10.14`, `0.10.15` and `0.10.16` and passes at `0.10.13` (`clean_tree_894ae7a6.log`, `clean_tree_404982a0.log`, `clean_tree_p17.log`, `clean_tree_a7efc05c.log`).

## What was built

1. **A stand-in bus, written by its own hand** (`src/test_support.rs`, 231 lines). It writes every pad and every length of a message itself and reads a call by the fixed part of its header; it never uses the writer or the reader of the component, so a fault there is not repeated on the other side. On it, a stand-in Secret Service that answers the eight calls the keyring makes.
2. **The connection takes a stream.** `Conn::session()` reads the two variables of the environment and gives the stream to `Conn::over(stream)`; where the bus is found is a function of two values (`session_stream`); `Store::open()` gives its connection to `Store::over(conn)`. All three are private to the component: no name and no answer of the public API changed (`lico-creds 0.0.3`).
3. **31 more tests** (33 unit tests now, 2 before; the three of the contract are as they were):
   - the wire (`src/dbus_tests.rs`, 16, one of them moved out of the source file): each value as its bytes, each boundary, each refusal by its word, the address of a bus, where the bus is found, the greeting as its 128 bytes, a refused authentication, which answer ends a call, an error answer;
   - the keyring (`src/keyring_tests.rs`, 5): `get`, `set` and `delete` call by call against the stand-in service, the bytes of the stored item, each error by its name;
   - the command (`src/credcmd_tests.rs`, 10 and the entry they start): each test starts the test program again for the one test that runs the command, in a process whose bus address is a socket in the folder of the test and whose runtime folder is a folder that is not there, and judges the code it ended with and what it wrote: the usage, the list, the checks before the keyring, a stored secret and its metadata, the bounds of a secret, the broker, the helper, the removal, the state;
   - the list (`creds.rs`, 1 more): the lock is taken on its file as it stands.
5. **The test of the selection states both rules, whatever the tree.** With the record of `core.rs` out of the way a change of it selects the modules of the host that use the kernel, as it stated before; with the record held it builds the kernel and what depends on it and runs no test of a module of the host and no test that starts the host or the window. The rule of the record itself is tested on trees made for it (`tests/test_selection_solid.py`), as before. **The check before a publication runs the guard tests on the tree as committed**, which is the state no run looked at.
4. **A parameter that was never true is taken away** (`keyring::remote(error, locked_hint)`: `false` at each of its eight calls).

## The numbers

| | M30-P13 | Now | From |
|---|---|---|---|
| `credcmd.rs` | 0 of 18 | 18 of 18 | `measure_1.log` |
| `creds.rs` | 8 of 9 | 9 of 9 | `measure_1.log` |
| `dbus.rs` | 2 of 61 | 54 of 54 (1 by a test that did not end; 1 more did not build) | `measure_1.log` |
| `keyring.rs` | 0 of 14 | 5 of 5 | `measure_1.log` |
| Small faults noticed by the component's own tests | 10 of 102 (9.8 %) | 86 of 86 | `measure_1.log` |
| Source files that are solid | 0 of 4 | 4 of 4 | `measure_1.log` |
| Records of solid files in the tree | 73 | 77 | `solid list` |
| The tests of the component | 2 unit, 3 of the contract | 33 unit, 3 of the contract; 0.02 s | `unit_1.log` to `unit_6.log` |

- The four files were solid in the first caged measure that ran (66 s, 6 workers); no test was changed after a measure.
- There are 16 places fewer to change than in M30-P13, since the sources changed: nine in `keyring.rs` (eight were the `false` of the parameter taken away) and seven in `dbus.rs` (the reading of an address without a place to count, the test moved out of the file, against the lines added).
- The pinned number of records in `tests/test_selection_solid.py` goes from 73 to 77.

## Verification

- **The component's tests**: 33 unit tests and 3 of the contract pass, six runs in a row (`unit_1.log` to `unit_6.log`), and pass in every copy of the caged measure, twice.
- **The caged measure** (`measure_1.log`): 4 of 4 files solid, 86 of 86. In the cage no bus is named and the home is a scratch folder, so a test that reached for a bus of the machine would have failed there.
- **The guard tests, the receipts and the gate**: the first run found the test above (`guards_1.log`: 1 failed, 80 passed; `gate_1.log`: 1 failed of 924); the second, after the repair, is `guards_2.log`, `receipts_2.log` and `gate_2.log`. Their numbers are in the commit message and in the request for the publication.

## Mistakes, said as they are

- **`0.10.14` and `0.10.15` were published, and `0.10.16` was committed, with a test of the suite that fails on the tree as committed.** When `core.rs` got its record in M30-P15 it was not asked which tests of the suite ask the real tree about that file. The gate could not see it: it runs before the commit, on a tree whose kernel tests differed from the last commit each time. Nothing of the product was wrong, and what the selection did was right; the test stated the rule of a file without a record for a file that has one.
- **No run looked at the tree as committed.** The commit hook skips what has a receipt, and the build from two clean clones runs one test. The check before a publication runs the guard tests on the committed tree now (under a minute).
- **The first gate of this phase took 186.6 s** for 924 tests in 194 files (one file kept its receipt, so it was not judged as a cold run, whose limit is 180 s). The version line and the keys select nearly everything. The limit is not raised; it is said here since a cold run of the suite is that near to it.

## What was not run red

The defect was not shown by a run. A build without the refusal, given an array of empty structures with a length, reads without an end while asking for memory; a test of that would be a test that eats the memory of its machine when it fails. The refusal is tested where it cannot loop: the signature `()` alone is refused by its word. That the old reader loops is read from its code (the place in the message does not move for a member of nothing, and the loop ends when the place reaches the end), not measured.

## Limits

- **The stand-in is not a real Secret Service.** It answers what the tests tell it to. What the keyring of a desktop answers (a collection that is locked, a prompt) is stated here only as the answers the component must read, not as what a real service sends; that is seen when a person stores a key, as before.
- **The branches that ask whether the input or the output is a terminal are not run**: a test has no terminal. All 18 changes of the command were noticed, so those branches hold no place the measure changes; a fault of another kind in them would not be noticed.
- **One fault of the wire was noticed by a test that did not end.** The tool stopped it after 60 s and counts it apart; it does not say which of the 54 it was, nor whether it asked for memory while it ran (the cage holds a test program to 4 GiB). The aim that no small fault makes a test of this component loop was missed by that one.
- **The tests were written with the list of small faults at hand.** Each states a rule (a byte, a length, a word of refusal, a code the command ends with), but which rules were chosen follows what the measure changes. A fault of another kind (a wrong constant in a header the stand-in does not read, say) may pass.
- **An odd reading is left as it is**: `%+4` in an address is read as the byte 4, since the number reader of the language takes a sign. No address of a bus is written so.
- **The stand-in leaves a silent client after five seconds.** That bounds a faulty run only; no test that passes waits for it.

## Personal data and security

No endpoint and no stored user data changed. The component handles secrets; every value in the tests is made up, and the tests write only under the temporary folder of the run. No test reaches the session bus or the keyring of the machine: the tests of the wire and of the keyring speak over a pair of streams of their own, and the command runs in a process whose two variables the test set. What a secret may pass through is unchanged and is now stated by tests: it enters on standard input, is never an argument (`--secret` is refused by the usage), is not in the metadata, and leaves only on standard output to the caller that asked. Every source changed on purpose was built and run in the cage.

## Steps

| Step | What | State |
|---|---|---|
| S1 | The stream, the two `over`, the parameter, the reading of an address, the empty structure refused | done |
| S2 | The stand-in bus and the tests of the wire | done |
| S3 | The tests of the keyring | done |
| S4 | The tests of the command, in a process of its own | done |
| S5 | The caged measure: solid at the first run, nothing left unnoticed | done |
| S6 | Versions (`lico-creds 0.0.3`, `lico 0.10.17`), documents, gate (its first run found the test that passed by the state of the tree; repaired), commit | done |

## Next

The components M30-P13 measured below their whole, by the order of what they hold; the owner's check of M30 (G3) is open.
