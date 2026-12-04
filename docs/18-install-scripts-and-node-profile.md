# Install scripts and instance profile

Status: proposed. Owner request: keep an install script for each operating system, and keep the ability to produce the instance profile that managed nodes need. Design only. No script exists yet and no AWS call is made.

## What the legacy repository has

Read from the legacy clone (read-only):

- `setup.sh`, `setup.ps1`, `setup.bat`, `run.sh`: install the legacy Python app. They create a virtual environment, check Python 3.10 or later and the Session Manager plugin minimum version 1.2.764.0, and register a launcher.
- `aws/profile_setup.py`: writes SSO profiles into the user's AWS config.
- No legacy file creates an IAM role or an instance profile. Instance-profile guidance exists only as prose (`docs/legacy/01-assessment.md`, `docs/legacy/04-runel-and-connection-analysis.md`).

The legacy scripts install a Python runtime that the new app does not have, and the legacy repo has no licence (`docs/legacy/00-hygiene-scan.md`). Nothing is copied. The behaviour is re-specified below and written fresh.

## Decision

Keep the idea, replace the content. The repository gets one script per OS family under `scripts/`:

| Script | OS | Purpose |
|---|---|---|
| `scripts/install/check-prerequisites.ps1` | Windows | Report AWS CLI (minimum 2.9.0) and Session Manager plugin (minimum 1.2.764.0) versions and install links. Download and install nothing. Same behaviour as in-app preflight (MVP item 6). |
| `scripts/install/check-prerequisites.sh` | macOS, Linux | Same checks, POSIX shell. |
| `scripts/node-profile/render-instance-profile.ps1` and `.sh` | Windows, macOS, Linux | Print the files and the AWS CLI commands that create the instance profile for managed nodes. They do not run them. |

The app installers (MSI or NSIS, DMG, deb, rpm, AppImage) replace the legacy setup scripts for installing the app itself (`docs/16-packaging-distribution.md`).

## Instance profile generation

Content rendered by the node-profile scripts, from AWS documentation (sources to be cited and re-checked when written, not verified here):

1. A trust policy that lets `ec2.amazonaws.com` assume the role.
2. The managed policy `AmazonSSMManagedInstanceCore` attached to the role.
3. An instance profile containing the role, with the commands to associate it to an instance.
4. A note on Default Host Management Configuration as an alternative that needs no manual profile (`docs/08-backlog.md`).

Rules, from the product and security rules:

- **Render, never apply.** Creating IAM roles changes real AWS state. The MVP changes only Session Manager sessions (ADR-0003), and agents run no mutating `aws` verb. The scripts write text for the user to review and run with their own credentials. A later "apply" mode would need its own ADR and the plan, confirm, execute flow (ADR-0009).
- **No organisation data.** Role, profile and tag names are parameters with neutral defaults (for example `SpiceConexNodeRole`). Account IDs, employer names, internal hostnames and org-prefixed tags are never defaults. Fixtures use `123456789012`.
- **No credentials.** The scripts read no AWS credential file and make no AWS call.
- **Per-OS parity.** Each pair of scripts is tested to produce identical output on its OS family (CI job on the three OSes, `docs/15-testing-strategy.md`).

## Where it fits

Backlog item, after the MVP packaging milestone M7 and before Run Command. If the owner wants it in the MVP, `docs/07-mvp.md` and the specs in `.kiro/specs/` change in the same commit.

## Open questions for the owner

1. Is "render, do not apply" enough, or should the scripts create the instance profile (needs an ADR and your authorisation for real-account changes)?
2. Should the node-profile output be a CloudFormation or Terraform snippet instead of AWS CLI commands?
