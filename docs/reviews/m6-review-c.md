# M6 review, layer c (preflight install guide)

Verdict: APPROVED. No blockers.

Scope: `git diff origin/main...HEAD`, commit dc78ba0 (`docs/21-preflight-install-guide.md`, `docs/release/m6-checklist.md` layer c section, `.agents/tasks/m6/smoke.md`). I did not re-run anything and relied on the commit message and smoke.md.

Evidence
- Source and date: section 5 of docs/21 lists 8 official AWS pages and the fetch date 2026-12-04. The status line says no installer was downloaded and no step was run on a real machine.
- Per-platform steps: section 2 (AWS CLI) and section 3 (plugin) cover Windows, macOS, Debian/Ubuntu and Amazon Linux/RHEL, plus arm64 variants. Minimums (2.9.0, 1.2.764.0) match docs/09 and docs/07.
- Downloads nothing: the guide states the app downloads and installs nothing. Commands are for the user to run. No Rust or UI file changed, so app behaviour is unchanged.
- Code and guide links agree: `crates/core/src/domain/preflight.rs` lines 12 and 15 hold the same two URLs as docs/21 section 1, docs/19 and docs/20.
- Real-machine items: checklist section "Preflight install guide (layer c)" has unchecked per-platform install, link check in a real window, and GUI PATH discovery. It says nothing is verified. Section 5 repeats what is unverified.
- Smoke: the recorded HEAD check of 15 URLs returned 200, and the relative-ref check found 0 broken. A HEAD request downloads no body, so it is consistent with "downloads nothing".

Non-blocking
- The docs/21 header says "page text only" while the smoke also sent HEAD requests to installer URLs. This is a wording gap. It is not a correctness issue.
