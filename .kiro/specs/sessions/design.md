# Design: Interactive sessions in embedded terminals (F4)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

`SessionService` in core, `ProcessHost::spawn_plugin_pty` in `crates/exec`, registry with states Starting, Active, Ending, Ended, Failed (docs/10 section 4). Commands `open_session`, `confirm`, `stop`, `stop_all`, `terminal_input`, `terminal_resize`. Events `run_state_changed`, `terminal_data` channel. Audit: `session_start`, `session_end`, `terminate`. ADRs 0005, 0007, 0009. Blocked by spike S1 for reconnect behaviour.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
