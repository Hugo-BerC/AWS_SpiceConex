---
inclusion: auto
name: git-conventions
description: Branch naming, conventional commits, pull request and push rules for this repository. Use when creating branches, commits, pull requests or release notes.
---
# Git conventions
- Repo: `Hugo-BerC/AWS_SpiceConex`. Default branch `main`. Never push to `main`, never force push, never merge a pull request. Agents push feature branches and open pull requests only when the task says so.
- Branch names: `feat/<spec-name>`, `fix/<topic>`, `docs/<topic>`, `chore/<topic>`, `release/<version>`.
- Commits: Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`, `ci:`, `build:`), optional scope `feat(aws): ...`, imperative, 72 characters or fewer in the subject. Small commits, one concern each.
- The commit body records the verification that was run and its result, for example `Verified: cargo test --workspace (pass)`.
- Never commit secrets, `.env`, key files, build output or personal paths. Run the secret scan in `security.md` first.
- Pull request body: spec and task IDs, acceptance criteria covered, tests run, ADRs touched, risks. Link the review report from `docs/reviews/`.
- Do not rewrite shared history. Do not delete branches you did not create.