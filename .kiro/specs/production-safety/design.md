# Design: Production marker and confirmation (F8)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

Matching logic in `core::domain` (production and read-only patterns). `ConfirmationRequirement` defined in core now with Execute-class fields for F11 (ADR-0009). Settings in `crates/store`. Commands `get_settings`, `set_settings`, `confirm` (token only). Production uses `ConfirmationRequirement::Production`, a button press on the backend-rendered dialog (ADR-0013). Audit `settings_changed`.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
