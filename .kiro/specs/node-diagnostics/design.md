# Design: Node reachability diagnostics (backlog B3)
Status: proposed, 2026-12-10. Requirements: `requirements.md` in this folder. Architecture rules: `docs/10-architecture.md`, ADR-0006 (crate layout), ADR-0007 (IPC allowlist), ADR-0009 (operation classes). Stack is locked by ADR-0001 and unchanged: Tauri 2, Rust workspace, React and TypeScript strict, `ts-rs` for generated types. No new dependency.
## 1. Overview
When a fleet row is not Ready or is Unknown, the user opens "Why not reachable?" and sees a fixed list of eight checks. Each check has a status (`Problem`, `Clear`, `Unknown`, `Note`), a fixed message, and the evidence values behind it. A closing list names what the app did not check. The diagnosis is a pure function of facts that the fleet load already fetched. The fleet load keeps those facts per node (`NodeEvidence`), a new Inspect command `diagnose_node` runs the function and returns display data, and the UI shows it in the Fleet inspector, or as a row expansion in narrow windows. No AWS call is made when the user asks for a diagnosis, and none is added to the fleet load. No IAM policy changes.
## 2. Decisions (settled with evidence)
**D1. Use `ssm:GetConnectionStatus`? No.** Evidence: the API page (read 2026-12-10, https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_GetConnectionStatus.html) shows request `Target` and response `Status` with values `connected` or `notconnected`, and no reason field. `DescribeInstanceInformation` already gives `PingStatus` (`Online`, `ConnectionLost`, `Inactive`), the same fact with more detail (last ping time), in the call the fleet makes anyway. Using it would add one call per node, a new IAM action (`ssm:GetConnectionStatus`, post-MVP in `docs/11` section 7.2) and a new policy file, for zero new information. It is not implemented. If a later user need shows a case where `PingStatus` and `GetConnectionStatus` disagree, B3b may add it as an optional check that degrades to nothing on `AccessDenied`.
**D2. Use only data already loaded.** The fleet load calls `DescribeInstanceInformation` (all pages) and `DescribeInstances` (one region-wide listing, then batches for missing IDs). Both responses carry more fields than the app maps today. The design maps six more (section 3) and adds no request parameter. Policy equals code is unchanged, and the owner's priority (working functionality over more IAM work) is met.
**D3. Supportable causes.** A cause is supportable only if a field in the loaded data shows it. Supported: instance not running (`State`, `StateTransitionReason`), agent not pinging (`PingStatus`, `LastPingDateTime`), running instance missing from the SSM list, no instance profile attached (`IamInstanceProfile` absent), agent version below the tunnel minimums, hybrid node, SSM read denied, EC2 read denied. Not supportable and listed as "not checked": network path (security groups, NACLs, routes, NAT, DNS, VPC endpoints), instance-profile role contents, Default Host Management Configuration, and the caller's permission to start sessions. `GetServiceSetting` and `DescribeVpcEndpoints`, named in the backlog text of B3, each add an IAM action and a call, so they move to B3b (LATER) and the result says "not checked" for them. No guessing: a field that is absent gives `Unknown` and the reason.
**D4. Placement: the inspector, with a row-expansion fallback.** The inspector already exists for windows of 1500 px and more (`Fleet.tsx`, `Inspector`). It is hidden below that width, and the app is used at 900 to 1200 px, so an inspector-only design would hide the feature for most users. Chosen: the "Why not reachable?" section inside the inspector, plus a row button that opens the same component as an expansion row below 1500 px. Rejected: a modal (hides the table the user is comparing against, and needs the dialog focus trap), a new screen (the work is per node and short), tooltips (cannot hold the evidence and fail on keyboards).
**D5. Compute on demand, not in the fleet payload.** Alternative: compute a diagnosis for every non-Ready node during `load_fleet` and put it in `NodeDto`. With 1,000 nodes of which about 30% are not Ready the payload grows by hundreds of messages the user never opens, and every change to the rules would change the fleet contract. Chosen: `NodeEvidence` stays in the backend snapshot (not serialised to the UI) and `diagnose_node(node_id)` returns one `DiagnosisDto`. The fleet DTO is unchanged.
**D6. No ADR.** The decisions fit the existing ADRs (ADR-0007 allowlist, ADR-0009 Inspect class). They are recorded here and in the backlog entry (task 11). An ADR is written only if implementation finds it must add an AWS call, which is a stop condition (section 12).
## 3. Data and files
Files to modify or add (all paths from the repository root):
| File | Change |
|---|---|
| `crates/core/src/domain/fleet_inputs.rs` | `SsmInstance` gains `last_ping: Option<i64>` (Unix seconds, UTC) and `platform_type: Option<String>`. `Ec2Instance` gains `instance_profile: Option<String>` (profile name only), `state_reason: Option<String>`, `launch_time: Option<i64>`. All `Option`, so existing constructors use `None` through a `..Default`-style helper or explicit `None` in the fakes. |
| `crates/core/src/domain/node.rs` | `Node` gains `evidence: NodeEvidence` (`#[serde(skip)]`, so `Serialize` output is unchanged). `NodeEvidence` is the facts for one row: `kind`, `readiness`, `managed`, `ssm_read: ReadState`, `ec2_read: ReadState`, the SSM fields, the EC2 fields. `ReadState` is `Read`, `Denied(&'static str)` (the action name) or `NotListed`. |
| `crates/core/src/domain/fleet.rs` | `join` and `unknown_rows` fill `evidence`. `join` takes two flags, `ssm_read` and `ec2_read` (`ec2_read` is `Denied` when `describe_instances` returned `AccessDenied`). Existing tests keep passing with the new arguments. |
| `crates/core/src/domain/diagnose.rs` (new, with `diagnose_tests.rs`) | Types `Check`, `Status`, `Finding`, `Headline`, `Diagnosis`, the closed message table, the rule function `diagnose`. Pure, no I/O, no clock. |
| `crates/core/src/domain/mod.rs` | `pub mod diagnose;` |
| `crates/core/src/services/fleet.rs` | `FleetSnapshot` gains `loaded_at: i64`. `FleetService::diagnose(node_id, gate) -> Result<Diagnosis, AppError>` reads the current snapshot only while its generation is current. `load` sets `loaded_at` from the context's clock (the implementer reads `ContextService`; if it exposes no clock, add a `now()` accessor there, which is its existing `Clock` type parameter). |
| `crates/aws/src/sdk.rs` | `describe_instance_information` maps `last_ping_date_time()` and `platform_type()`. `describe_instances` maps `iam_instance_profile().arn()` reduced to the text after the last `/`, `state_transition_reason()` and `launch_time()`. No new method, no new request field. |
| `crates/core/src/fakes/aws.rs` | `set_ssm_denied(bool)`, `set_ec2_denied(bool)`, and `add_diagnostic_scenarios()` (section 7). `demo_fleet(n)` is unchanged. |
| `crates/app/src/dto.rs` | `DiagnosisDto`, `FindingDto`, `EvidenceDto`, `HeadlineDto` with `#[derive(TS)]`. All free text redacted and bounded in the `From` impl. |
| `crates/app/src/api.rs`, `commands.rs`, `state.rs`, `command_names.rs`, `build.rs` and `capabilities/default.json` | Add `diagnose_node` (`COMMAND_NAMES` 28 to 29). |
| `ui/src/components/Fleet.tsx`, new `ui/src/components/Diagnosis.tsx`, `ui/src/api.ts`, `ui/src/styles.css`, `ui/src/themes.css`, `ui/src/generated/*` | UI (section 6). |
| `docs/19-user-guide.md`, `docs/20-troubleshooting.md`, `docs/08-backlog.md`, `docs/06-functional-scope.md`, `docs/17-roadmap.md`, `docs/release/` owner checklist | Docs and tracking. |
Time is stored as Unix seconds (`i64`) in the domain so `core` needs no new type. The adapter converts the SDK `DateTime` with `secs()`.
Evidence stays in memory only, with the snapshot. It is dropped when the snapshot is replaced or the generation changes. Nothing is written to disk.
## 4. The rules
Types (in `diagnose.rs`):
- `Status`: `Problem`, `Clear`, `Unknown`, `Note`.
- `Check`: `SsmRead`, `ManagedListing`, `Ec2State`, `Ping`, `AgentVersion`, `InstanceProfile`, `HybridScope`, `StartPermission`, in this order.
- `Finding { check, status, message: MsgCode, why_unknown: Option<MsgCode>, evidence: Vec<(EvLabel, String)>, link: Option<DocLink> }`. `MsgCode`, `EvLabel` and `DocLink` are closed enums whose text lives in one table. Only `evidence` values hold AWS text.
- `Headline`: `NodeIsReady`, `ProblemsFound(n)`, `NothingFoundInLoadedData`.
- `Diagnosis { node_id, loaded_at, headline, findings, not_checked: [MsgCode; 7] }`.
Decision table. Rows are checks, columns are node situations. `-` means the finding is omitted.
| Check | EC2, managed | EC2, running, not in SSM list | EC2, SSM read denied (Unknown) | Hybrid `mi-` (managed) |
|---|---|---|---|---|
| `SsmRead` | Clear | Clear | Unknown (`ssm:DescribeInstanceInformation` denied, readiness not known, connecting stays possible) | Clear |
| `ManagedListing` | Clear | Problem (running but not listed) | Unknown (cannot tell) | Clear |
| `Ec2State` | not running: Problem (state, reason). running: Clear. no EC2 data: Unknown (names `ec2:DescribeInstances` denied or ID not returned) | Clear (running by construction), evidence state | same as the managed column | - |
| `Ping` | Online: Clear. ConnectionLost: Problem (last ping and age, or "no last ping time returned"). Inactive: Unknown (deprecated status) | - | - | same as managed |
| `AgentVersion` | via `agent_warning` (tunnels only): Problem, Clear or Unknown | - | - | same as managed |
| `InstanceProfile` | - | no profile: Problem (+ Default Host Management Configuration not checked). profile present: Unknown (role contents not read). no EC2 data: Unknown | no profile data: Unknown | - |
| `HybridScope` | - | - | - | Note |
| `StartPermission` | Unknown | Unknown | Unknown | Unknown |
Headline: `NodeIsReady` when readiness is Ready. Otherwise `ProblemsFound(n)` for `n > 0` Problem findings, else `NothingFoundInLoadedData`. A Ready node still gets findings when asked (the command allows it for tests and scripts), the UI does not offer it.
Rules not obvious from the table:
- `Ec2State` for a managed node whose EC2 state is `stopped`, `stopping`, `shutting-down`, `terminated` or `pending` is a Problem. SSM may still list a stopped instance; the evidence shows both the state and the ping status next to each other. Whether SSM reports `ConnectionLost` for a stopped instance is **not verified** and goes to the owner checklist (8.3). The app shows what it reads and states no expectation.
- `Ping` evidence: `PingStatus` text, last ping as UTC `YYYY-MM-DD HH:MM` and age as `N d H h M min` computed as `loaded_at - last_ping`. A negative age (clock skew) is shown as "last ping is after the load time" and still a Problem for `ConnectionLost`.
- `AgentVersion` reuses `agent_warning(version, mode)` for `TunnelMode::Port` and `TunnelMode::RemoteHost` from `core::domain::preflight`, so the minimums (3.0.222.0 and 3.1.1374.0) exist in one place. Evidence is the version string cut at 40 characters. `IsLatestVersion` is not used (documented for Linux only).
- `InstanceProfile` evidence is the profile name, never the ARN, so the account ID of the profile is not repeated in the panel.
- `StartPermission` text: "Not checked. If your role may not start sessions on this node, connecting shows the denied action."
- `not_checked` (7 items, requirement 2.11) is the same for every node.
- Messages state evidence: "Consistent with: the instance state is stopped." Never "Because". Links (`DocLink`) are a closed set of three or four `https://docs.aws.amazon.com/systems-manager/latest/userguide/` pages: session-manager-prerequisites, setup-instance-permissions, session-manager-troubleshooting, and the SSM Agent page. Task 1 reads each URL with the AWS documentation tool and drops any that fails.
## 5. IPC command and errors
`diagnose_node(node_id: String) -> DiagnosisDto`, class Inspect (ADR-0009). Validation, in this order, in `crates/app/src/api.rs` (boundary) and again inside `FleetService::diagnose` (domain):
| Input | Rule | On failure |
|---|---|---|
| `node_id` | required string, at most 20 characters before the pattern check, then `validate_node_ids` pattern (shared with `open_session`), then present in the current-generation snapshot | `Validation` for pattern, absent fleet or ID not in fleet. `NotFound` when the snapshot belongs to an older generation |
Failure table:
| Failure | Recoverable | Caller receives | Log |
|---|---|---|---|
| Pattern invalid | Yes | `Validation` "Not a valid node ID" | none |
| No fleet loaded | Yes | `Validation` "Load the fleet first" | none |
| Node absent from fleet | Yes | `Validation` "That node is not in the loaded fleet" | none |
| Snapshot of an older generation | Yes (user reloads) | `NotFound` "The fleet changed. Load it again" | debug |
| Rule function panics | No (bug) | Cannot happen by 2.13. If it did the Tauri handler returns the generic internal error and the UI shows "Diagnosis failed" with retry | error, redacted |
No audit record is written (Inspect, no state change). The diagnostic log gets one `debug` line without evidence. Nothing is retried, and there is no AWS call to retry. Errors reach the UI as the existing `AppErrorDto`.
Invariants and who enforces them:
- "The diagnosis makes no AWS call": enforced in `core`, because `diagnose` and `FleetService::diagnose` take no `AwsApi` argument. `FleetService::diagnose` has no `A` method call at all, and the `FakeAws` counter test (1.1) pins it. The type system is the control, the test is the guard against a later edit.
- "Only IDs of the loaded fleet are accepted": enforced twice, in `app` (boundary, as for every command) and in the service (a stale ID after a generation bump).
- "No AWS text in a composed sentence": enforced by the closed message table in `core` (3.1), because the UI and the DTO must not own wording.
- "Free text is redacted and bounded": enforced in `app` `From<&Diagnosis>` (the single exit to the UI) using `core::redact`, with the length cap. A canary test (5.2) guards it.
- "Read-only": no method takes a mutating port, and the command is not in the Access or Execute class, so execute mode, plan expiry, production confirmation and audit-first are untouched.
## 6. UI
`Diagnosis.tsx` receives a `node_id`, a `fetchDiagnosis` callback and `onRefreshFleet`. Component states: `idle`, `loading`, `ready`, `error`. It renders:
1. Heading "Why not reachable?" and the headline sentence.
2. "Based on the fleet loaded at <UTC time>" and a "Refresh fleet" button (existing `load_fleet(true)`).
3. A list of findings, one `<li>` each: status chip (word plus icon plus the existing state tokens for Problem, Clear, Unknown and Note, never colour alone), the message, `why_unknown` when present, the evidence as a `<dl>`, and an optional link rendered as copyable text with the URL (no `window.open`, no new opener permission).
4. "Not checked by this app" with the 7 items.
Every value is a React text child. Nothing uses `dangerouslySetInnerHTML`. The component never keeps data across a fleet reload: `Fleet` passes `fleet.generation` as a `key`, so a reload unmounts it.
Placement: `Inspector` renders `<Diagnosis>` below the details list when `node.readiness !== 'Ready'`. The inspector stays `aria-hidden` (it repeats table data), so the expansion row is the accessible path for keyboard and screen-reader users at every width: the row button "Why not reachable?" (visible in every width for NotReady and Unknown rows, `aria-expanded`, `aria-controls`) opens a `<tr>` with one `<td colSpan>` holding the component. At 1500 px and more the inspector shows the same data for pointer users. This is one component rendered in two places, and at most one instance is fetched per node because the inspector copy reads the result held in `Fleet` state keyed by `node_id` and generation (requirement 6.5).
Themes: styles use the existing tokens in `tokens.css`. `grid` and `grid-glow` add rules in `themes.css` scoped to `html.theme-grid .diagnosis` and `html.theme-grid-glow .diagnosis`. Standard follows `prefers-color-scheme`. No new colour literal outside those two files. Under `forced-colors: active` the chips fall back to system colours and text labels (the status word is always present).
Tests use the mocked IPC in `test-utils.ts`.
## 7. Demo mode and fakes
`FakeAws::add_diagnostic_scenarios()` appends 8 nodes with fixed synthetic IDs (`i-` plus 17 word characters, `mi-` plus 17 word characters, so `validate_node_ids` accepts them) and RFC 5737 addresses, and only `demo_runtime` calls it, so `demo_fleet(n)` and every test that counts nodes stay valid. `DEMO_NODES` stays the base fleet size and a new `DEMO_SCENARIOS: usize = 8` is added. The scenarios are in requirement 7.1. Each scenario sets `last_ping`, `instance_profile`, `state_reason` and so on so that it triggers exactly the findings listed in the test. `set_ssm_denied(true)` makes `describe_instance_information` return `AccessDenied` with the action name, to cover the Unknown path. Demo names make the scenario obvious (`demo-stopped`, `demo-no-profile`, ...) and the demo banner stays visible.
## 8. Error handling for the adapters
| Operation | Failure | Recoverable | Caller receives | Log |
|---|---|---|---|---|
| Map `LastPingDateTime` | value out of range for `i64` or negative | Yes | field `None` (the finding says "no last ping time returned") | none |
| Map instance profile ARN | ARN without `/` or empty | Yes | `None` (the check then reads "no profile data" and gives `Unknown`, never `Problem`) | none |
| Fleet load (existing) | `AccessDenied`, throttling, network | as today | unchanged (`docs/10` section 7) | unchanged |
There is no new failure mode in the fleet load because it makes no new call. A missing field is data, not an error. The deliberate asymmetry: an absent `IamInstanceProfile` is a `Problem` only when the EC2 listing returned the instance and the field is absent. If the EC2 read was denied, the finding is `Unknown`.
## 9. Validation of external input
| Input | Source | Rules | On failure |
|---|---|---|---|
| `node_id` | UI | section 5 | `Validation` |
| SSM and EC2 response fields | AWS, untrusted | All optional. Strings cut at 200 characters and redacted at the DTO. Timestamps `i64` seconds, 0 to 4,102,444,800 (year 2100), otherwise `None`. Agent version parsed by `ToolVersion::parse`, failure gives `Unknown` | field dropped, never an error |
| Evidence text in the UI | backend | rendered as text only | n/a |
## 10. Testability
| Level | What | How |
|---|---|---|
| Unit (`core`) | all 30 or more table rows, message table scans, boundary versions, property test of no panic, ordering | pure Rust, no I/O, no clock |
| Service with fakes | 0 AWS calls, generation drop, evidence cleared | `FakeAws`, existing `tests.rs` harness |
| Adapter | field mapping, present and absent | `aws` replay tests with recorded JSON, same style as the existing `describe_instance_information` tests |
| App | boundary validation, allowlist, canary, no audit write | `crates/app/tests/` (`canary_b3.rs`, `diagnose_commands.rs`, `ipc_allowlist.rs`) |
| UI | states, placement, a11y (axe), hostile text, four looks | Vitest and Testing Library with mocked IPC, `themes.test.tsx` |
| Demo and e2e | 8 scenarios, denied variant, e2e driver | `crates/app/tests/demo_mode.rs`, e2e (ADR-0012) |
| Manual (owner, not CI) | real field values in a sandbox account | checklist in `docs/release/` |
Not testable here: that AWS returns the fields as assumed. This is why 1.2 uses recorded responses and 8.3 lists the sandbox checks.
## 11. Edge cases
- Node focused, then the fleet reloads: the panel closes (keyed by generation). A pending `diagnose_node` result for the old generation is ignored by the UI (it compares the generation it started with) and rejected by the service.
- Unmanaged stopped EC2 instances are not rows today (`is_running` filter in `fleet::join`). They get no diagnosis. Not changed here, noted in the user guide.
- EC2 tag or name containing control characters or markup: text only, redacted, cut.
- 1,000 nodes: only the opened node is computed, O(1) lookup in a `HashMap<String, usize>` built with the snapshot, no cost at load beyond storing the extra fields (about 150 bytes per node).
- `mi-` node with an old agent: the `AgentVersion` check applies. `HybridScope` explains that instance profile and state do not apply.
- Windows nodes: `AgentVersion` text for Windows may differ from Linux (not verified, 8.3). A version that does not parse is `Unknown`, never `Problem`.
- Clock skew or a last ping in the future: shown as such (section 4).
- Nodes listed as `Inactive`: the status is documented as deprecated. The check says `Unknown` with that reason.
- Region mismatch ("wrong region") cannot be seen from one region's listing. It is not claimed. The panel shows the context region in the headline area, and `not_checked` does not list it because the user selects it explicitly.
## 12. Stop conditions during implementation
Stop and ask the owner if any task finds that: a field assumed in section 3 requires a new request parameter, a new API operation or a new IAM action; the diagnosis would need to change AWS state; or any change to CSP, `freezePrototype`, the xterm plugin hook, the IPC allowlist logic, capabilities beyond the one new command, redaction, audit-first, execute mode, plan expiry or single-attempt send is needed. None is expected.
## 13. Security notes
Threat: hostile EC2 tags, profile names or transition reasons try to inject markup or leak secrets into the UI or logs. Controls: closed message table, redaction at the single exit, text-only rendering, 200-character cap, canary and hostile-text tests. Threat: the diagnosis reads as authoritative and misleads. Control: statuses with `Unknown` and a mandatory "not checked" list, wording scan tests, no single-cause statement. No credential or token type is reachable from `NodeEvidence`.
