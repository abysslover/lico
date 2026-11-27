# M25-P23 Plan — A Failed Login Is Said As A Failed Login, And The Window Goes To The Account's Sign-In And Back

- Status: draft (2026-11-27), written from the owner's words below; nothing is built yet and the prefix `phase/M25-P23-` needs the owner's yes before the first commit
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version, the next release is `0.9.2` when the owner asks)
- Branch: `phase/M25-P23-sign-in-when-the-login-fails` from the tip of the phase branch that is current when P19 is done
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- The owner's words (2026-11-27), after the report that the account `claude_initial` of Claude-Left and Claude-Right was signed out and that Lico showed `[turn failed] success`: "사용자 관점에서 생각해 보면 1.이 맞다고 생각함. 다만 실패를 했을 때 실패 메세지인데 성공을 했다? 이런 뉘앙스의 오류가 나왔음. 그렇게 되지 않고, 가령 연결된 account 로그인 화면 쪽으로 바로 전환하는 게 나을 것 같음. 끝나면 다시 그 세션으로 돌아오고.." ("1." = sign in the Lico account itself, so that the conversation goes on in it; a failure must not read like a success, and the window should go straight to the sign-in screen of the connected account and come back to the session when it is done.)

## What was measured (2026-11-27, a Claude program with an empty private home, no account, no cost)

A turn of a signed-out Claude program prints, in stream-json order:

1. an `assistant` message with `"error": "authentication_failed"` and `"is_api_error_message": true`, whose text is `Not logged in ... Please run /login` (the signed-in-but-expired login says `Failed to authenticate: this login reached its time limit ...`);
2. a `result` with `"is_error": true`, `"subtype": "success"`, `"api_error_status": null`, `"terminal_reason": "api_error"` and the same text in `result`.

So `subtype` says `success` while the turn failed, and `api_error_status` is empty: the host's rule of today (`claude.rs`: an account issue only from `system api_retry` or from `api_error_status` 401/403/402/429) sees nothing, and the note is `[turn failed] success`. The signal that exists is the `error` field of the assistant message (the same names as `ACCOUNT_ISSUES`) and `terminal_reason`.

## What the owner will be able to do

1. A turn that fails because the login is bad says so: the line is `[account issue] authentication_failed` and `[turn failed]` names the reason (`authentication_failed`), never `success`; the status line says `account issue: authentication_failed` as it already does for the other issues.
2. The window, when the session in front has just got that issue, opens the **sign-in screen of the account the session is bound to** (the screen of M25-P13, the same pictures, the same one-time code), without a menu to find. When the sign-in succeeds the screen closes and **the person is back in that session** (not on the Actions list). Escape on the screen goes back to the session as well, and the window does not open it again for the same failure.
3. After a sign-in the account's issue is cleared on every session of that account, and the next input of the session goes through. Whether the **running** program picks the new login up by itself is measured first (a real turn, the owner's gate G3); if it does not, the host starts the session's program again on the same conversation after the sign-in and says so in a line.

## Decisions (the lead's defaults; the owner may change any)

- **D1 What counts as a failed login (host).** An `assistant` message of Claude with `error` in `ACCOUNT_ISSUES` sets `account_issue` at once and writes `[account issue] <name>`; a `result` that is an error with `terminal_reason` `api_error` and no issue of its own takes the issue the assistant message gave. `[turn failed]` names the issue when there is one, else the `subtype`; an error result whose `subtype` is `success` and which has no issue is written `[turn failed] error`, so that the word `success` never stands against a failed turn. The text the program printed (`Not logged in ...`) stays in the record as the agent's own words, as today.
- **D2 Codex and agy.** The same rule is written for them only when their failure is **measured** in the same way (a private empty home, no account); until then the host keeps what it does for them and the plan says so. The window part works for any provider whose session has the issue and an account of Lico.
- **D3 A session with no Lico account (the person's own login, `native-claude`).** Lico never reads or writes a provider's login files and does not sign the person's own home in. The window shows the reason in the status line and does **not** open a screen; the one-line sentence that tells the person where to sign in is a window word and is shown to the owner first (D5).
- **D4 Opened once per failure.** The screen opens when the issue **changes** from none to `authentication_failed` for the session in front, or when the person switches to a session that has the issue and the screen has not been shown for it; Escape, a success or a different session marks it as shown. A later failure after a success opens it again.
- **D5 The words.** The screen is the existing one; the only new window word is one sentence on the sign-in screen when it was opened by a failure (and the line of D3). Both are shown to the owner word for word on the dashboard before they are written.
- **D6 Resending.** The input that failed is **not** sent again by the host (it could be sent twice, and the person may have changed their mind); after the sign-in the person sends again. If the owner wants it sent again by itself, that is a later step.

## Steps

**P23a — the host:** 1. [ ] the rule of D1 as a pure function of the message (unit tests with the two measured messages, the expired-login text, a normal error, a normal success), in `claude.rs`; 2. [ ] the double (`src/host/adapters/claude/simulator.py`) gets a mode that answers a turn the way the measured program does (the assistant message with `error`, then the error result with `subtype` `success`); 3. [ ] host tests: the issue is set, the note names it, a later good turn clears it, a sign-in of the account clears it on every session of that account; 4. [ ] the measurement of G3 (does the running program take a new login): by hand with the owner's account once they have signed in, or the restart of D3's third item.

**P23b — the window:** 5. [ ] open the sign-in screen of the session's account on the issue and return to the session (`panel.rs` `panel_tick`/`start_login`: a field that says where to return to, as `p.form` does for the wizard); 6. [ ] the sentence and the line of D3 after the owner has confirmed them; 7. [ ] window tests with the doubles (failure opens the screen, success returns to the session, Escape returns and does not reopen, a native session opens nothing), screenshots looked at, the guide and the CHANGELOG, mutation checks.

## Questions for the owner

- After a sign-in, should the question that failed be sent again by itself (D6 says no)?
- For a session on your own login (`native-claude`), is the status line enough (D3), or should the window say in a sentence where to sign in?
