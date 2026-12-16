//! `RemoteExecService`: Run Command with execute mode (docs/11 section 6, ADR-0014).
//!
//! Order of an execute: plan lookup (single use) -> generation -> read-only -> execute mode ->
//! account check (STS) -> target re-resolution -> audit intent (fail closed) -> one
//! `SendCommand` -> audit outcome -> polling. There is no confirmation step: the Execute press
//! on the review screen is the action (owner decision D2). The service starts no process.
use super::audit::{AuditRequest, AuditService};
use super::context::{ContextService, Session};
use super::fleet::FleetService;
use super::runs::new_token;
use crate::domain::audit::{AuditAction, ExecAudit, OpClass, Outcome};
use crate::domain::automation::{
    api_document_name, build_parameters, is_numeric_version as is_numeric_doc_version,
    parse_document_content, validate_document_name, validate_page_token, validate_search,
    validate_version_choice, DocListView, DocOwner, DocSummaryView, DocView, ParamSpec,
    ParamSpecView, SEARCH_PAGES_PER_CALL,
};
use crate::domain::connectivity::{
    parse_connectivity_output, rows_from_command, script_sha256, strip_display_controls,
    ConnectivityResult, ConnectivityRows, PresetPlan, PRESET_ID,
};
use crate::domain::context::Context;
use crate::domain::remote_exec::{
    class_of_document, classify_invocation, classify_target, cut_chars, document_row,
    is_command_terminal, mode_ttl, poll_delay_seconds, validate_commands, validate_exec_targets,
    DocumentClass, DocumentKey, ExcludeReason, ExcludedTarget, ExecLimits, InvocationState,
    ModeStatus, PatchParams, Plan, PlanId, PlanTarget, PlanView, RunState, CANCEL_TEXT,
    DEFAULT_MAX_CONCURRENCY, DEFAULT_MAX_ERRORS, DEFAULT_TIMEOUT_SECONDS, FIND_MAX_PAGES,
    FIND_SKEW, INVOCATION_DOES_NOT_EXIST, MAX_PLANS, MAX_TARGETS, NOT_VISIBLE_WINDOW, PLAN_TTL,
    POLL_MAX_INVOCATION_PAGES, STDERR_LIMIT, STDOUT_LIMIT,
};
use crate::domain::validate::validate_node_id;
use crate::error::{AppError, DeniedAction, ErrorKind};
use crate::ports::{
    AuditSink, AwsApi, Clock, CredentialSource, ListCommandsRequest, SendCommandRequest,
};
use crate::redact::redact;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use time::OffsetDateTime;

/// Shown when "find command" finds nothing.
pub const NOT_FOUND_TEXT: &str = "Not found, which does not prove it was not sent.";
const CANCEL_NOT_CONFIRMED: &str = "Cancel not confirmed";
mod history;
pub use history::{
    parse_patch_summary, validate_command_id, HistoryDetail, HistoryFilter, HistoryNode,
    HistoryOutput, HistoryPage, HistoryRow, PatchSummary, HISTORY_STATUSES,
};

/// What the UI asks for. Validated here and again in the domain constructors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanInput {
    /// `shell` or `powershell`. Never a document name.
    pub document: String,
    pub node_ids: Vec<String>,
    pub commands: String,
    pub max_concurrency: Option<u32>,
    pub max_errors: Option<u32>,
    pub timeout_seconds: Option<u32>,
}

/// What the patch form sends: `AWS-RunPatchBaseline` with its four parameters and the Run Command
/// limits (ADR-0014 amendment).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchPlanInput {
    pub node_ids: Vec<String>,
    /// `Scan` or `Install`.
    pub operation: String,
    /// `RebootIfNeeded` or `NoReboot`.
    pub reboot_option: String,
    pub install_override_list: Option<String>,
    pub baseline_override: Option<String>,
    pub max_concurrency: Option<u32>,
    pub max_errors: Option<u32>,
    pub timeout_seconds: Option<u32>,
}
/// What the "Any document" form sends (ADR-0014 amendment 2): a Command document by name or ARN
/// as the list gave it, a version choice, targets, `(name, text)` parameters and the limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentPlanInput {
    pub document: String,
    /// `$DEFAULT`, `$LATEST` or a number.
    pub version: String,
    pub node_ids: Vec<String>,
    /// `(name, text)`. A blank text uses the document default.
    pub parameters: Vec<(String, String)>,
    pub max_concurrency: Option<u32>,
    pub max_errors: Option<u32>,
    pub timeout_seconds: Option<u32>,
}
/// What the connectivity form sends: validated rows and the same limits as `PlanInput`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityPlanInput {
    pub node_ids: Vec<String>,
    pub rows: Vec<(String, u16)>,
    pub max_concurrency: Option<u32>,
    pub max_errors: Option<u32>,
    pub timeout_seconds: Option<u32>,
}

/// Parsed result of one node of a connectivity run, with the raw text beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityNodeResult {
    pub node_id: String,
    pub state: InvocationState,
    pub status: String,
    pub status_details: String,
    pub not_visible_yet: bool,
    pub tool: Option<String>,
    pub tool_missing: bool,
    pub truncated: bool,
    /// One entry per row, in row order.
    pub results: Vec<ConnectivityResult>,
    pub raw_stdout: String,
    pub raw_stderr: String,
}

/// One node of a run, for display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NodeRow {
    pub id: String,
    pub name: Option<String>,
    pub state: InvocationState,
    pub status: String,
    pub status_details: String,
}

/// Display model of a run. AWS strings are shown as returned, redacted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunView {
    pub run_id: String,
    pub state: RunState,
    pub command_id: Option<String>,
    pub document_name: String,
    pub comment: String,
    pub command_status: String,
    pub command_status_details: String,
    pub target_count: u32,
    pub completed_count: u32,
    pub error_count: u32,
    pub delivery_timed_out_count: u32,
    pub nodes: Vec<NodeRow>,
    /// Read calls made for this run (list, list invocations, get output, find).
    pub calls: u32,
    pub next_poll_seconds: i64,
    pub denied_action: Option<DeniedAction>,
    pub notice: Option<String>,
    /// True while the outcome of the send is unknown: the UI offers "search for command".
    pub find_available: bool,
    pub cancel_text: String,
    /// Preset id of a connectivity run, none for a custom command.
    pub preset: Option<String>,
}

/// Output of one node, cut and redacted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutputView {
    pub node_id: String,
    pub state: InvocationState,
    pub status: String,
    pub status_details: String,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
    pub not_visible_yet: bool,
}

struct ModeEntry {
    context: Context,
    until: OffsetDateTime,
}

struct Run {
    plan_id: PlanId,
    context: Context,
    document_name: String,
    comment: String,
    targets: Vec<PlanTarget>,
    /// Plan-derived audit fields (hash, document, parameter names and digest).
    audit_base: ExecAudit,
    sent_at: OffsetDateTime,
    command_id: Option<String>,
    state: RunState,
    polls_done: u32,
    next_poll: OffsetDateTime,
    calls: u32,
    command_status: String,
    command_details: String,
    counts: [u32; 4],
    nodes: Vec<NodeRow>,
    finish_audited: bool,
    denied: Option<DeniedAction>,
    notice: Option<String>,
    /// Preset id and row count of a connectivity run. Only such runs can be asked for results.
    preset: Option<(&'static str, usize)>,
}

impl Run {
    fn view(&self, now: OffsetDateTime) -> RunView {
        RunView {
            run_id: self.plan_id.as_str().to_owned(),
            state: self.state,
            command_id: self.command_id.clone(),
            document_name: self.document_name.clone(),
            comment: self.comment.clone(),
            command_status: redact(&self.command_status),
            command_status_details: redact(&self.command_details),
            target_count: self.counts[0],
            completed_count: self.counts[1],
            error_count: self.counts[2],
            delivery_timed_out_count: self.counts[3],
            nodes: self.nodes.clone(),
            calls: self.calls,
            next_poll_seconds: (self.next_poll - now).whole_seconds().max(0),
            denied_action: self.denied.clone(),
            notice: self.notice.clone(),
            find_available: self.state == RunState::OutcomeUnknown,
            cancel_text: CANCEL_TEXT.to_owned(),
            preset: self.preset.map(|(id, _)| id.to_owned()),
        }
    }

    fn polls(&self) -> bool {
        self.command_id.is_some()
            && matches!(
                self.state,
                RunState::Sent | RunState::Monitoring | RunState::CancelRequested
            )
    }
}

#[derive(Default)]
struct State {
    mode: Option<ModeEntry>,
    plans: Vec<Plan>,
    runs: Vec<Run>,
    warnings: Vec<String>,
    counter: u64,
}

pub struct RemoteExecService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    fleet: Arc<FleetService<A>>,
    aws: Arc<A>,
    audit: Arc<AuditService<S, K>>,
    clock: Arc<K>,
    state: Mutex<State>,
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> RemoteExecService<A, C, S, K> {
    /// Execute mode starts off. Nothing here is persisted.
    pub fn new(
        ctx: Arc<ContextService<A, C, S, K>>,
        fleet: Arc<FleetService<A>>,
        aws: Arc<A>,
        audit: Arc<AuditService<S, K>>,
        clock: Arc<K>,
    ) -> Self {
        Self {
            ctx,
            fleet,
            aws,
            audit,
            clock,
            state: Mutex::new(State::default()),
        }
    }

    /// Warnings raised by best-effort audit writes since the last call.
    pub fn take_warnings(&self) -> Vec<String> {
        std::mem::take(&mut self.lock().warnings)
    }

    // ------------------------------------------------------------ execute mode

    pub async fn execute_mode_status(&self) -> ModeStatus {
        let now = self.clock.now();
        let Some(ctx) = self.sync().await else {
            return ModeStatus::Off;
        };
        self.mode_status_for(&ctx, now)
    }

    /// Turn execute mode on or off for the current context. Turning on writes the audit record
    /// first and fails closed. A read-only context refuses.
    pub async fn set_execute_mode(&self, on: bool) -> Result<ModeStatus, AppError> {
        let ctx = self.sync().await.ok_or_else(no_context)?;
        if !on {
            let was_on = self.lock().mode.take().is_some();
            if was_on {
                self.audit_mode_best_effort(&ctx, "off").await;
            }
            return Ok(ModeStatus::Off);
        }
        if ctx.read_only {
            return Err(AppError::read_only_context());
        }
        let req = self.mode_request(&ctx, "on");
        self.audit
            .record_outcome(req, Outcome::Success, None)
            .await?;
        let until = self.clock.now() + mode_ttl(ctx.production);
        self.lock().mode = Some(ModeEntry {
            context: ctx.clone(),
            until,
        });
        Ok(self.mode_status_for(&ctx, self.clock.now()))
    }

    /// The current context when execute mode is on for it, for other Execute-class services
    /// (Automation, ADR-0018) that share this one switch. Refuses a read-only context.
    pub async fn require_execute_mode(&self) -> Result<Context, AppError> {
        let ctx = self.sync().await.ok_or_else(no_context)?;
        if ctx.read_only {
            return Err(AppError::read_only_context());
        }
        self.require_mode(&ctx)?;
        Ok(ctx)
    }

    // ------------------------------------------------------------ plan

    /// Resolve document and targets, store an immutable plan and return the review model.
    pub async fn plan_command(&self, input: &PlanInput) -> Result<PlanView, AppError> {
        if DocumentKey::parse(&input.document)? == DocumentKey::PatchBaseline {
            return Err(AppError::validation("Use the patch form for this document"));
        }
        self.plan_inner(input, None, None).await
    }
    /// Patch baseline (ADR-0014 amendment): the same flow as `plan_command` for the document
    /// `AWS-RunPatchBaseline`. Scan is planned with a read-only effect, Install as mutating.
    pub async fn plan_patch(&self, input: &PatchPlanInput) -> Result<PlanView, AppError> {
        let patch = PatchParams::new(
            &input.operation,
            &input.reboot_option,
            input.install_override_list.as_deref(),
            input.baseline_override.as_deref(),
        )?;
        let plain = PlanInput {
            document: DocumentKey::PatchBaseline.as_str().to_owned(),
            node_ids: input.node_ids.clone(),
            commands: String::new(),
            max_concurrency: input.max_concurrency,
            max_errors: input.max_errors,
            timeout_seconds: input.timeout_seconds,
        };
        self.plan_inner(&plain, None, Some(patch)).await
    }

    /// Connectivity preset (ADR-0015): the command text is the fixed script plus one base64 line
    /// built from the validated rows. Everything else is `plan_command`: the same checks, the
    /// same stored plan, the same audit records. Linux targets only.
    pub async fn plan_connectivity(
        &self,
        input: &ConnectivityPlanInput,
    ) -> Result<PlanView, AppError> {
        let rows = ConnectivityRows::new(&input.rows)?;
        let commands = rows.command_text()?;
        // The review decodes the literal text. It must give back the validated rows.
        let lines: Vec<String> = commands.lines().map(str::to_owned).collect();
        let same = rows_from_command(&lines).is_some_and(|d| {
            d.len() == rows.len()
                && d.iter()
                    .zip(rows.rows())
                    .all(|((h, p), r)| h == r.host.as_str() && *p == r.port.get())
        });
        if !same {
            return Err(AppError::internal("The encoded rows do not match the rows"));
        }
        let plain = PlanInput {
            document: DocumentKey::Shell.as_str().to_owned(),
            node_ids: input.node_ids.clone(),
            commands,
            max_concurrency: input.max_concurrency,
            max_errors: input.max_errors,
            timeout_seconds: input.timeout_seconds,
        };
        let preset = PresetPlan {
            id: PRESET_ID,
            script_sha256: script_sha256(),
            rows,
        };
        self.plan_inner(&plain, Some(preset), None).await
    }

    async fn plan_inner(
        &self,
        input: &PlanInput,
        preset: Option<PresetPlan>,
        patch: Option<PatchParams>,
    ) -> Result<PlanView, AppError> {
        let key = DocumentKey::parse(&input.document)?;
        if (key == DocumentKey::PatchBaseline) != patch.is_some() {
            return Err(AppError::internal(
                "Parameters do not match the document key",
            ));
        }
        let lines = if patch.is_some() {
            Vec::new()
        } else {
            validate_commands(&input.commands)?
        };
        let ids = validate_exec_targets(&input.node_ids)?;
        let ctx = self.sync().await.ok_or_else(no_context)?;
        if ctx.read_only {
            return Err(AppError::read_only_context());
        }
        self.require_mode(&ctx)?;
        let (concurrency, errors, timeout) = (
            input.max_concurrency.unwrap_or(DEFAULT_MAX_CONCURRENCY),
            input.max_errors.unwrap_or(DEFAULT_MAX_ERRORS),
            input.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT_SECONDS),
        );
        ExecLimits::new(concurrency, errors, timeout, ctx.production, ids.len())?;
        let snapshot = self
            .fleet
            .current(&self.ctx.gate())
            .ok_or_else(|| AppError::validation("Load the fleet first"))?;
        let nodes: Vec<_> = ids
            .iter()
            .map(|id| {
                snapshot
                    .rows
                    .iter()
                    .find(|n| &n.id == id)
                    .ok_or_else(|| AppError::validation("A target is not in the loaded fleet"))
            })
            .collect::<Result<_, _>>()?;
        let row = document_row(key).ok_or_else(|| AppError::unsupported("Unknown document"))?;

        let session = self.ctx.session().await?;
        let scope = session.scope();
        let identity = self.aws.caller_identity(&scope).await?;
        if identity.account_id != ctx.account_id {
            return Err(AppError::context_invalidated(
                "The account differs from the selected context",
            ));
        }
        let doc = self.aws.describe_document(&scope, &row.name).await?;
        if !session.is_current() {
            return Err(AppError::context_invalidated("The context changed"));
        }
        let usable = doc.name == row.name
            && doc.status == "Active"
            && doc.document_type == "Command"
            && class_of_document(&doc.name) != DocumentClass::Unknown
            && is_numeric_version(&doc.version);
        if !usable {
            return Err(AppError::unsupported(
                "The document is not Active, not a Command document or has no numeric version",
            ));
        }
        if !doc.parameter_names.contains(&row.parameter) {
            return Err(AppError::validation("Parameters do not match the document"));
        }
        let mut targets = Vec::new();
        let mut excluded = Vec::new();
        // A preset is for one platform family: the plan stores it as the platform list, so the
        // re-resolution before send applies the same rule.
        let platform_types = if preset.is_some() {
            vec!["Linux".to_owned()]
        } else {
            doc.platform_types.clone()
        };
        for node in nodes {
            match classify_target(node, &platform_types) {
                Ok(t) => targets.push(t),
                Err(reason) => excluded.push(ExcludedTarget {
                    reason: if preset.is_some() && reason == ExcludeReason::PlatformMismatch {
                        ExcludeReason::PresetPlatform
                    } else {
                        reason
                    },
                    id: node.id.clone(),
                }),
            }
        }
        if targets.is_empty() {
            let why: Vec<String> = excluded
                .iter()
                .map(|e| format!("{}:{}", e.id, reason_code(e.reason)))
                .collect();
            return Err(AppError::new(
                ErrorKind::Validation,
                "No target can run this document",
                &why.join(","),
                true,
            ));
        }
        let limits = ExecLimits::new(concurrency, errors, timeout, ctx.production, targets.len())?;
        let now = self.clock.now();
        let counter = {
            let mut st = self.lock();
            st.counter += 1;
            st.counter
        };
        let plan = Plan {
            id: PlanId::from_hex32(&new_token(counter))?,
            created: now,
            expires: now + PLAN_TTL,
            generation: ctx.generation,
            context: ctx.clone(),
            document_key: key,
            document_name: doc.name,
            document_owner: doc.owner,
            document_version: doc.version,
            document_hash: doc.hash,
            document_hash_type: doc.hash_type,
            platform_types,
            class: patch.as_ref().map_or(row.class, PatchParams::class),
            parameters: patch.as_ref().map_or_else(
                || BTreeMap::from([(row.parameter.clone(), lines)]),
                PatchParams::parameters,
            ),
            targets,
            excluded,
            limits,
            preset,
        };
        let mut req =
            AuditRequest::new(AuditAction::PlanCreated, OpClass::Inspect).with_context(&ctx);
        req.targets = plan.target_ids();
        req.exec = Some(base_audit(&plan));
        self.audit
            .record_outcome(req, Outcome::Success, None)
            .await?;
        let view = plan.view(now);
        let mut st = self.lock();
        st.plans.retain(|p| p.generation == ctx.generation);
        st.plans.push(plan);
        while st.plans.len() > MAX_PLANS {
            st.plans.remove(0);
        }
        Ok(view)
    }

    // ------------------------------------------------------------ execute

    /// Run a stored plan once. The only input is the plan id. Returns the run, which is in
    /// `OutcomeUnknown` when the send may or may not have reached AWS (never retried).
    pub async fn execute_plan(&self, plan_id: &str) -> Result<RunView, AppError> {
        let id = PlanId::parse(plan_id)?;
        let current = self.sync().await;
        if current.as_ref().is_some_and(|c| c.read_only) {
            return Err(AppError::read_only_context());
        }
        // Single use: the plan leaves the store before anything else can fail.
        let plan = {
            let mut st = self.lock();
            let i = st
                .plans
                .iter()
                .position(|p| p.id == id)
                .ok_or_else(AppError::plan_not_found)?;
            st.plans.remove(i)
        };
        if plan.is_expired(self.clock.now()) {
            return Err(AppError::plan_expired());
        }
        let ctx = current
            .filter(|c| c.generation == plan.generation)
            .ok_or_else(|| AppError::context_invalidated("The context changed since the plan"))?;
        if ctx.read_only {
            return Err(AppError::read_only_context());
        }
        self.require_mode(&ctx)?;
        let session = self.ctx.session().await?;
        let scope = session.scope();
        let identity = self.aws.caller_identity(&scope).await?;
        if identity.account_id != ctx.account_id || identity.account_id != plan.context.account_id {
            return Err(AppError::context_invalidated(
                "The account differs from the selected context",
            ));
        }
        self.check_targets(&session, &plan).await?;

        let mut intent =
            AuditRequest::new(AuditAction::ExecuteConfirmed, OpClass::Execute).with_context(&ctx);
        intent.targets = plan.target_ids();
        intent.exec = Some(base_audit(&plan));
        self.audit.record_intent(intent.clone()).await?;

        let request = send_request(&plan);
        let sent_at = self.clock.now();
        let result = self.aws.send_command(&scope, &request).await;
        let (command_id, outcome, kind, failure) = match result {
            Ok(info) if info.command_id.len() == 36 => {
                (Some(info.command_id), Outcome::Success, None, None)
            }
            Ok(_) => {
                let e = AppError::outcome_unknown("The response had no valid command ID");
                (
                    None,
                    Outcome::Failure,
                    Some(ErrorKind::OutcomeUnknown),
                    Some(e),
                )
            }
            Err(e) if matches!(e.kind, ErrorKind::Network | ErrorKind::Internal) => {
                let unknown = AppError::outcome_unknown(&e.detail_redacted);
                (
                    None,
                    Outcome::Failure,
                    Some(ErrorKind::OutcomeUnknown),
                    Some(unknown),
                )
            }
            Err(e) => (None, Outcome::Failure, Some(e.kind), Some(e)),
        };
        let mut sent = AuditRequest {
            action: AuditAction::CommandSent,
            ..intent
        };
        sent.session_id = command_id.clone();
        if self
            .audit
            .record_outcome(sent, outcome, kind)
            .await
            .is_err()
        {
            self.warn("The audit outcome of the command could not be written");
        }
        let unknown = kind == Some(ErrorKind::OutcomeUnknown);
        if let (Some(e), false) = (failure.clone(), unknown) {
            return Err(e);
        }
        if !session.is_current() {
            // The command exists. The audit file has its ID. The UI result is dropped.
            return Err(AppError::context_invalidated(
                "The context changed while the command was sent",
            ));
        }
        let run = Run {
            plan_id: plan.id.clone(),
            context: ctx.clone(),
            document_name: plan.document_name.clone(),
            comment: plan.comment(),
            targets: plan.targets.clone(),
            audit_base: base_audit(&plan),
            sent_at,
            state: if unknown {
                RunState::OutcomeUnknown
            } else {
                RunState::Sent
            },
            command_id,
            polls_done: 0,
            next_poll: sent_at + time::Duration::seconds(poll_delay_seconds(0)),
            calls: 0,
            command_status: "Pending".to_owned(),
            command_details: "Pending".to_owned(),
            counts: [0; 4],
            nodes: Vec::new(),
            finish_audited: false,
            denied: None,
            notice: failure.map(|e| e.user_message),
            preset: plan.preset.as_ref().map(|p| (p.id, p.rows.len())),
        };
        let view = run.view(self.clock.now());
        self.lock().runs.push(run);
        Ok(view)
    }

    // ------------------------------------------------------------ monitor

    /// One poll, if due. Never faster than the schedule, whatever the caller does.
    pub async fn poll_command(&self, run_id: &str) -> Result<RunView, AppError> {
        let id = PlanId::parse(run_id)?;
        self.sync().await;
        let now = self.clock.now();
        let command_id = {
            let mut st = self.lock();
            let run = st
                .runs
                .iter_mut()
                .find(|r| r.plan_id == id)
                .ok_or_else(unknown_run)?;
            let Some(cid) = run.command_id.clone().filter(|_| run.polls()) else {
                return Ok(run.view(now));
            };
            if now < run.next_poll {
                return Ok(run.view(now));
            }
            // Reserve the slot so a second caller cannot poll at the same time.
            run.next_poll = now + time::Duration::seconds(poll_delay_seconds(0));
            cid
        };
        let session = self.ctx.session().await?;
        let scope = session.scope();
        let mut calls = 1u32;
        let mut denied = None;
        let mut command = None;
        let first = self
            .aws
            .list_commands(
                &scope,
                &ListCommandsRequest {
                    command_id: Some(command_id.clone()),
                    ..ListCommandsRequest::default()
                },
            )
            .await;
        match first {
            Ok(page) => command = page.items.into_iter().next(),
            Err(e) if e.kind == ErrorKind::AccessDenied => denied = e.denied_action(),
            Err(e) if e.kind == ErrorKind::Validation => {
                if !session.is_current() {
                    return Err(AppError::cancelled());
                }
                let mut st = self.lock();
                if let Some(run) = st.runs.iter_mut().find(|r| r.plan_id == id) {
                    run.calls += calls;
                    run.state = RunState::MonitorError;
                    run.notice = Some(e.user_message.clone());
                    return Ok(run.view(now));
                }
                return Err(unknown_run());
            }
            Err(e) => {
                self.note_poll_failure(&id, calls);
                return Err(e);
            }
        }
        let mut items = Vec::new();
        let mut token: Option<String> = None;
        let mut listed = false;
        for _ in 0..POLL_MAX_INVOCATION_PAGES {
            calls += 1;
            match self
                .aws
                .list_command_invocations(&scope, &command_id, token.as_deref())
                .await
            {
                Ok(page) => {
                    listed = true;
                    items.extend(page.items);
                    token = page.next_token;
                    if token.is_none() {
                        break;
                    }
                }
                Err(e) if e.kind == ErrorKind::AccessDenied => {
                    denied = denied.or_else(|| e.denied_action());
                    break;
                }
                Err(e) if e.kind == ErrorKind::Validation && token.is_some() => {
                    // InvalidNextToken: keep what was read and try again at the next poll.
                    break;
                }
                Err(e) => {
                    self.note_poll_failure(&id, calls);
                    return Err(e);
                }
            }
        }
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        let finished_audit = self.apply_poll(&id, calls, command, items, listed, denied);
        if let Some((req, outcome)) = finished_audit {
            if self.audit.record_outcome(req, outcome, None).await.is_err() {
                self.warn("The audit record of the finished command could not be written");
            }
        }
        let st = self.lock();
        st.runs
            .iter()
            .find(|r| r.plan_id == id)
            .map(|r| r.view(self.clock.now()))
            .ok_or_else(unknown_run)
    }

    /// Output of one node, on demand. Cut at 24,000 and 8,000 characters and redacted.
    pub async fn get_invocation_output(
        &self,
        run_id: &str,
        node_id: &str,
    ) -> Result<OutputView, AppError> {
        let id = PlanId::parse(run_id)?;
        validate_node_id(node_id)?;
        self.sync().await;
        let (command_id, sent_at) = {
            let st = self.lock();
            let run = st
                .runs
                .iter()
                .find(|r| r.plan_id == id)
                .ok_or_else(unknown_run)?;
            if !run.targets.iter().any(|t| t.id == node_id) {
                return Err(AppError::validation("The node is not a target of this run"));
            }
            let cid = run
                .command_id
                .clone()
                .ok_or_else(|| AppError::validation("The run has no command ID"))?;
            (cid, run.sent_at)
        };
        let session = self.ctx.session().await?;
        let result = self
            .aws
            .get_command_invocation(&session.scope(), &command_id, node_id)
            .await;
        self.add_calls(&id, 1);
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        match result {
            Ok(out) => {
                let state = classify_invocation(&out.status, &out.status_details);
                let stdout_truncated = out.stdout.chars().count() >= STDOUT_LIMIT;
                let stderr_truncated = out.stderr.chars().count() >= STDERR_LIMIT;
                Ok(OutputView {
                    node_id: node_id.to_owned(),
                    state,
                    status: redact(&out.status),
                    status_details: redact(&out.status_details),
                    stdout: cut_chars(&redact(&out.stdout), STDOUT_LIMIT).0,
                    stderr: cut_chars(&redact(&out.stderr), STDERR_LIMIT).0,
                    stdout_truncated,
                    stderr_truncated,
                    not_visible_yet: false,
                })
            }
            Err(e)
                if e.kind == ErrorKind::Validation
                    && e.detail_redacted.contains(INVOCATION_DOES_NOT_EXIST)
                    && self.clock.now() - sent_at < NOT_VISIBLE_WINDOW =>
            {
                Ok(OutputView {
                    node_id: node_id.to_owned(),
                    state: InvocationState::NotVisibleYet,
                    status: String::new(),
                    status_details: String::new(),
                    stdout: String::new(),
                    stderr: String::new(),
                    stdout_truncated: false,
                    stderr_truncated: false,
                    not_visible_yet: true,
                })
            }
            Err(e) => Err(e),
        }
    }

    /// Parsed results of one node of a connectivity run of this session. Refuses any other run
    /// and any node that is not a target, with no AWS call. One `GetCommandInvocation` call.
    pub async fn get_connectivity_result(
        &self,
        run_id: &str,
        node_id: &str,
    ) -> Result<ConnectivityNodeResult, AppError> {
        let id = PlanId::parse(run_id)?;
        validate_node_id(node_id)?;
        let rows = {
            let st = self.lock();
            let run = st
                .runs
                .iter()
                .find(|r| r.plan_id == id)
                .ok_or_else(unknown_run)?;
            run.preset
                .map(|(_, n)| n)
                .ok_or_else(|| AppError::validation("The run is not a connectivity check"))?
        };
        let out = self.get_invocation_output(run_id, node_id).await?;
        let parsed = parse_connectivity_output(rows, &out.stdout);
        Ok(ConnectivityNodeResult {
            node_id: out.node_id,
            state: out.state,
            status: out.status,
            status_details: out.status_details,
            not_visible_yet: out.not_visible_yet,
            tool: parsed.tool,
            tool_missing: parsed.tool_missing,
            truncated: parsed.truncated || out.stdout_truncated,
            results: parsed.results,
            raw_stdout: strip_display_controls(&out.stdout),
            raw_stderr: strip_display_controls(&out.stderr),
        })
    }

    // ------------------------------------------------------------ cancel and find

    /// Ask AWS to cancel a command this session sent. Allowed with execute mode off (cancel
    /// reduces impact), refused in a read-only context. The state is "requested" until a poll
    /// reports a terminal state. The app never calls this by itself.
    pub async fn cancel_command(
        &self,
        run_id: &str,
        node_ids: Option<&[String]>,
    ) -> Result<RunView, AppError> {
        let id = PlanId::parse(run_id)?;
        if let Some(n) = node_ids {
            if n.is_empty() || n.len() > MAX_TARGETS {
                return Err(AppError::validation("Select between 1 and 50 nodes"));
            }
            n.iter().try_for_each(|i| validate_node_id(i))?;
        }
        let ctx = self.sync().await.ok_or_else(no_context)?;
        if ctx.read_only {
            return Err(AppError::read_only_context());
        }
        let (command_id, base, all_ids) = {
            let st = self.lock();
            let run = st
                .runs
                .iter()
                .find(|r| r.plan_id == id)
                .ok_or_else(unknown_run)?;
            if let Some(n) = node_ids {
                if n.iter().any(|i| !run.targets.iter().any(|t| &t.id == i)) {
                    return Err(AppError::validation("A node is not a target of this run"));
                }
            }
            let cid = run
                .command_id
                .clone()
                .ok_or_else(|| AppError::validation("The run has no command ID"))?;
            if run.state == RunState::Finished {
                return Err(AppError::validation("The command already finished"));
            }
            let ids: Vec<String> = run.targets.iter().map(|t| t.id.clone()).collect();
            (cid, run.audit_base.clone(), ids)
        };
        let session = self.ctx.session().await?;
        let mut req =
            AuditRequest::new(AuditAction::CancelRequested, OpClass::Execute).with_context(&ctx);
        req.targets = node_ids.map_or(all_ids, <[String]>::to_vec);
        req.session_id = Some(command_id.clone());
        req.exec = Some(base);
        self.audit.record_intent(req.clone()).await?;
        let result = self
            .aws
            .cancel_command(&session.scope(), &command_id, node_ids)
            .await;
        let (outcome, kind) = match &result {
            Ok(()) => (Outcome::Success, None),
            Err(e) => (Outcome::Failure, Some(e.kind)),
        };
        if self.audit.record_outcome(req, outcome, kind).await.is_err() {
            self.warn("The audit outcome of the cancel request could not be written");
        }
        let now = self.clock.now();
        let mut st = self.lock();
        let run = st
            .runs
            .iter_mut()
            .find(|r| r.plan_id == id)
            .ok_or_else(unknown_run)?;
        match result {
            Ok(()) => {
                if run.state != RunState::Finished {
                    run.state = RunState::CancelRequested;
                }
                Ok(run.view(now))
            }
            Err(e) => Err(AppError::new(
                e.kind,
                CANCEL_NOT_CONFIRMED,
                &e.detail_redacted,
                true,
            )),
        }
    }

    /// Search `ListCommands` for the plan's `Comment` marker after an unknown send. Bounded to
    /// 5 pages. Never resends.
    pub async fn find_command(&self, run_id: &str) -> Result<RunView, AppError> {
        let id = PlanId::parse(run_id)?;
        let ctx = self.sync().await.ok_or_else(no_context)?;
        let (sent_at, document, comment, base, targets) = {
            let st = self.lock();
            let run = st
                .runs
                .iter()
                .find(|r| r.plan_id == id)
                .ok_or_else(unknown_run)?;
            if run.state != RunState::OutcomeUnknown {
                return Err(AppError::validation("The outcome of this run is known"));
            }
            let ids: Vec<String> = run.targets.iter().map(|t| t.id.clone()).collect();
            (
                run.sent_at,
                run.document_name.clone(),
                run.comment.clone(),
                run.audit_base.clone(),
                ids,
            )
        };
        let session = self.ctx.session().await?;
        let scope = session.scope();
        let mut token: Option<String> = None;
        let mut found = None;
        let mut calls = 0;
        for _ in 0..FIND_MAX_PAGES {
            calls += 1;
            let page = self
                .aws
                .list_commands(
                    &scope,
                    &ListCommandsRequest {
                        command_id: None,
                        invoked_after: Some(sent_at - FIND_SKEW),
                        document_name: Some(document.clone()),
                        next_token: token.clone(),
                        ..ListCommandsRequest::default()
                    },
                )
                .await;
            let page = match page {
                Ok(p) => p,
                Err(e) => {
                    self.add_calls(&id, calls);
                    return Err(e);
                }
            };
            found = page.items.into_iter().find(|c| c.comment == comment);
            token = page.next_token;
            if found.is_some() || token.is_none() {
                break;
            }
        }
        self.add_calls(&id, calls);
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        let now = self.clock.now();
        let Some(command) = found else {
            let mut st = self.lock();
            let run = st
                .runs
                .iter_mut()
                .find(|r| r.plan_id == id)
                .ok_or_else(unknown_run)?;
            run.notice = Some(NOT_FOUND_TEXT.to_owned());
            return Ok(run.view(now));
        };
        let mut req =
            AuditRequest::new(AuditAction::CommandSent, OpClass::Execute).with_context(&ctx);
        req.targets = targets;
        req.session_id = Some(command.command_id.clone());
        req.exec = Some(base);
        if self
            .audit
            .record_outcome(req, Outcome::Success, None)
            .await
            .is_err()
        {
            self.warn("The audit record of the found command could not be written");
        }
        let mut st = self.lock();
        let run = st
            .runs
            .iter_mut()
            .find(|r| r.plan_id == id)
            .ok_or_else(unknown_run)?;
        run.command_id = Some(command.command_id);
        run.state = RunState::Monitoring;
        run.notice = None;
        run.next_poll = now + time::Duration::seconds(poll_delay_seconds(0));
        Ok(run.view(now))
    }

    // ------------------------------------------------------------ internals

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn warn(&self, text: &str) {
        self.lock().warnings.push(text.to_owned());
    }

    fn add_calls(&self, id: &PlanId, n: u32) {
        if let Some(r) = self.lock().runs.iter_mut().find(|r| &r.plan_id == id) {
            r.calls += n;
        }
    }

    /// A failed poll still counts, and the schedule moves on so the interval widens.
    fn note_poll_failure(&self, id: &PlanId, calls: u32) {
        let now = self.clock.now();
        if let Some(r) = self.lock().runs.iter_mut().find(|r| &r.plan_id == id) {
            r.calls += calls;
            r.polls_done += 1;
            r.next_poll = now + time::Duration::seconds(poll_delay_seconds(r.polls_done));
        }
    }

    fn mode_status_for(&self, ctx: &Context, now: OffsetDateTime) -> ModeStatus {
        match &self.lock().mode {
            Some(m) if m.context.generation == ctx.generation && now < m.until => ModeStatus::On {
                seconds_left: (m.until - now).whole_seconds(),
            },
            _ => ModeStatus::Off,
        }
    }

    fn require_mode(&self, ctx: &Context) -> Result<(), AppError> {
        match self.mode_status_for(ctx, self.clock.now()) {
            ModeStatus::On { .. } => Ok(()),
            ModeStatus::Off => Err(AppError::execute_mode_off()),
        }
    }

    fn mode_request(&self, ctx: &Context, mode: &str) -> AuditRequest {
        let mut req =
            AuditRequest::new(AuditAction::ExecuteModeChanged, OpClass::Execute).with_context(ctx);
        req.exec = Some(ExecAudit {
            mode: Some(mode.to_owned()),
            ..ExecAudit::default()
        });
        req
    }

    async fn audit_mode_best_effort(&self, ctx: &Context, mode: &str) {
        let req = self.mode_request(ctx, mode);
        if self
            .audit
            .record_outcome(req, Outcome::Success, None)
            .await
            .is_err()
        {
            self.warn("The audit record of the execute mode change could not be written");
        }
    }

    /// Bring the registries in line with the current context: a context change turns the mode
    /// off and drops runs (polling stops, nothing is cancelled, command IDs stay in the audit
    /// file); expiry turns the mode off. Returns the current context.
    async fn sync(&self) -> Option<Context> {
        let current = self.ctx.current();
        let now = self.clock.now();
        let ended = {
            let mut st = self.lock();
            let generation = current.as_ref().map(|c| c.generation);
            st.runs.retain(|r| Some(r.context.generation) == generation);
            let reason = match &st.mode {
                Some(m) if Some(m.context.generation) != generation => Some("context_changed"),
                Some(m) if now >= m.until => Some("expired"),
                _ => None,
            };
            reason.and_then(|r| st.mode.take().map(|m| (m.context, r)))
        };
        if let Some((ctx, reason)) = ended {
            self.audit_mode_best_effort(&ctx, reason).await;
        }
        current
    }

    /// Re-read the fleet and compare the set that can run the plan with the plan's set.
    async fn check_targets(&self, session: &Session, plan: &Plan) -> Result<(), AppError> {
        let snapshot = self
            .fleet
            .load_session(session)
            .await?
            .ok_or_else(|| AppError::context_invalidated("The context changed"))?;
        let mut now_ok: Vec<PlanTarget> = Vec::new();
        let ids = plan
            .targets
            .iter()
            .map(|t| &t.id)
            .chain(plan.excluded.iter().map(|e| &e.id));
        for id in ids {
            if let Some(node) = snapshot.rows.iter().find(|n| &n.id == id) {
                if let Ok(t) = classify_target(node, &plan.platform_types) {
                    now_ok.push(t);
                }
            }
        }
        let key = |t: &PlanTarget| (t.id.clone(), t.platform.clone());
        let mut planned: Vec<_> = plan.targets.iter().map(key).collect();
        let mut fresh: Vec<_> = now_ok.iter().map(key).collect();
        planned.sort_unstable();
        fresh.sort_unstable();
        if planned == fresh {
            return Ok(());
        }
        let list = |v: &[(String, String)]| {
            v.iter()
                .map(|(i, p)| format!("{i}/{p}"))
                .collect::<Vec<_>>()
                .join(",")
        };
        Err(AppError::targets_changed(&format!(
            "planned=[{}]; now=[{}]",
            list(&planned),
            list(&fresh)
        )))
    }

    /// Store the poll result. Returns the audit request when this poll ended the run.
    fn apply_poll(
        &self,
        id: &PlanId,
        calls: u32,
        command: Option<crate::ports::CommandInfo>,
        items: Vec<crate::ports::InvocationInfo>,
        listed: bool,
        denied: Option<DeniedAction>,
    ) -> Option<(AuditRequest, Outcome)> {
        let now = self.clock.now();
        let mut st = self.lock();
        let run = st.runs.iter_mut().find(|r| &r.plan_id == id)?;
        run.calls += calls;
        run.polls_done += 1;
        run.next_poll = now + time::Duration::seconds(poll_delay_seconds(run.polls_done));
        run.denied = denied;
        if let Some(c) = &command {
            run.command_status.clone_from(&c.status);
            run.command_details.clone_from(&c.status_details);
            run.counts = [
                c.target_count,
                c.completed_count,
                c.error_count,
                c.delivery_timed_out_count,
            ];
        }
        if listed {
            let in_window = now - run.sent_at < NOT_VISIBLE_WINDOW;
            let mut nodes: Vec<NodeRow> = items
                .into_iter()
                .filter(|i| run.targets.iter().any(|t| t.id == i.instance_id))
                .map(|i| NodeRow {
                    name: run
                        .targets
                        .iter()
                        .find(|t| t.id == i.instance_id)
                        .and_then(|t| t.name.as_deref().map(redact)),
                    state: classify_invocation(&i.status, &i.status_details),
                    status: redact(&i.status),
                    status_details: redact(&i.status_details),
                    id: i.instance_id,
                })
                .collect();
            if in_window {
                for t in &run.targets {
                    if !nodes.iter().any(|n| n.id == t.id) {
                        nodes.push(NodeRow {
                            id: t.id.clone(),
                            name: t.name.as_deref().map(redact),
                            state: InvocationState::NotVisibleYet,
                            status: String::new(),
                            status_details: String::new(),
                        });
                    }
                }
            }
            run.nodes = nodes;
            // The counters come from the invocation statuses, so the final poll shows the end state.
            let count = |f: fn(&InvocationState) -> bool| {
                u32::try_from(run.nodes.iter().filter(|n| f(&n.state)).count()).unwrap_or(u32::MAX)
            };
            run.counts[1] = count(|s| matches!(s, InvocationState::Success));
            run.counts[2] = count(|s| {
                matches!(
                    s,
                    InvocationState::Failed
                        | InvocationState::TimedOut
                        | InvocationState::Cancelled
                        | InvocationState::Undeliverable
                        | InvocationState::Terminated
                )
            });
            run.counts[3] = count(|s| matches!(s, InvocationState::DeliveryTimedOut));
        }
        let cmd_done = is_command_terminal(&run.command_status, &run.command_details);
        let nodes_done = run.nodes.iter().all(|n| n.state.is_terminal());
        if cmd_done && nodes_done {
            run.state = RunState::Finished;
            run.notice = None;
        } else if run.state != RunState::CancelRequested {
            run.state = RunState::Monitoring;
        }
        if run.state != RunState::Finished || run.finish_audited {
            return None;
        }
        run.finish_audited = true;
        let mut exec = run.audit_base.clone();
        exec.command_status = Some(run.command_status.clone());
        exec.command_status_details = Some(run.command_details.clone());
        let mut req = AuditRequest::new(AuditAction::ExecutionFinished, OpClass::Execute)
            .with_context(&run.context);
        req.targets = run.targets.iter().map(|t| t.id.clone()).collect();
        req.session_id = run.command_id.clone();
        req.exec = Some(exec);
        let outcome =
            if crate::domain::remote_exec::normalise_status(&run.command_status) == "success" {
                Outcome::Success
            } else {
                Outcome::Failure
            };
        Some((req, outcome))
    }
}

fn no_context() -> AppError {
    AppError::validation("No context selected")
}

fn unknown_run() -> AppError {
    AppError::validation("Unknown run")
}

fn is_numeric_version(v: &str) -> bool {
    !v.is_empty() && !v.starts_with('0') && v.bytes().all(|b| b.is_ascii_digit())
}

fn reason_code(r: ExcludeReason) -> &'static str {
    match r {
        ExcludeReason::NotManaged => "not_managed",
        ExcludeReason::NotOnline => "not_online",
        ExcludeReason::PlatformMismatch => "platform_mismatch",
        ExcludeReason::PresetPlatform => "preset_platform",
    }
}

/// Fields every audit record of a plan carries. Parameter names and the digest only, never values.
fn base_audit(plan: &Plan) -> ExecAudit {
    ExecAudit {
        plan_hash: Some(plan.plan_hash()),
        document_name: Some(plan.document_name.clone()),
        document_version: Some(plan.document_version.clone()),
        parameter_names: plan.parameters.keys().cloned().collect(),
        parameters_sha256: Some(plan.parameters_sha256()),
        command_status: None,
        command_status_details: None,
        mode: None,
        preset: plan.preset.as_ref().map(|p| p.id.to_owned()),
    }
}

/// Parameter schema of a Command document: from the content when `GetDocument` gave it, else what
/// `DescribeDocument` lists. The flag is true in the second case.
fn command_schema(doc: &crate::ports::AutomationDocument) -> (String, Vec<ParamSpec>, bool) {
    match doc
        .content
        .as_deref()
        .and_then(|c| parse_document_content(c).ok())
    {
        Some(s) => {
            let description = if s.description.is_empty() {
                doc.description.clone()
            } else {
                s.description
            };
            (description, s.parameters, false)
        }
        None => {
            let mut params = doc.described_params.clone();
            params.sort_by(|a, b| a.name.cmp(&b.name));
            (doc.description.clone(), params, true)
        }
    }
}
/// Platforms a document runs on. A document that lists none is offered to every platform.
fn document_platforms(doc: &crate::ports::AutomationDocument) -> Vec<String> {
    if doc.platform_types.is_empty() {
        ["Linux", "Windows", "MacOS"].map(str::to_owned).to_vec()
    } else {
        doc.platform_types.clone()
    }
}
impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> RemoteExecService<A, C, S, K> {
    // ------------------------------------------------------------ any Command document
    /// Command documents of one owner (ADR-0014 amendment 2). Pages are read to the end (at most
    /// `MAX_DOC_PAGES_PER_CALL` per call, the token continues), filtered by the search text.
    pub async fn list_command_documents(
        &self,
        owner: &str,
        search: &str,
        next_token: Option<&str>,
    ) -> Result<DocListView, AppError> {
        let owner = DocOwner::parse(owner)?;
        validate_search(search)?;
        if let Some(t) = next_token {
            validate_page_token(t)?;
        }
        let ctx = self.sync().await.ok_or_else(no_context)?;
        let session = self.ctx.session().await?;
        let needle = search.trim().to_lowercase();
        let started = std::time::Instant::now();
        let mut calls = 0u32;
        let mut items = Vec::new();
        let mut token = next_token.map(str::to_owned);
        for _ in 0..if needle.is_empty() {
            1
        } else {
            SEARCH_PAGES_PER_CALL
        } {
            let page = self
                .aws
                .list_command_documents(&session.scope(), owner, token.as_deref())
                .await?;
            calls += 1;
            token = page.next_token;
            items.extend(
                page.items
                    .into_iter()
                    .filter(|d| owner.keeps(&d.owner, &ctx.account_id))
                    .filter(|d| needle.is_empty() || d.name.to_lowercase().contains(&needle))
                    .map(|d| DocSummaryView {
                        api_name: api_document_name(
                            &d.name,
                            &d.owner,
                            &ctx.account_id,
                            ctx.region.as_str(),
                        ),
                        name: crate::redact::redact_name(&d.name),
                        owner: crate::redact::redact_name(&d.owner),
                        version: crate::redact::redact_name(&d.document_version),
                        platform_types: d
                            .platform_types
                            .iter()
                            .map(|p| crate::redact::redact_name(p))
                            .collect(),
                    }),
            );
            if token.is_none() {
                break;
            }
        }
        crate::applog::info(
            "commands",
            &format!(
                "command documents listed: owner={owner:?} search_len={} matches={} more={} list_calls={calls} ms={}",
                needle.len(),
                items.len(),
                token.is_some(),
                started.elapsed().as_millis()
            ),
        );
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        Ok(DocListView {
            items,
            next_token: token,
        })
    }
    /// Description and parameter schema of one Command document version.
    pub async fn describe_command_document(
        &self,
        name: &str,
        version: &str,
    ) -> Result<DocView, AppError> {
        validate_document_name(name)?;
        validate_version_choice(version)?;
        self.sync().await.ok_or_else(no_context)?;
        let session = self.ctx.session().await?;
        let started = std::time::Instant::now();
        let doc = self
            .aws
            .describe_command_document(&session.scope(), name, version)
            .await?;
        crate::applog::info(
            "commands",
            &format!(
                "command document described: describe_calls=1 ms={}",
                started.elapsed().as_millis()
            ),
        );
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        if doc.document_type != "Command" {
            return Err(AppError::unsupported("This is not a Run Command document"));
        }
        let (description, params, limited) = command_schema(&doc);
        crate::applog::info(
            "commands",
            &format!(
                "command document described: parameters={} schema_limited={limited}",
                params.len()
            ),
        );
        Ok(DocView {
            name: crate::redact::redact_name(&doc.name),
            owner: crate::redact::redact_name(&doc.owner),
            version: crate::redact::redact_name(&doc.version),
            status: crate::redact::redact_name(&doc.status),
            description: crate::redact::redact_name(&description),
            schema_version: String::new(),
            platform_types: document_platforms(&doc)
                .iter()
                .map(|p| crate::redact::redact_name(p))
                .collect(),
            assume_role_declared: false,
            parameters: params.iter().map(ParamSpecView::from).collect(),
            schema_limited: limited,
        })
    }
    /// Plan any Command document: the same checks, stored plan, review and audit records as
    /// `plan_command`. The version is resolved to a number, parameters are checked against the
    /// schema, targets are filtered by the document's platforms. The effect class is `Unknown`
    /// unless the document is in the reviewed list.
    pub async fn plan_document(&self, input: &DocumentPlanInput) -> Result<PlanView, AppError> {
        validate_document_name(&input.document)?;
        validate_version_choice(&input.version)?;
        let ids = validate_exec_targets(&input.node_ids)?;
        let ctx = self.sync().await.ok_or_else(no_context)?;
        if ctx.read_only {
            return Err(AppError::read_only_context());
        }
        self.require_mode(&ctx)?;
        let (concurrency, errors, timeout) = (
            input.max_concurrency.unwrap_or(DEFAULT_MAX_CONCURRENCY),
            input.max_errors.unwrap_or(DEFAULT_MAX_ERRORS),
            input.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT_SECONDS),
        );
        ExecLimits::new(concurrency, errors, timeout, ctx.production, ids.len())?;
        let snapshot = self
            .fleet
            .current(&self.ctx.gate())
            .ok_or_else(|| AppError::validation("Load the fleet first"))?;
        let nodes: Vec<_> = ids
            .iter()
            .map(|id| {
                snapshot
                    .rows
                    .iter()
                    .find(|n| &n.id == id)
                    .ok_or_else(|| AppError::validation("A target is not in the loaded fleet"))
            })
            .collect::<Result<_, _>>()?;
        let session = self.ctx.session().await?;
        let scope = session.scope();
        let identity = self.aws.caller_identity(&scope).await?;
        if identity.account_id != ctx.account_id {
            return Err(AppError::context_invalidated(
                "The account differs from the selected context",
            ));
        }
        let doc = self
            .aws
            .describe_command_document(&scope, &input.document, &input.version)
            .await?;
        if !session.is_current() {
            return Err(AppError::context_invalidated("The context changed"));
        }
        if doc.status != "Active"
            || doc.document_type != "Command"
            || !is_numeric_doc_version(&doc.version)
        {
            return Err(AppError::unsupported(
                "The document is not Active, not a Run Command document or has no numeric version",
            ));
        }
        let (_, specs, _) = command_schema(&doc);
        let built = build_parameters(&specs, &input.parameters)?;
        let platform_types = document_platforms(&doc);
        let mut targets = Vec::new();
        let mut excluded = Vec::new();
        for node in nodes {
            match classify_target(node, &platform_types) {
                Ok(t) => targets.push(t),
                Err(reason) => excluded.push(ExcludedTarget {
                    reason,
                    id: node.id.clone(),
                }),
            }
        }
        if targets.is_empty() {
            let why: Vec<String> = excluded
                .iter()
                .map(|e| format!("{}:{}", e.id, reason_code(e.reason)))
                .collect();
            return Err(AppError::new(
                ErrorKind::Validation,
                "No target can run this document",
                &why.join(","),
                true,
            ));
        }
        let limits = ExecLimits::new(concurrency, errors, timeout, ctx.production, targets.len())?;
        let now = self.clock.now();
        let counter = {
            let mut st = self.lock();
            st.counter += 1;
            st.counter
        };
        // Only the values the user gave are sent. A parameter left blank takes the document's
        // default on the node, so a default the API may not accept as text is never sent.
        let parameters = built.sent;
        let plan = Plan {
            id: PlanId::from_hex32(&new_token(counter))?,
            created: now,
            expires: now + PLAN_TTL,
            generation: ctx.generation,
            context: ctx.clone(),
            document_key: DocumentKey::Custom,
            // The name as it was asked for: an ARN stays an ARN, so a shared document resolves.
            document_name: input.document.clone(),
            class: class_of_document(doc.name.as_str()),
            document_owner: doc.owner,
            document_version: doc.version,
            document_hash: doc.hash,
            document_hash_type: doc.hash_type,
            platform_types,
            parameters,
            targets,
            excluded,
            limits,
            preset: None,
        };
        let mut req =
            AuditRequest::new(AuditAction::PlanCreated, OpClass::Inspect).with_context(&ctx);
        req.targets = plan.target_ids();
        req.exec = Some(base_audit(&plan));
        self.audit
            .record_outcome(req, Outcome::Success, None)
            .await?;
        crate::applog::info(
            "commands",
            &format!(
                "document plan created: parameters={} targets={} excluded={}",
                plan.parameters.len(),
                plan.targets.len(),
                plan.excluded.len()
            ),
        );
        let view = plan.view(now);
        let mut st = self.lock();
        st.plans.retain(|p| p.generation == ctx.generation);
        st.plans.push(plan);
        while st.plans.len() > MAX_PLANS {
            st.plans.remove(0);
        }
        Ok(view)
    }
}
/// The request is built from the stored plan alone. `Targets`, output locations and roles are never set.
fn send_request(plan: &Plan) -> SendCommandRequest {
    let sha256 = plan.document_hash_type == "Sha256";
    SendCommandRequest {
        document_name: plan.document_name.clone(),
        document_version: plan.document_version.clone(),
        document_hash: sha256.then(|| plan.document_hash.clone()),
        document_hash_type: sha256.then(|| plan.document_hash_type.clone()),
        instance_ids: plan.target_ids(),
        parameters: plan.parameters.clone(),
        comment: plan.comment(),
        max_concurrency: plan.limits.max_concurrency.to_string(),
        max_errors: plan.limits.max_errors.to_string(),
        timeout_seconds: plan.limits.timeout_seconds,
    }
}
