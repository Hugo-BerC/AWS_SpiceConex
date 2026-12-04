---
name: desktop-ui-implementation
description: Build SpiceConex UI in React, TypeScript and xterm.js with correct context display, production signalling, accessibility and untrusted-text rendering. Use when working in ui/ or specifying screens and interactions.
---
# Desktop UI implementation and UX
## Principles
- Context bar always visible: profile, full account ID (copyable), principal ARN, region. Production gets a banner and the text "PRODUCTION". Colour is never the only signal.
- Context change clears fleet rows and selection immediately, before new data arrives.
- All AWS-supplied strings (names, tags, errors) render as text. No `dangerouslySetInnerHTML`, no markdown from AWS data.
- Readiness shows three states with the cause text. Unknown keeps actions enabled.
- Confirmation dialogs render what the backend returns (`ConfirmationRequired`), never UI state.
- Every action is reachable by keyboard with visible focus. Terminal prefix key policy per ADR-0005 (open item).
- Show API call counts after a fleet refresh. Virtualise lists above 1,000 rows.
## Procedure
1. Read the spec design and the UI command table. Build against a mocked IPC layer first.
2. State holds display data only. Never store tokens or credentials.
3. xterm.js: attach to the `terminal_data` channel, send `terminal_input` (at most 64 KiB) and `terminal_resize`. Disable link and clipboard-write features by default. Verify option names against the pinned xterm.js version.
4. Write component tests with Testing Library and mocked IPC. Add an accessibility check (axe or equivalent) per screen.
5. Run `npm run lint`, `npm test -- --run`, `npm run build` (single run, no watch).
## References
`docs/05-product-vision.md`, `docs/10-architecture.md` section 6, ADR-0005, ADR-0007.
## Validation
- Tests: context switch clears rows; production banner has text; hostile instance name (`<img onerror>`) renders inert; dialog contents equal the mocked backend payload.
- Automated accessibility run reports no contrast or focus failures.
- No import of secret-holding types (generated types contain none).