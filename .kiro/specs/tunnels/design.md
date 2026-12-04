# Design: Tunnels, the Runel interpretation (F5)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

`TunnelService` in core. Same gates as sessions (ADR-0009). `PortProbe` port with fake. Plugin adapter parses a small set of lines, isolated in `crates/exec`. Commands `open_tunnel`, `stop`, favourites commands. Audit: `tunnel_start`, `tunnel_ready`, `tunnel_end`. Agent version warnings 3.0.222.0 and 3.1.1374.0. Blocked by spike S4 for the exact readiness line.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
