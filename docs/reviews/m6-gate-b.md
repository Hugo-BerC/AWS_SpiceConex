# M6 gate, layer b (documentation)

Inputs: `docs/reviews/m6-security-b.md` and `docs/reviews/m6-quality-b.md`, with their JSON files `b-sec.json` and `b-quality.json`. Both JSON files report `approved: true` and an empty findings list. Neither reviewer re-ran the suites. Both relied on the author's results in commit 68e3dbd.

## Verdict

APPROVED. No HIGH or MEDIUM finding exists in either review.

## Blocking findings

None.

## Non-blocking findings (go to `docs/08-backlog.md`)

| ID | Severity | Source | Finding | Suggested fix |
|---|---|---|---|---|
| G-B1 | LOW | security F1 | The new backlog row `B-M6-1` follows a blank line, so it renders outside the table. Its ID breaks the `B<number>` scheme. | Remove the blank line and renumber it B59. |
| G-B2 | LOW | security F2 | SECURITY.md "never requests elevated rights" holds for the current build only. No installer manifest exists yet. | State that, and re-check at M7 packaging (Windows manifest `asInvoker`, no setuid). |
| G-B3 | LOW | security F3 | SECURITY.md cites `m5-canary-paths.md` but does not map each "never" line to a test. | Optional: add a line-to-test map on the next edit. |
| G-B4 | LOW | quality note | The quality reviewer did not read the Windows data-directory warning code in `paths.rs`. The security review checked it (advisory path-prefix warning, `LOCALAPPDATA`). | None. Covered by the security review. |

## Carried items, not defects in this diff

- Two pre-existing broken relative references in docs/15 and docs/17 (author's tracking ID B-M6-1). The validator exits 1 on them. Layer d decides whether to fix them or allowlist them.
- Not reviewed by either reviewer: the doc scanner (layer d), external AWS install links against the live pages (layer c), whether GitHub private vulnerability reporting is enabled (owner action), and any behaviour with a real plugin, account or window.
- Layer d must add the mechanical check for corporate names from the legacy hygiene scan. It needs the owner's list of strings, because the scan file does not name them.

## Duplicates removed

The quality reviewer's single non-blocking note repeats a point the security review already covers, so the two were merged into G-B4.
