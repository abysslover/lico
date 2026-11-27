# M25-P25 Plan: The State Of A Login Is A Key (Green When Signed In, Red When Lost), In The List Of Accounts And In The Strip Of The Session; The Place Of A Bot Session Is Said Once

- Status: done (2026-11-28; steps 1-6 done, 17 mutants killed, the changed-files suite 340 passed); the owner's answers of 2026-11-28 (below) are the approval of the work; the branch prefix `phase/M25-P25-` was approved by the owner's yes to the question on it ("허가 (Recommended)")
- Version: 1.0.1 (this document's own version; the product is `0.9.1`, this phase changes no product version, the next release is `0.9.2` when the owner asks)
- Branch: `phase/M25-P25-signed-in-key-and-one-bots-place` from `e348810` (the tip of M25-P24; local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P23](../20261127/20261127_12_M25-P23_sign_in_when_the_login_fails_plan.md), whose plan step 6 (two sentences for the window) and its open questions the owner answered as below.

## The owner's words (2026-11-28)

On the sentences proposed for P23 (`Signed out. Sign in again.` on the sign-in screen and `Not signed in. Sign in with the claude program in a terminal.` in the status line of a session on the person's own login): "로그인 화면 문구 보다는 로그인 된 아이콘 이런 걸 더 선호함.." (I prefer an icon of being signed in to words on the sign-in screen.) On resending the failed input after a sign-in: "실패한 입력을 로그인 뒤 다시 보내지 않아도 됨. 기본값 유지" (no need to resend; keep the default). On the account found signed out without a failed turn: "실패한 턴 없이 로그아웃된 계정 표시" (show it). On the two lines that say the place of a Bot session: "Bots 줄 중복은 하나만" (the Bots line only once).

## What this means

1. **No new words.** The two sentences of P23 are not written; the sign-in screen and the status line of a native session keep what they say. The state of a login is told by a picture, the key the window already has (`Icon::Key`).
2. **A key for each state that is known:** red = the login is lost (as in P23b), **green = signed in** (the host's `signed_in` is true), nothing when the state is not known (`signed_in` null: never asked, or the provider's program could not say) and nothing for a session that has no account of Lico's (the person's own login `native-claude` / `native-codex`, an agy session on its own home, a local model).
3. **Where:** on the card of each account in `Accounts` (the red one opens the sign-in, as before; the green one is part of the card, a click on it does what a click on the card does) and **in the strip of the session in front, before the provider and the account** (the strip of the status at the bottom: this closes the gap "an account found signed out without a failed turn is not told in the strip"; the red key there opens the sign-in of that account and Esc or a success returns to the session, as a click on the key anywhere). The cards of `Chats` keep the red key only: a green key on every card would only be noise.
4. **The place of a Bot session once.** The strip says `Bots  lico://bots` (cut in the middle when the strip is short) and the path bar under it says `lico://bots`. When the path bar is not on a folder (the left side shows Bots, or is hidden: it has no selection to say) it says the same, so the strip leaves its copy out; when the left shows a folder the path bar says that folder and the strip's place is the only thing that says the session has none, so it stays. A Bot session on an ssh host keeps its `Bots [ssh:HOST]` (the path bar does not say the host). The rule does not depend on the pointer, so nothing in the strip comes and goes as the pointer moves over the list.

## Steps

1. [x] `gui/signin_ui.rs`: the set of accounts the host says are signed in (`signed_in` true) next to the signed-out one; the pure `mark_of` (lost, signed in, none) and `App::signin_mark(account)`; unit tests (a native account, an empty account, a lost account that the host still says signed in because a turn failed, unknown).
2. [x] `gui/account_cards.rs`: `AcctCard.signed_in`; the green key at the right end of the card (the lost one's place), the width the card wants; a click on the green key is a click on the card (it opens the account's page; only the red key opens the sign-in); unit tests.
3. [x] `gui/telemetry.rs`: the key at the left of the strip (the room it takes is taken from what the state part may use); the red key is a click target `Action::SignIn`; the state dump `telemetry` has `key` (`lost`, `in`, or empty) and `key_rect`.
4. [x] the place of a Bot session once (`pathbar.rs` says whether the bar is on a folder; `telemetry.rs` leaves the place out when the bar says it too); the state dump's `cwd_text` is empty and `cwd_rect` is null when it was left out.
5. [x] window tests (`tests/test_signed_in_key_window.py`): a signed-in account has the green key in the list of accounts and in the strip of its session; a signed-out account found by the host (no failed turn) has the red key in both, and a click on the one in the strip opens its sign-in; no key for a native session; the Bot place once (left on Bots: only the path bar says it; left on a folder: the strip says it); the existing test of the Bot telemetry is changed to this; pictures looked at.
6. [x] mutation checks, the guide, the CHANGELOG, the changed-files suite, the commit (after the owner's yes on the prefix), `~/bin/lico` rebuilt.

## What was found and done at the end

- 17 single-edit mutants (the mark table, the key's colours and place, the click targets, the place rule, the strip's width) all killed; one survivor (an empty account id having a key) was killed by an added case.
- The first run of the changed-files suite had one red test: `tests/test_status_at_bottom_window.py` (M24-P11f) said that the strip keeps the folder's room for a session with no folder, which is what this phase changes on purpose (the place of a Bot session is said once). The test now says the new rule: the path bar says `lico://bots` and the strip has no copy of it. After that the suite passed: 340 tests in 96 files, 166.3 s. The build of the first run peaked at 2269.9 MiB, over the 1536 MiB bound (the volatility already noted: 1.3-2.3 GiB on the same sources); the second run did not build (the same sources), so its 83 MiB says nothing; the limit is not raised.

## Not done, by the owner's choice

- The two sentences of P23 step 6 (the sign-in screen's first line and the native session's line): the owner prefers pictures. Nothing says `Signed out.` anywhere.
- Resending the input of a failed turn after a sign-in (D6 stays: no).
