# The Past Records Of The Three Programs On This Machine: A Structure-Only Survey

- Version: 1.4.1 (this document's own version)
- Taken: 2026-11-28, by `python -m lico_measure.record_survey` and `python -m lico_measure.record_survey --versions` (read-only; the output stays in `private/`). The script is in the history only since M33-P26 (last in commit `a8e218b9`)
- Phase: [M25-P20](plans/202611/20261128/20261128_11_M25-P20_records_of_the_programs_own_files_plan.md)

**What is in this note and what is not.** The names of the keys, the JSON types of their values, the short enum-like values of a few discriminating keys (`type`, `role`, `kind`, `source`, `status`, `phase`, ...), the version strings and the counts. No message text, no path of a person, no name of a project, no number of a conversation. A string that is not an enum word or a version is counted as a string and nothing more.

**How it was sampled.** Counting the files: every file. Shape: 60 files of each kind, evenly spaced through the sorted names plus the newest five, the first 60 and the last 60 lines of each (a file over 8 MiB: its first and last 2 MiB). Versions: every Claude record and every plain Codex record by the version strings in its first and last 64 lines; a compressed Codex record by its first 64 lines. A sample can miss a rare layout; `lico records check` (M25-P20, step 7) reads every conversation through the adapters and is the full proof.

## Claude (`~/.claude/projects/<folder>/<session>.jsonl`)

- **2,258 `.jsonl` records**, 31,970 MiB, one JSON object a line: **114 are conversations** (`<id>.jsonl` directly in a project folder) and 2,144 are the records of sub-agents and other side records below them (the Chats list and the adapters read the 114). Also 2,147 small `.json` files, 550 `.md`, 288 `.txt` (not conversations).
- Sample: 65 files, 6,611 lines, **0 unreadable**.
- **24 version strings**, files by version: `2.1.231` 2, `2.1.232` 11, `2.1.241` 3, `2.1.296` 307, `2.1.309` 134, `2.1.310` 30, `2.1.311` 5, `2.1.312` 14, `2.1.314` 122, `2.1.316` 53, `2.1.317` 9, `2.1.318` 2, `2.1.319` 51, `2.1.321` 1, `2.1.322` 66, `2.1.323` 9, `2.1.325` 8, `2.1.326` 25, `2.1.327` 1, `2.1.328` 2, `2.1.329` 1, `2.1.330` 1,392, `2.1.331` 14, `2.1.332` 1; 10 records hold no version (no message in them). 15 records hold two versions.
- Line kinds (`type`): `assistant`, `user`, `attachment` (about half of all lines), `api-request`, `api-request-blob`, `api-request-shape`, `system` (`subtype`: `turn_duration`, `stop_hook_summary`, `local_command`, `compact_boundary`, `away_summary`), `file-history-snapshot`, `ai-title`, `custom-title`, `agent-name`, `last-prompt`, `mode`, `cost-state`, `atis-latch`.
- A message line holds `type`, `uuid`, `parentUuid`, `sessionId`, `timestamp` (ISO 8601 string), `version`, `cwd`, `gitBranch`, `isSidechain`, and `message` with `role` (`user`, `assistant`, `system`) and `content` (a string, or a list of blocks of `type` `text`, `thinking`, `tool_use`, `tool_result`, `tool_addition`).
- **Verdict: readable as it is.**

## Codex (`~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl[.zst]`)

- **2,427 records**: 62 plain `.jsonl` (905 MiB, 2026-11-04 to 2026-11-28) and **2,365 `.jsonl.zst`** (17,571 MiB, 2026-08-31 to 2026-11-03). `archived_sessions/` is empty.
- Sample: 61 plain files (4,140 lines) and 25 compressed (1,755 lines): **25 of 25 compressed files decode** with the system `zstd`; **0 unreadable lines**.
- **28 distinct version strings** in `payload.cli_version` (9 in the plain records and 24 in the compressed ones, 5 in both; the 33 is the sum of the two lists); plain: `0.153.4`, `0.154.0`, `0.156.0`, `0.163.0`, `0.166.0` 6, `0.167.0` 33, `0.167.1` 2, `0.169.0` 14, `0.172.0` 3; compressed: `0.151.0` 17, `0.151.0-alpha.7.2` 3, `0.152.0` 43, `0.152.1` 7, `0.153.1` 44, `0.153.2` 4, `0.153.3` 12, `0.153.4` 121, `0.154.0` 9, `0.155.0` 4, `0.155.0-alpha.2.6` 18, `0.156.0` 10, `0.157.1` 1, `0.159.0` 423, `0.159.3` 11, `0.160.0` 1, `0.160.1` 17, `0.161.0` 44, `0.162.0` 8, `0.162.1` 194, `0.163.0` 1,279, `0.164.0` 31, `0.165.0` 65, `0.166.0` 8. 9 records hold two versions.
- Every line holds `timestamp`, `type`, `payload` and `ordinal` (and some `metadata`). `type`: `session_meta`, `turn_context`, `response_item`, `event_msg`, `compacted`, `token_usage_record`, `world_state`, `inter_agent_communication_metadata`.
- `response_item` payload types: `message` (`role` `user`, `assistant`, `developer`; content blocks `input_text`, `output_text`, `encrypted_content`, `input_image`), `reasoning`, `function_call`, `function_call_output`, `custom_tool_call`, `custom_tool_call_output`, `compaction`, `additional_tools`. `event_msg` payload types: `item_completed` (`item.type`: `UserMessage`, `AgentMessage`, `Reasoning`, `CommandExecution`, `FileChange`, `McpToolCall`, `SubAgentActivity`, ...), `agent_message`, `task_started`, `task_complete`, `token_count`, `thread_settings_applied`, `configuration_update`.
- **Verdict: plain: readable as it is. Compressed: readable with a decoder of our own** (decision: dashboard card OD-177, answer A: a small zstd decoder in the host, no new dependency).
- **The Chats list** (`lico records chats codex`, M25-P34, 2026-12-01; counts only): 1,693 cards and 744 sub-agent records, 2,437 records in all, none left out of the index (its cap is 2,500); before M25-P34 the list showed the 62 plain records only. The first listing, which opens the head of every record (the first 512 KiB decoded of each compressed one), took 3.8 s on one thread.
- **The model provider of a record** (`payload.model_provider` of the first line, counted by structure only, 2026-12-01, M25-P35): **330 of the 2,437 records name `cohort-openai-https`** (made by the Codex of a review tool, `originator` `tri_cohort_visual_review`) and the rest name `openai`. The installed Codex (0.172.0) reads such a record and then **refuses `thread/resume`** with `modelProviderNotConfigured` because its `config.toml` has no such provider; the host now says so in the tab instead of waiting. The first question of these records carries images (one line of several MiB, past the 512 KiB the head of a card reads), so their cards keep the fallback title.

## agy (`~/.gemini/antigravity-cli`)

- **1,969 conversation stores** `conversations/<id>.db` (SQLite, 44.2 GB = 41.1 GiB, 2026-10-14 to 2026-11-28), two of them with a `-wal` file now. `user_version` 1 in all 42 sampled; **the same 7 tables** with the same columns in all 17 sampled stores: `battle_mode_infos`, `executor_metadata`, `gen_metadata`, `parent_references`, `steps` (`idx`, `step_type`, `status`, `has_subtrajectory`, `metadata`, `error_details`, `permissions`, `task_details`, `render_info`, `step_payload`, `step_format`), `trajectory_meta` (`trajectory_id`, `cascade_id`, `trajectory_type`, `source`), `trajectory_metadata_blob`. In 25 sampled stores: `step_format` 0 always, `trajectory_type` 4 and `source` 17 always; step types 14 (the person), 15 (the program), 17, 23, 101, 132.
- The text is in `step_payload` (a protobuf message): the reader of `M25-P26` (`agy_store`) decodes the person's words (type 14) and the program's (type 15) and refuses what it was not made for.
- `brain/<id>/.system_generated/logs/NNNNNNNN.jsonl`: **31,334 files** of lines with `type` (`USER_INPUT`, `PLANNER_RESPONSE`, `GENERIC`, `SYSTEM_MESSAGE`, `CHECKPOINT`), `source` (`MODEL`, `SYSTEM`, `USER_EXPLICIT`), `status`, `content`, `thinking`, `tool_calls`, `created_at`, `step_index`, `truncated_fields`. **No version anywhere.** In the sample 87 of 2,704 lines are not JSON (the program cuts a line at 102,400 bytes, or writes text that is not JSON).
- `history.jsonl`: `conversationId`, `display`, `timestamp`, `workspace`, `type` (119 lines): the folder of a conversation.
- **Verdict: the store: readable with a decoder (it exists). The logs: not a source** (no version, lines cut by the program).

## What follows

One adapter for each program in the host (`records/`): the version lists above are the **measured** ones; a record of any other version is refused by name. The compressed Codex records are read too (`records/zstd/`, M25-P20e/P20f: a stream of the zstd frames read by a decoder of our own, window at most 8 MiB, checked against the real `zstd` program; the owner's answer A to the card OD-177).

## What the full read found (`lico records check --versions`, 2026-11-28)

Every conversation of this machine was read, line by line, through the adapters; only counts are kept (no text, no path, no number of a conversation).

| Program | Listed | Read | Nothing said | Refused by name | Failed |
|---|---|---|---|---|---|
| Claude (`~/.claude`) | 114 | 95 | 19 | 0 | 0 |
| Codex (`~/.codex`) | 2,428 | 2,382 (62 plain, 2,320 compressed) | 45 | 0 | 1 (`too_large`: decoded over 2 GiB) |
| agy (`~/.gemini/antigravity-cli`) | 1,969 | 1,944 | 25 | 0 | 0 |

- **No unknown version and no unknown layout turned up**: the 22 Claude versions and the 9 plain Codex versions that were read are all in the measured lists, and every agy store has the measured `user_version` and the measured text of the table of steps. The check exits with 3 when anything is refused by name or fails, so a new program version shows up as a count the day it is installed.
- **Size.** The longest Claude conversation is 1.07 GiB (2 of 114 are over 1 GiB). The bound of the adapters is 2 GiB, read line by line into a bounded memory (the cost is time, not memory).
- **A folder that is a link.** The Orca profile of a session keeps `projects` as a link to the home's own folder; the readers do not follow a link below the home (as the whole-conversation reader of the Chats list does not), so the check counts that folder as one failure by name (`folder_is_a_link`) and lists nothing behind it. Run with `CLAUDE_CONFIG_DIR` set to the real home to read what is behind the link.
- **Older sayings left out of the bound.** The check keeps the newest 1 MiB (Claude, Codex) or 64 MiB (agy) of what was said: 22 Claude conversations and 1 Codex conversation are longer than that and say so (`left_out`); the version gate was still applied to every line.

