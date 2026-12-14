# M29-P02 Plan: Remote Local LLM GUI

- **Status:** done
- **Branch:** `phase/M29-P02-remote-local-llm-gui` (stacked on M29-P01)
- **Target Version:** `0.9.74`

## Scope
1. Extend `src/host/gui/src/gui/local_rows.rs` with `Server.ssh_host: Option<String>`, wildcard bind normalization (`0.0.0.0` -> `127.0.0.1`, `::` -> `::1`), `servers_for(reply, ssh_host)`, `remembered(last)` reading optional `"ssh_host"`, `merge` matching `(addr, ssh_host)`, `line(s)` displaying `ssh:<host>`, `key_note(s)` returning `None` for remote endpoints, and `request` setting `"ssh_host"`.
2. Extend `src/host/gui/src/gui/{newsession.rs, newsession_local.rs, newsession_wizard.rs}` (keeping every file `<= 800` lines) with `Field::Host` (`This machine` + `ssh.hosts`), remote `llm.discover`, async `session.create` with `"ssh_host"`, and `"local_host"` / `"local_hosts"` in `form_json()`.
3. Update GUI unit tests (`newsession_tests.rs`, `newsession_wizard_tests.rs`, `newsession_touch_tests.rs`) and add `tests/test_local_ssh_window.py` + `tests/testmap.toml`.
4. Bump version `0.9.73 -> 0.9.74`, run `cargo test -p lico-gui`, `cargo xtask check`, targeted pytest, and isolated live smoke test for Track 1.
