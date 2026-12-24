# M30-P18 Plan: The keys are held by their own tests

- Status: done (2026-12-25, `lico 0.10.17`)
- Version: 1.0.1
- Branch: `phase/M30-P18-the-keys-are-solid`
- Base: `phase/M30-P17-the-measure-is-paid-once` (`lico 0.10.16`)
- Target release: `0.10.17`
- Approved: the owner's word of 2026-12-25 on the report of M30-P16: after the faster measure (M30-P17), go on with `lico-creds`.

## Problem

`lico-creds` is where a secret passes: it talks to the Secret Service of the desktop over the session bus, keeps the list of references, and is the command `lico cred`. The measure of M30-P13 found that its own tests notice 10 of 102 small faults: 0 of 18 in the command, 2 of 61 in the wire, 0 of 14 in the keyring, 8 of 9 in the list. Its three tests of the contract are of values (a signature, a wipe, the code of an error); nothing tests a call, an answer or the command. It is the weakest of the components, and the one where a fault costs most.

The reason is that everything else needs a bus: the connection reads two variables of the environment and connects, and the command ends the process it runs in.

## Design

1. **A stand-in bus, written by its own hand.** A test file of the component (`src/test_support.rs`) speaks the wire from its own bytes: every pad and every length is written out there, and it reads a call by the fixed part of its header. It never uses the writer or the reader it stands opposite to, so a fault there is not repeated on the other side. It serves one connection and leaves a client that is silent for five seconds, so a client that waits for more than it was sent ends at once and not at its own ten seconds.
2. **The wire is tested as bytes.** What a value is written as, at which boundary, with which length; what is read from which bytes; what is refused and by which word (a short message, an array longer than the message, a signature that does not close, values nested deeper than sixteen); the greeting as its 128 bytes.
3. **The connection takes a stream.** `Conn::session()` reads the environment and gives the stream to `Conn::over(stream)`, private to the component; where the bus is found is a function of two values (`session_stream`). `Store::open()` gives its connection to `Store::over(conn)`. The tests of the keyring run against the stand-in at the other end of a pair of streams.
4. **The command runs in a process of its own.** A test starts the test program again for the one test that runs the command, with its arguments in a variable, and judges the code it ended with and what it wrote. The environment of that process is set by the test: the address of the bus is a socket in the folder of the test (a stand-in service, or nothing), and the runtime folder is a folder that is not there.
5. **A parameter that was never true is taken away** (`keyring::remote(error, locked_hint)`: `false` at each of its eight calls).

## What no test does

- **No test reaches a bus or a keyring of the machine.** A test that reads the environment runs in a process whose two variables the test set; no test calls `Conn::session()`, `Store::open()` or the command in its own process. In the cage of the measure neither variable names a real place either.
- **No real secret is used**: every value is made up and says so.
- **No test makes a loop that asks for memory without end under a fault.** Where the reading of an address counted its place by hand, a small fault made it read the same bytes for ever while writing; that function is written without a place to count before it is tested.

## Steps

- S1 the small changes of the sources: the stream, the two `over`, the parameter, the reading of an address.
- S2 the stand-in bus and the tests of the wire.
- S3 the tests of the keyring.
- S4 the tests of the command, in a process of its own.
- S5 the caged measure; what is left unnoticed is read and either tested or said.
- S6 versions (`lico-creds 0.0.3`), documents, gate, commit.

## Acceptance

| Criterion | Checked by |
|---|---|
| The four source files of `lico-creds` are solid | the caged measure, its log |
| No test reaches a bus of the machine | the tests pass in the cage, where no bus is named; the environment of each child is set in one function |
| The tests of the component stay inside its budget (30 s, 256 MiB) | `cargo xtask test lico-creds --record` |
| No ratchet raised, no file over 800 lines, the gate inside its limits | the guard tests, the gate log |

## Personal data and security

No endpoint and no stored user data change. The component handles secrets; the tests use made-up values and a stand-in service, and write only under the temporary folder of the run. What a secret may pass through is unchanged: standard input in, the bus to the local service, standard output to the caller that asked. Rules that apply (S-rules of the conventions): a secret is never an argument, never in a file and never in a log; each is stated by a test here (the secret on standard input, the metadata without it, the usage that refuses `--secret`).

## Manual inspection

Nothing a person sees changes. The measure log is the thing to look at.
