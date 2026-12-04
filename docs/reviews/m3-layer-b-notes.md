# M3 layer B notes: adapters

Status: 2026-12-04. Scope: `crates/aws`, `crates/exec`, `crates/store`, stub plugin. Author notes, not a review. The security review is separate (`docs/reviews/m3-review.md`).

## What was added

| Crate | Change |
|---|---|
| `aws` | `SdkAws::start_session` and `terminate_session`, one attempt each (`RetryConfig::standard().with_max_attempts(1)`), separate client configuration from the 3-attempt reads. The adapter accepts only the shell (no document) or the two tunnel documents, and validates the node ID and session ID length before any call. Error mapping per `docs/aws/m3-start-terminate-session.md` section 6 (`TargetNotConnected`, `InvalidDocument`, `InternalServerError`, else `map_sdk_error`). The plugin payload is built into a `Secret<String>`. |
| `exec` | `plugin.rs` is the only module that knows the plugin argument list, the response variable and the environment allow-list. `host.rs` is `ExecHost: ProcessHost` with PTY and piped stdio, a bounded event channel (`EVENT_CAPACITY` 64), exit watcher, kill. `plugin_output.rs` has the line classifier and `redacted_excerpt`. `probe.rs` has `TcpPortProbe: PortProbe`. `#![forbid(unsafe_code)]` is set, no unsafe is needed. |
| `store` | `fsutil.rs` owner-only helpers (B34), `audit.head` anchor and chain verification at `open` (B36), `favourites.rs` (`FileFavouritesStore`). |
| stub plugin | Acts as the real plugin when argv[1] is `AWS_SSM_START_SESSION_RESPONSE`. Knobs `STUB_MODE=silent|exit_early|flood`, `STUB_STDERR_CANARY`, `STUB_FLOOD_BYTES`. |

## New dependencies

| Dependency | Crate | Why | Alternatives |
|---|---|---|---|
| `serde_json` 1.0.154 | `aws` | Builds the `{SessionId, StreamUrl, TokenValue}` payload with correct escaping. Hand-built JSON would risk a malformed or injected payload. Already in the lockfile through `core` and `store`, so no new crate is downloaded. | Manual string formatting, rejected |
| `core` (path) | `exec` | `exec` implements the `ProcessHost` and `PortProbe` ports and uses `AppError`, `Secret` and `redact`. This is the ADR-0006 edge adapter to core. | none |
| `zeroize` 1 | `exec` | The response copy that goes to the child is wiped on drop (`Zeroizing<String>`). Already in the lockfile through `core`. | none |

`cargo deny check` and `cargo audit` are clean. `scripts/check-deps.mjs` is green.

## S4 and the real plugin

S4 is not recorded as passed in `docs/adr/0001-technology-stack.md` (row says pending CI). Everything here ran against `tests/contract/stub-plugin`. `WAITING_LINE` in `exec::plugin_output` is the only place the line text lives. The real-line task is BLOCKED by S4. No test in this layer was run against the real plugin and none is claimed to have passed against it.

The plugin argument order and the response variable follow `docs/09-technology-stack.md` section 3 (from the plugin source), they are not an AWS API. The endpoint argument is `https://ssm.<region>.amazonaws.com`, with the `.com.cn` suffix for `cn-` regions. Other partitions are not verified.

## Residuals

- Windows files are not given an explicit ACL (B41). On Unix modes are 0700 and 0600 and tested.
- `portable-pty`'s `CommandBuilder` keeps its own copy of the environment strings until the spawn returns. That copy is not zeroed (B35).
- ConPTY repaints wrapped lines, so a flood through a Windows PTY can deliver more printable bytes than were written. The flood test asserts "at least" on Windows and "exactly" on Unix.
- A PTY reader does not see EOF on Windows until the master closes, so the exit watcher waits at most 300 ms for output to drain before it reports `Exited`.
- A consumer that stops polling holds the reader and the exit event back (that is the backpressure). Layer C owns the polling loop.
