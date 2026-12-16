# Beta 1 checklist (0.1.0-beta.1)

Owner checklist. Nothing here has been published. The release workflow (`.github/workflows/release.yml`) starts only by hand (`workflow_dispatch`), has no tag trigger and publishes nothing: it leaves installers as run artifacts for 14 days. Publishing is a manual step after you merge the PR.

## Publish (after merging the PR)
1. Start the build: `gh workflow run release.yml --ref main` (or Actions > release > Run workflow). Leave `sign` off unless the `release` environment and signing secrets exist. Artifacts are named `*_UNSIGNED`.
2. Download the artifacts of the run, check `SHA256SUMS` against the files.
3. Create the tag and the GitHub release yourself, as a pre-release, attaching the installers, `SHA256SUMS`, the two SBOMs and `THIRD_PARTY_NOTICES`. Paste the `0.1.0-beta.1` section of `CHANGELOG.md` as notes.

## macOS (unsigned, not notarized)
- [ ] Open the DMG, copy the app to Applications. If macOS says the app is damaged or from an unidentified developer: `xattr -d com.apple.quarantine /Applications/SpiceConex.app` (adjust the app name), then open it again.
- [ ] Preflight shows AWS CLI 2.9.0 or later and the Session Manager plugin.
- [ ] Sign in, select a profile and region. Account and region show in the context bar. Hover the account: the principal ARN appears. Help > Diagnostics shows it with a copy button.
- [ ] Tunnel to remote port 8080, local 8081. Ready. Press Test connection and Test HTTP. In a terminal run `nc -vz localhost 8081` and `curl -v http://localhost:8081/`. Stop the tunnel: the row disappears. Paste the Cmd+K log if anything fails.
- [ ] Session: open one, press Cmd+B, the terminal widens and the shell still has the right size (`stty size`). Press Cmd+B again.
- [ ] Inventory: run a type query, names are visible in all five skins. Try the Global search with a name and an IP, click a chip, open a row, Back.
- [ ] Databases: RDS and Aurora pages list the right engines. DynamoDB is under Databases and no longer under Storage.
- [ ] Commands > History: open an AWS-RunPatchBaseline command. Card, progress bar and nodes read correctly. A `BaselineOverride` S3 URI is readable.
- [ ] Dismiss a notice with X, restore it with Help > Show dismissed notices. PRODUCTION and DEMO banners have no X.

## Windows
- [ ] Same checks. SmartScreen: More info > Run anyway (unsigned).

## Linux
- Untested. Report terminal rendering problems (WebKitGTK).

## Do not
- Do not run the release workflow with `sign` on without the `release` environment reviewer set up.