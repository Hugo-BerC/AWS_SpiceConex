# policies

IAM policy JSON. `mvp-least-privilege.json` is the MVP baseline. Per-capability policy files are generated and reviewed later (docs/11 section 9).

- `sessions-least-privilege.json` and `tunnels-least-privilege.json`: M3 per-capability policies (contract: `docs/aws/m3-start-terminate-session.md`). Union with the fleet read equals the MVP baseline. Placeholders: REGION, ACCOUNT_ID, TAG_KEY, TAG_VALUE.
