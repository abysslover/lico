# M33-P28 Report: Keys Of The Keyring For The Sessions Of An Account

- Status: done (2026-12-28)
- Published: 2026-12-28, pull request #128, main at f4ec700d
- Version: 1.0.1
- Branch: `phase/M33-P28-keys-for-a-session`
- Release: none (the program is newer than the published `lico 0.10.99` and keeps its number: 0.11.0 is kept for Windows)

## Asked for

Scripts of the owner read their keys from the keyring of the system. In a session bound to an account they found no keyring, because such a session gets no bus of the person. The owner's rules: no key in the environment or in a plain file, only the keyring or the sign-in of a provider; Lico stores no value of its own; the scripts that exist work unchanged. The owner chose (card 23, A) two steps: first a way to the entries they pick, with a simple screen, then a screen to register and renew them. What is added to Lico for it is Rust.

## Built

- **The gate** (`components/creds/src/gate.rs`). A session is given the address of a bus on which one service stands, the Secret Service, and of it only the entries whose attribute `service` is a name the person allowed. An entry that is not allowed is in no list and is answered as one that is not there. Every call the gate does not name is refused: storing, changing, deleting, locking, unlocking, and all other services of the bus.
- **The door** (`components/host-guard/src/key_door.rs`). One socket for each account, in the private folder of the account. Behind each connection stands a process of the credential command; the host reads no entry.
- **The names** are kept with the account in `accounts.json`. The operations `account.keys` and `account.keys.set` are on the local socket only, never on the HTTP door.
- **The screen**: Accounts, the account, `Keyring` (`K`): the names, a filter, a click allows or takes away. `lico account keys ID [allow|refuse NAME]` does the same; `allow` is refused inside a session.
- Claude Code, Codex and agy are given the address when they start, only if their account may read something. A change after that acts at once.

## Found on the way

The `keyring` library of Python asks to unlock an entry before every reading, also when it is open. The first gate refused that, so the allowed entry could not be read either, while `secret-tool` worked. The gate now answers which entries are open already, and unlocks nothing. No test with a stand-in had shown it; the trial with the real library did.

## Limits

- This is no wall against a program that means harm. A session runs as the person, so a program that looks for the bus of the person by its known place can still reach it, and `accounts.json` can be edited. The gate keeps a session from being handed the whole keyring; a wall would need a sandbox.
- Entries without the attribute `service` cannot be chosen.
- The path of a socket may have 107 bytes. With a state folder whose path is very long the door does not open: the session starts without keys, and the log of the host says why.
- A session that was open before its account's first name must be opened again.
- The accounts whose sessions run on another computer have no such screen: this keyring is not there.
- A script that also looks for files under the home of the person (`~/.claude/skills/...`) finds the home of the account instead. That is not changed here.
- The real agy was not tried with the address of the gate: only a stand-in in its place. An agy account for which nothing is chosen starts as before.

## Checks

- The real keyring and the real `keyring` library of Python, in the sessions of a host of its own with stand-ins for the three programs: both entries of the allowed service found, an entry of another service not found, storing refused. `secret-tool` the same. No value was printed.
- Unit tests in Rust: the gate (9), the names (1), the words of the command (1), the door (3), the operations (4), the screen (4).
- The first run of the whole suite had three test files that failed: two new modules were not in the list of the tests, one test used a folder whose path was too long for a socket, and small changes in two files of the credentials went unnoticed. All were mended; the same 77 source files are held by the tests of their own component as before.
- A picture of the screen with made-up names, and a click that allowed one.
