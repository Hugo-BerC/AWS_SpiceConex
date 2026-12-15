# ADR-0019: Create config file writes IAM Identity Center profiles through the AWS CLI

- Status: Proposed (owner request, 2026-12-15, in force when the PR merges). Changes rule 3 of `docs/11-aws-auth-and-security-model.md` section 2 ("never writes `~/.aws/config`") for this one explicit user action. ADR-0004 (credentials from the AWS CLI) is unchanged.
- Date: 2026-12-15
- Details: `docs/19-user-guide.md` section 24, `docs/11-aws-auth-and-security-model.md` section 2

## Context

The owner wants a **Create config file** button that builds one AWS CLI profile per account of an AWS Organization, so that `aws sso login --profile <name>` works for each of them. The legacy tool did this by writing the config file itself, used `[sso-session]` sections with a generated `spiceconex-<hex>` name, and accepted raw access keys for the Organizations account. Both caused trouble: profiles pointing at an sso-session the file did not define (the failure the owner reported on macOS), and a key field the security model forbids (ADR-0004, docs/11 section 2 rule 3).

Facts used:
- Profiles with the inline keys `sso_start_url`, `sso_region`, `sso_account_id`, `sso_role_name` sign in with `aws sso login --profile <name>` and need no `[sso-session]` section. AWS calls this the legacy, non-refreshable configuration (https://docs.aws.amazon.com/cli/latest/userguide/sso-configure-profile-legacy.html). The owner chose it explicitly.
- `aws configure set <key> <value> --profile <name>` writes a key of one profile into the config file named by `AWS_CONFIG_FILE` or `~/.aws/config`, leaving other profiles as they are (https://docs.aws.amazon.com/cli/latest/reference/configure/set.html).
- `organizations:ListAccounts` is a read call that works only from the management account or a delegated administrator account (https://docs.aws.amazon.com/organizations/latest/APIReference/API_ListAccounts.html). Pages hold at most 20 accounts.

## Options

1. **Do nothing.** Users keep writing profiles by hand. Downside: the owner's request is not met, and hand-written profiles are where the sso-session mismatch came from.
2. **Write the config file directly** (parse INI, merge, write atomically). Downside: a second INI writer next to the CLI's, with its own quoting and comment handling, and a real chance of damaging a file the user maintains by hand.
3. **Write only through `aws configure set`, after a backup** (chosen). Downside: one process per key (six per new profile), so a large organization takes a while; and the write path depends on the CLI's behaviour.

## Decision

1. A **Create config file** button in the context bar, next to **Sign in**, opens a dialog. It is in the context bar because its result is new entries in the profile list beside it.
2. The form asks for role name (permission set), SSO start URL, default region and SSO region (both dropdowns, `eu-west-1` preselected), the Organizations account ID (12 digits) and the profile name of that account. The backend validates everything again: `https://` URL with a DNS host (a host that is not `*.awsapps.com` with a `/start` path is allowed with a warning), region codes, 12-digit account ID, role name `^[\w+=,.@-]{1,64}$` not starting with `-`, profile names without whitespace, brackets, `#`, `;` or quotes and not starting with `-`.
3. Generated profiles use the inline keys only: `sso_start_url`, `sso_region`, `sso_account_id`, `sso_role_name`, `region`, `output = json`. No `sso_session` key and no `[sso-session]` section is ever written.
4. **Names** (owner decision): the account name exactly as Organizations returns it, with whitespace turned into `-` and characters that cannot appear in a profile name dropped; case and dashes are kept; no role suffix and no prefix. When two accounts share a name, the second and later get `-<account id>`. An existing profile with that name that belongs to another account (another or no `sso_account_id`) also moves the new one to `<name>-<account id>`.
5. **Listing.** The Organizations account profile is created or updated first (same rules, same backup), then the app runs `aws sso login --profile <it>` (browser, cancel kills the child), takes its credentials from `aws configure export-credentials` as for any context, and pages `ListAccounts`. No key is typed, read from the environment or stored. On AccessDenied the dialog says the role cannot list accounts and offers a pasted list (one `<account id> <name>` per line), which makes no AWS call.
6. **Preview.** Each row shows the profile name, account, status and a diff mark: new, update (with the keys that change), unchanged, conflict (the profile uses `sso_session`, or belongs to another account; never written) or skipped (account not `ACTIVE`; included only on request). The target file is shown.
7. **Write.** Copy the config file to `<config>.spiceconex-backup-<UTC yyyymmddThhmmssZ>` (a `-N` suffix if that exists), write the `config_written` audit intent (fail closed), then run `aws configure set` per changed key, as an argument vector with the cleaned environment. Only selected rows are written. Nothing is deleted. A failure stops the run and names the backup.
8. **Audit.** `config_written` with the profile names as targets, the count, the backup path and the start URL host. No URL path and no other value.

## Consequences

- Costs: a write path to a user file, contrary to the old rule; one CLI process per key (about 6 per new profile, sequential so writes cannot race); the legacy inline SSO form does not refresh tokens like `sso-session` profiles do.
- New dependency `aws-sdk-organizations` (one read call, same SDK family and features as the others).
- Five new commands: `config_discover`, `config_preview`, `config_write`, `config_cancel` and `profile_region` (the profile's configured region preselects the Region dropdown, owner decision in the same request).
- No IAM policy file is added in this change (owner direction). The Organizations account role needs `organizations:ListAccounts`.
- Revisit if the AWS CLI changes how `configure set` writes profiles, or if the owner wants `sso-session` profiles again.
