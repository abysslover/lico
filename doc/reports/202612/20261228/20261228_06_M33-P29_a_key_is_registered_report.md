# M33-P29 Report: A Key Is Registered And Renewed In The Window

- Status: done (2026-12-28)
- Published: 2026-12-28, pull request #129, main at 7bc87053
- Version: 1.0.1
- Branch: `phase/M33-P29-register-keys`
- Release: none (the program is newer than the published `lico 0.10.99` and keeps its number: 0.11.0 is kept for Windows)

## Asked for

The second of the two steps of card 23 (the owner's answer A of 2026-12-28): a screen to register, renew and check the keys of the keyring. On the same day the owner had a report sent on: the pictures of a decision card were not seen on the Dashboard.

## Built

- **The screen.** Accounts, the account, `Keyring`, `Add or renew a key...` (Tab): the service, whose key it is (each with the day of its last change), and the key. A new name is typed in the first two steps.
- **The way of the key.** It is taken from the clipboard at Enter, trimmed, given on the standard input of the credential command by the window itself, and wiped; then the clipboard is emptied. It is not typed (what stands in an input line is on the screen and may be kept), not shown, no argument of a command, and the host does not get it.
- **The commands** `entries` and `put` of `lico-cred`. An entry that is there is renewed in place; of two entries with the same names neither is touched. A new entry carries what those of Python's `keyring` carry, so the same tools find it.
- **The operation** `account.keys.entries`, on the local socket only, and `lico account keys ID entries NAME`.
- **A picture named alone in a decision card.** A name without a folder is looked for in the project and then in the folders the card names.

## Found on the way

- The operation was not in the host's list of names, so the window could not read the entries; the unit tests asked the module and passed. The trial with a real keyring showed it, and a test holds the list now.
- Ten small changes in the gate of M33-P28 went unnoticed by its tests. Tests were added and two places made simpler; the gate is the 78th source file that is held by the tests of its own component.
- One of 1,099 tests of the first whole run failed: the folder of a test was removed while its host was still ending and wrote into it. It did not come again in 126 runs of that test nor in 14 of its file. The test tool sent the signal and did not wait; it waits for the hosts it started now, and the whole suite was run again.

## The pictures of the cards

Card 25 named the folder in one sentence and the files alone below it: no link was found, and this is mended. Card 26 named whole paths. With its words, the same files and a window of the size, letters and theme of the owner's, the pictures come up in the question and on the Dashboard, so what the owner saw there is not explained. In a small window the background of a card is shown in parts, and the paths may stand behind `Read on`.

## Limits

- "Check" says whose entries there are and when they changed. Whether the server still takes a key is not asked.
- A manager of clipboards that keeps a history keeps the key too; Lico empties the clipboard only.
- Entries without a user name are not listed on the screen.
- The accounts whose sessions run on another computer have no such screen.

## Checks

- A real `gnome-keyring-daemon` of its own, on a bus of its own, with made-up values: a key added and renewed through the window, read back with `secret-tool`, one entry after two times, another entry untouched, the clipboard empty, an empty clipboard refused, and the value in no answer of the host and in no file of its state folder. The owner's keyring was not used.
- Unit tests in Rust: the screen, the operations, the store, the command, the gate, the names of a card.
