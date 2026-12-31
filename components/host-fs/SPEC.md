# lico-host-fs 0.0.22: the specification

**Purpose.** Encapsulate host-side filesystem primitives and persistence modules: safe descriptor-checked file I/O (`safe_open`), zero-decode PNG header parsing (`png_head`), the kind and size of a PNG, JPEG, GIF or WebP picture by its header (`picture_head`), protected host-state folder validation (`folder_check`), atomic owner-only `settings.json` management (`host_settings`), `sessions.json` settings serialization (`settings_record`), bounded capture temp directory/file lifecycle (`capture_files`), isolated git worktree session management (`worktree`), and on-demand bounded directory/file preview (`fsview`).

## Modules and Public API

| Module | Key Exports |
|---|---|
| `safe_open` | `MAX_IMAGE_FILE`, `Fault`, `Opened`, `open_regular`, `open_chosen`, `write_slot`, `read_checked` |
| `png_head` | `MAX_SIDE`, `PngFault`, `png_size` |
| `picture_head` | `Head`, `picture_head`, `starts_like_a_picture` |
| `folder_check` | `check_folder`, `is_own_state` |
| `host_settings` | `Patch`, `PanesState`, `status_json`, `update_settings`, `update_settings_at`, `set_settings`, `set_clipboard_write`, `settings_path`, `read_object`, `chat_verbosity_value`, and typed accessors/validators |
| `settings_record` | `valid_model`, `valid_effort`, `valid_ssh_host`, `settings_record_fields`, `settings_from_record` |
| `capture_files` | `MAX_FILES`, `Files`, `try_lock`, `captures_dir`, `prepare`, `busy`, `ensure_dir`, `clear`, `remove_entry` |
| `worktree` | `MAX_BRANCH`, `valid_branch_shape`, `check_branch`, `git_toplevel`, `folder_git_op`, `worktree_dir`, `exists_in`, `exists`, `check_worktree_dir`, `create`, `is_dirty`, `check_before_remove`, `remove_checked`, `annotate` |
| `fsview` | `MAX_ENTRIES`, `MAX_PREVIEW_BYTES`, `uses_system_opener`, `is_html_name`, `decode_utf8_preview`, `sanitize_preview_text`, `folder_list`, `folder_read`, `write_file`, `folder_write` |

## Invariants

- **No symlink traversal on sensitive opens.** `safe_open` and `host_settings` open with `O_NOFOLLOW` / `O_NONBLOCK` and verify `fstat` ownership and size before reading or writing. The one exception is `open_chosen`: a file the person pointed at by hand is opened through a link and whoever owns it, and is still refused unless the descriptor is a regular file; its caller asks `is_own_state` first.
- **A picture is what its header says.** `picture_head` never looks at a name, decodes nothing, reads no byte past the end of what it is given, and refuses a side of 0 or over `png_head::MAX_SIDE`.
- **Protected state roots.** `folder_check` resolves canonical paths and rejects host state directories (`registry_dir`, `log_dir`, `accounts_dir`, `cred_dir`, `workspace_root`, `handoff_dir`).
- **Worktree safety.** `worktree` never runs `git reset --hard`, never pushes, refuses dirty removal unless `force_dirty` is set, and keeps branches intact on worktree removal.

## Dependencies

`lico-core`, `lico-driver`, `lico-util`, `serde_json` (`=1.0.154`, `std`). Dev-dependencies: `lico-offered`, `lico-png`.

## Tests

Unit tests across all 9 modules plus `tests/contract.rs` covering public contracts across `safe_open`, `png_head`, `folder_check`, `host_settings`, `settings_record`, `capture_files`, `worktree`, and `fsview`.

## Versioning

`0.0.7` (`Cargo.toml` and `RECEIPT.json`): the setting `agent_talk`: `Patch::agent_talk` and `agent_talk_allowed` added, allowed when no settings file or no word is there and asked when the file cannot be read or the word is no boolean (M31-P07j).

## Changes

0.0.22: added `fsview::write_file` and `fsview::folder_write` for atomic in-place regular UTF-8 file editing with `expected_mtime` concurrency guard, symlink/traversal refusal, permission preservation, NUL rejection, and `MAX_PREVIEW_BYTES` cap (M33-P101).

0.0.21: `host_settings::agy_chrome` defaults to `true` (emitted in `settings.json` / `status.settings` only when explicitly `false`, matching `global_rules` and `goes_on`).

0.0.20: `agy_chrome` setting (`Patch::agy_chrome`, default `false`, emitted only when `true`) enabling opt-in `DevToolsActivePort` symlink access for isolated `agy` account homes (M33-P68).

0.0.19: `host_settings::migrate_paths_opts` tracks the exact remapped index of `dir_history_idx` across adjacent duplicate drops (never shifting onto an unrelated SSH entry) and allows skipping `dir_history` rewrites when `rewrite_history` is `false`.

0.0.18: `host_settings::{migrate_paths, remap_path}`: rewrite `last_cwd`, `dir_history`, and `dir_bookmarks` paths atomically for `project.migrate` (M33-P63).

0.0.17: `claude_ai` in the settings: true when the person wants the skills and connectors of their claude.ai account in the sessions of Claude; off is no field. `claude_given` says it, and `claude_chrome`, in the place of `claude_chrome_enabled` (M33-P58).

0.0.16: `global_rules` in the settings: false when the sessions of an account do not read the global rules of the person; on is no field (M33-P49).

0.0.14: `goes_on` in the settings: false when a long conversation is left to the compaction of its program; on is no field (M33-P17).

0.0.13: `claude_chrome` in the settings: true when the person lets the sessions of Claude use their own Chrome; off is no field (M33-P16).

0.0.12: `call_tab` in the settings of the view: false when the person hid the Call tab; shown is no field (M33-P15).

0.0.11: `language` in the settings of the view (`en` or `ko`; English is no field) (M33-P06).

0.0.10: An entry of `folder_list` says when it was changed (`modified`, unix seconds) (M32).

0.0.9: A settings record holds `ultracode` (M31-P07y).

0.0.8: `check_folder` refuses a folder of the network that does not answer with `folder_not_answering`, and a list shows a link into one as a link (M31-P07w).
