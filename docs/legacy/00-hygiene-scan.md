# Legacy hygiene scan

Scope: working tree and full git history (all remote branches) of the legacy clone `SSM-SpiceConex-tool` at commit `ac64220` (v1.0.0 plus one CI commit). The clone was only read. No secret values are reproduced here. Locations are relative to the legacy repo root.

Method: regex scans (`Select-String`, `git log -G`) over all non-image files. Images were not content-scanned. No AWS calls were made.

## Findings

| Category | Severity | Locations | Disposition |
|---|---|---|---|
| AWS access key ID pattern (`AKIA` + 16 chars), 2 matches, not marked as sample values, present in 1 historical commit | Owner must verify | `tests/test_logging.py` (redaction fixture) | Probably synthetic. Owner confirms it was never a live key. Do not copy. |
| One 12-digit AWS account ID that does not look like a placeholder | Owner must verify | `tests/test_global_inventory.py` (CSV formatting test) | Do not copy. New fixtures use `123456789012`-style values. |
| Placeholder-looking 12-digit IDs (5 distinct) and ARNs built from them | Low | `tests/test_architecture_map.py`, `test_auth.py`, `test_aws_config_discovery.py`, `test_certificates*.py`, `test_cloudfront.py`, `test_dr_dashboard.py`, `test_global_inventory*.py`, `test_operation_safety.py`, `test_profile_setup.py`, `test_ssm_commands.py`, `pyside6_poc/main.py`, `pyside6_poc/global_inventory.py` | Do not copy. Write fresh fixtures. |
| Corporate and organisation identifiers: employer domain in commit-author emails; org nickname hard-coded as the default Config-aggregator profile and in UI labels; org-prefixed tag keys used as the default scoping tags; mention of a corporate CMDB export workflow | Medium (identity, not a secret) | git history (author metadata, all branches); `pyside6_poc/global_inventory.py`; `services/discovery/engine.py`; `services/discovery/models.py`; `ARCHITECTURE.md`; `README.md`; `tests/test_architecture_map.py`, `test_dr_dashboard.py`, `test_global_inventory*.py` | Do not copy these strings. Scoping tags must be user configuration. No history is imported. |
| RFC1918 IPs and internal-looking hostnames in fixtures | Low | `tests/test_flow_logs.py`, `test_architecture_map.py`, `test_route53.py`, `test_connectivity.py`, `test_terminal_ssm_readiness.py`, `pyside6_poc/main.py` (demo data uses 192.0.2.0/24) | Fixtures. Do not copy. |
| Instance-ID-shaped strings | Low | `pyside6_poc/main.py` (demo fleet), `tests/test_ssm_commands.py` | Synthetic. Do not copy. |
| IAM Identity Center start-URL shaped strings | Low | `aws/sso.py` (comment), `pyside6_poc/main.py` (placeholder), `tests/test_sso.py`, `tests/test_profile_setup.py` | Placeholders and fixtures. |
| Code that accepts a raw access key pair in the UI (not a leaked secret) | Design risk | `aws/profile_setup.py` | See `01-assessment.md`. Not copied. |
| Private keys, GitHub tokens, `.env`, `.pem`, credentials files, SSO cache | None found | tree and history | Clean. |

## Licensing and third-party constraints

- The legacy repo has **no LICENSE or NOTICE file**. Default copyright applies. Two contributors appear in history, so the owner of the new repo cannot assume the right to relicense the code as MIT alone. All new code is written from scratch.
- Branding and artwork (`main_logo.png`, `sidebar_logo.png`, `skin_spiceconex.jpg`, `pyside6_poc/dune_texture.png`, `dune_topography.png`, `pyside6_poc/spiceconex_logo_*.png`): provenance and rights are undocumented. The README calls the skin "original Dune artwork", and the UI is themed on a third-party fictional franchise. **Not copied.** The new repo uses its own artwork and neutral naming.
- Runtime download: `pyside6_poc/main.py` (around line 1896) fetches AWS architecture icons from `awslabs/aws-icons-for-plantuml`. That repository's `LICENSE` is Creative Commons Attribution-NoDerivs 2.0 (checked during this discovery at https://raw.githubusercontent.com/awslabs/aws-icons-for-plantuml/main/LICENSE). No derivatives may be distributed, so do not vendor, recolor or convert those icons. Nothing is vendored today.
- Dependencies (`requirements.txt`): boto3/botocore (Apache-2.0), numpy and pandas (BSD-3-Clause), Pillow (HPND), packaging (Apache-2.0 or BSD-2-Clause), PySide6 (LGPL-3.0 / GPL / commercial). Licenses are from general knowledge of those projects and must be re-verified in the new repo's dependency audit. Bundling PySide6 binaries requires LGPL notices.

## Rules for the new repo

1. No legacy source, tests, images, history or doc text is copied. Behaviour is re-specified in `docs/legacy/` and re-implemented.
2. If any file is later copied, re-scan it, obtain written consent from all contributors, and list it in a `THIRD_PARTY_NOTICES` file.
3. Owner actions: confirm the key-shaped fixture was never live (rotate if it was), confirm the account ID value is synthetic, and decide whether the employer identifiers in the public legacy history are acceptable.
