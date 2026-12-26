# M31-P12 Report: Running Programs Go On Through a New Version of Lico

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #92, main at b64504be
- Version: 1.0.1
- Plan: [M31-P12 plan](../../../plans/202612/20261226/20261226_31_M31-P12_running_programs_go_on_plan.md) (1.0.0)
- Branch: `phase/M31-P12-programs-go-on`
- Verdict: pending (the owner's try, with the version after this one)

## What a person sees

- A new version is taken on by closing the window and opening it again. Claude, Codex, agy and the shells of the terminals run on; a turn is not cut, and an approval that waited still waits.
- One line says it: `Updated the host (new build X, was Y); 3 sessions go on.` A session that had to be started again is counted there.
- The window does not wait for running turns any more. Only a sign-in that runs holds the change back.

## How

The host replaces its own program in place. The process stays, and with it its children, their pipes, the terminals, the socket and the port of the tool connection. What it held in memory goes over in memory and in no file.

## Measured

- The time without an answer: 7 ms with three Codex sessions, one in a turn and one with an approval that waits; 125 to 171 ms with a Claude session, an agy session and a terminal. The question to the new program whether it can take over takes 0.8 seconds; the host answers all the while.
- Found by this measure and repaired: the change waited up to one second for a pause of the host's own housekeeping.

## Limits

- The change from 0.10.66 to 0.10.67 still starts every session again: the older host does not know the new way.
- A program that stops in the middle of a line for three seconds is started again.
- The browser of Lico, the virtual screens and the sessions of a local model begin anew.
- A tool call that is open during the change for longer than two seconds loses its answer.

## Test

- The tests that this change touches, as the gate chose them: 973 tests in 196 files. Two failed in the first run, both on a rule of the project (how a test makes a program file, and how far a version may rise), and were repaired; the second run passed the 173 tests in 36 files that the repair touches, and the other results stood. Every receipt matches its inputs. The unit tests of the window (816), of the host (453) and of the kernel (175) passed.
- New tests with a real host, a real window and stand-in programs: three Codex sessions with a turn and an approval; Claude, agy, a terminal and the tool connection through two changes; a program that stops in the middle of a line; two windows at once; an open window beside the change; every refusal. The providers' real programs were not used.
