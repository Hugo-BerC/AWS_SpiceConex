# Design: Signed installers, checksums, SBOM and CI gates

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

`.github/workflows/`, `deny.toml`, `scripts/`. Tauri bundler. Signing needs owner-provided certificates (owner action, external cost possible). ADR-0001 consequences. Agents never publish.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
