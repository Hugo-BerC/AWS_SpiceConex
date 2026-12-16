//! `AutomationService`: SSM Automation runbooks (M20, ADR-0018).
//!
//! Discovery (`ListDocuments`, `DescribeDocument`, `GetDocument`) is Inspect. A run follows the
//! Run Command order: plan (execute mode on, document resolved to a numeric version, parameters
//! validated, one client token per plan) -> review -> execute (plan lookup, single use ->
//! generation -> read-only -> execute mode -> account check -> audit intent, fail closed -> one
//! `StartAutomationExecution`, repeated once with the same token only after a network failure)
//! -> monitor (`GetAutomationExecution` and `DescribeAutomationStepExecutions`, 3 to 15 s apart)
//! -> stop (`StopAutomationExecution`, Cancel). Execute mode is the Run Command switch.
use super::audit::{AuditRequest, AuditService};
use super::context::ContextService;
use super::remote_exec::RemoteExecService;
use super::runs::new_token;
use crate::domain::audit::{rfc3339, AuditAction, ExecAudit, OpClass, Outcome};
use crate::domain::automation::{
    api_document_name, build_parameters, flatten_outputs, is_execution_terminal,
    is_numeric_version, parse_document_content, status_chip, validate_document_name,
    validate_execution_id, validate_page_token, validate_search, validate_status_filter,
    validate_version_choice, AutomationPlan, AutomationPlanView, DocListView, DocOwner,
    DocSummaryView, DocView, ExecutionListView, ExecutionView, ParamSpec, ParamSpecView, StepView,
    ASSUME_ROLE_PARAMETER, CANCEL_TEXT, MAX_PLANS, MAX_RECENT_VIEWS, MAX_STEP_PAGES,
    OUTCOME_UNKNOWN_TEXT, PLAN_LIFETIME, PROBLEM_STATUSES, SEARCH_PAGES_PER_CALL,
};
use crate::domain::context::Context;
use crate::domain::remote_exec::{poll_delay_seconds, PlanId};
use crate::error::{AppError, DeniedAction, ErrorKind};
use crate::ports::{
    AuditSink, AutomationDocument, AutomationExecution, AutomationStep, AwsApi, Clock,
    CredentialSource, ListAutomationExecutionsRequest, StartAutomationRequest,
};
use crate::redact::redact;
use std::sync::{Arc, Mutex, MutexGuard};
use time::OffsetDateTime;

const STOP_NOT_CONFIRMED: &str = "Cancel not confirmed";

/// What the plan form sends. Validated here and again in the domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationPlanInput {
    /// Name or ARN, as the document list gave it.
    pub document: String,
    /// `$DEFAULT`, `$LATEST` or a number.
    pub version: String,
    /// `(name, text)`. A blank text uses the document default.
    pub parameters: Vec<(String, String)>,
}

/// Result of an execute: the execution ID, or an unknown outcome after a failed retry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartResult {
    pub execution_id: Option<String>,
    pub outcome_unknown: bool,
    /// True when the start was repeated once with the same client token.
    pub retried: bool,
    pub notice: Option<String>,
}

/// One execution the user opened in this session.
struct Tracked {
    id: String,
    context: Context,
    started_here: bool,
    audit_base: ExecAudit,
    execution: Option<AutomationExecution>,
    steps: Vec<AutomationStep>,
    steps_error: Option<String>,
    denied: Option<DeniedAction>,
    notice: Option<String>,
    cancel_requested: bool,
    finish_audited: bool,
    polls_done: u32,
    next_poll: OffsetDateTime,
    calls: u32,
    opened: u64,
}

impl Tracked {
    fn terminal(&self) -> bool {
        self.execution
            .as_ref()
            .is_some_and(|e| is_execution_terminal(&e.status))
    }

    fn view(&self, now: OffsetDateTime) -> ExecutionView {
        let mut v = match &self.execution {
            Some(e) => execution_view(e),
            None => ExecutionView {
                execution_id: self.id.clone(),
                parent_execution_id: None,
                document_name: self.audit_base.document_name.clone().unwrap_or_default(),
                document_version: self.audit_base.document_version.clone().unwrap_or_default(),
                status: String::new(),
                chip: "running".to_owned(),
                terminal: false,
                failure_message: None,
                start: None,
                end: None,
                executed_by: None,
                current_step: None,
                current_action: None,
                outputs: Vec::new(),
                steps: Vec::new(),
                steps_error: None,
                cancel_requested: false,
                started_here: false,
                calls: 0,
                next_poll_seconds: 0,
                denied_action: None,
                notice: None,
                cancel_text: CANCEL_TEXT.to_owned(),
            },
        };
        v.steps = self.steps.iter().map(step_view).collect();
        v.steps_error.clone_from(&self.steps_error);
        v.cancel_requested = self.cancel_requested && !v.terminal;
        v.started_here = self.started_here;
        v.calls = self.calls;
        v.next_poll_seconds = if v.terminal {
            0
        } else {
            (self.next_poll - now).whole_seconds().max(0)
        };
        v.denied_action.clone_from(&self.denied);
        v.notice.clone_from(&self.notice);
        v
    }
}

fn time_text(t: Option<OffsetDateTime>) -> Option<String> {
    t.map(rfc3339).filter(|s| !s.is_empty())
}

fn step_view(s: &AutomationStep) -> StepView {
    StepView {
        name: crate::redact::redact_name(&s.name),
        action: crate::redact::redact_name(&s.action),
        status: crate::redact::redact_name(&s.status),
        chip: status_chip(&s.status).to_owned(),
        terminal: is_execution_terminal(&s.status),
        start: time_text(s.start),
        end: time_text(s.end),
        failure_message: s.failure_message.as_deref().map(redact),
        outputs: flatten_outputs(&s.outputs),
    }
}

/// Display model of one execution as AWS returned it. Every string is redacted.
pub fn execution_view(e: &AutomationExecution) -> ExecutionView {
    ExecutionView {
        execution_id: crate::redact::redact_name(&e.execution_id),
        parent_execution_id: e.parent_execution_id.as_deref().map(redact),
        document_name: crate::redact::redact_name(&e.document_name),
        document_version: crate::redact::redact_name(&e.document_version),
        status: crate::redact::redact_name(&e.status),
        chip: status_chip(&e.status).to_owned(),
        terminal: is_execution_terminal(&e.status),
        failure_message: e.failure_message.as_deref().map(redact),
        start: time_text(e.start),
        end: time_text(e.end),
        executed_by: e.executed_by.as_deref().map(redact),
        current_step: e.current_step.as_deref().map(redact),
        current_action: e.current_action.as_deref().map(redact),
        outputs: flatten_outputs(&e.outputs),
        steps: Vec::new(),
        steps_error: None,
        cancel_requested: false,
        started_here: false,
        calls: 0,
        next_poll_seconds: 0,
        denied_action: None,
        notice: None,
        cancel_text: CANCEL_TEXT.to_owned(),
    }
}

#[derive(Default)]
struct State {
    generation: Option<crate::domain::context::Generation>,
    plans: Vec<AutomationPlan>,
    tracked: Vec<Tracked>,
    warnings: Vec<String>,
    counter: u64,
}

pub struct AutomationService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    exec: Arc<RemoteExecService<A, C, S, K>>,
    aws: Arc<A>,
    audit: Arc<AuditService<S, K>>,
    clock: Arc<K>,
    state: Mutex<State>,
}

fn no_context() -> AppError {
    AppError::validation("No context selected")
}

fn unknown_execution() -> AppError {
    AppError::validation("Open the execution first")
}

/// The parameter schema: from the content when `GetDocument` gave it, else what
/// `DescribeDocument` lists. The flag is true in the second case.
fn schema_of(doc: &AutomationDocument) -> (String, String, Vec<ParamSpec>, bool) {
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
            (description, s.schema_version, s.parameters, false)
        }
        None => {
            let mut params = doc.described_params.clone();
            params.sort_by(|a, b| {
                (a.name != ASSUME_ROLE_PARAMETER, &a.name)
                    .cmp(&(b.name != ASSUME_ROLE_PARAMETER, &b.name))
            });
            (doc.description.clone(), String::new(), params, true)
        }
    }
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> AutomationService<A, C, S, K> {
    pub fn new(
        ctx: Arc<ContextService<A, C, S, K>>,
        exec: Arc<RemoteExecService<A, C, S, K>>,
        aws: Arc<A>,
        audit: Arc<AuditService<S, K>>,
        clock: Arc<K>,
    ) -> Self {
        Self {
            ctx,
            exec,
            aws,
            audit,
            clock,
            state: Mutex::new(State::default()),
        }
    }

    pub fn take_warnings(&self) -> Vec<String> {
        std::mem::take(&mut self.lock().warnings)
    }

    // ------------------------------------------------------------ discovery

    /// Automation documents of one owner. With a search text, pages are read until 50 matches
    /// or 10 pages, and the token continues from there.
    pub async fn list_documents(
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
        let ctx = self.sync().ok_or_else(no_context)?;
        let session = self.ctx.session().await?;
        let needle = search.trim().to_lowercase();
        let mut items = Vec::new();
        let mut token = next_token.map(str::to_owned);
        for _ in 0..if needle.is_empty() {
            1
        } else {
            SEARCH_PAGES_PER_CALL
        } {
            let page = self
                .aws
                .list_automation_documents(&session.scope(), owner, token.as_deref())
                .await?;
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
            "automation",
            &format!(
                "documents listed: owner={owner:?} search_len={} matches={} more={}",
                needle.len(),
                items.len(),
                token.is_some()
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

    /// Description and parameter schema of one document version.
    pub async fn describe_document(&self, name: &str, version: &str) -> Result<DocView, AppError> {
        validate_document_name(name)?;
        validate_version_choice(version)?;
        self.sync().ok_or_else(no_context)?;
        let session = self.ctx.session().await?;
        let doc = self
            .aws
            .describe_automation_document(&session.scope(), name, version)
            .await?;
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        let (description, schema_version, params, limited) = schema_of(&doc);
        Ok(DocView {
            name: crate::redact::redact_name(&doc.name),
            owner: crate::redact::redact_name(&doc.owner),
            version: crate::redact::redact_name(&doc.version),
            status: crate::redact::redact_name(&doc.status),
            description: crate::redact::redact_name(&description),
            schema_version: crate::redact::redact_name(&schema_version),
            platform_types: doc
                .platform_types
                .iter()
                .map(|p| crate::redact::redact_name(p))
                .collect(),
            assume_role_declared: params.iter().any(|p| p.name == ASSUME_ROLE_PARAMETER),
            parameters: params.iter().map(ParamSpecView::from).collect(),
            schema_limited: limited,
        })
    }

    // ------------------------------------------------------------ plan

    pub async fn plan(&self, input: &AutomationPlanInput) -> Result<AutomationPlanView, AppError> {
        validate_document_name(&input.document)?;
        validate_version_choice(&input.version)?;
        self.sync();
        let ctx = self.exec.require_execute_mode().await?;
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
            .describe_automation_document(&scope, &input.document, &input.version)
            .await?;
        if !session.is_current() {
            return Err(AppError::context_invalidated("The context changed"));
        }
        if doc.status != "Active"
            || doc.document_type != "Automation"
            || !is_numeric_version(&doc.version)
        {
            return Err(AppError::unsupported(
                "The document is not Active, not an Automation runbook or has no numeric version",
            ));
        }
        let (description, _, specs, _) = schema_of(&doc);
        let built = build_parameters(&specs, &input.parameters)?;
        let assume_role_declared = specs.iter().any(|p| p.name == ASSUME_ROLE_PARAMETER);
        let assume_role = built
            .sent
            .get(ASSUME_ROLE_PARAMETER)
            .and_then(|v| v.first().cloned())
            .or_else(|| {
                built
                    .defaulted
                    .iter()
                    .find(|(n, _)| n == ASSUME_ROLE_PARAMETER)
                    .and_then(|(_, v)| v.first().cloned())
            })
            .filter(|r| !r.trim().is_empty());
        let now = self.clock.now();
        let (c1, c2) = {
            let mut st = self.lock();
            st.counter += 2;
            (st.counter - 1, st.counter)
        };
        let plan = AutomationPlan {
            id: PlanId::from_hex32(&new_token(c1))?,
            created: now,
            expires: now + PLAN_LIFETIME,
            generation: ctx.generation,
            context: ctx.clone(),
            // The name as it was asked for: an ARN stays an ARN, so a shared document resolves.
            document_name: input.document.clone(),
            document_owner: doc.owner,
            document_version: doc.version,
            document_hash: doc.hash,
            document_hash_type: doc.hash_type,
            description,
            parameters: built.sent,
            defaulted: built.defaulted,
            assume_role_declared,
            assume_role,
            client_token: PlanId::from_hex32(&new_token(c2))?.as_str().to_owned(),
        };
        let mut req =
            AuditRequest::new(AuditAction::PlanCreated, OpClass::Inspect).with_context(&ctx);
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

    /// Run a stored plan once. The only input is the plan id.
    pub async fn execute(&self, plan_id: &str) -> Result<StartResult, AppError> {
        let id = PlanId::parse(plan_id)?;
        let current = self.sync();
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
        current
            .filter(|c| c.generation == plan.generation)
            .ok_or_else(|| AppError::context_invalidated("The context changed since the plan"))?;
        let ctx = self.exec.require_execute_mode().await?;
        if ctx.generation != plan.generation {
            return Err(AppError::context_invalidated(
                "The context changed since the plan",
            ));
        }
        let session = self.ctx.session().await?;
        let scope = session.scope();
        let identity = self.aws.caller_identity(&scope).await?;
        if identity.account_id != ctx.account_id || identity.account_id != plan.context.account_id {
            return Err(AppError::context_invalidated(
                "The account differs from the selected context",
            ));
        }
        let mut intent =
            AuditRequest::new(AuditAction::ExecuteConfirmed, OpClass::Execute).with_context(&ctx);
        intent.exec = Some(base_audit(&plan));
        self.audit.record_intent(intent.clone()).await?;

        let request = StartAutomationRequest {
            document_name: plan.document_name.clone(),
            document_version: plan.document_version.clone(),
            parameters: plan.parameters.clone(),
            client_token: plan.client_token.clone(),
        };
        let ambiguous = |e: &AppError| matches!(e.kind, ErrorKind::Network | ErrorKind::Internal);
        let mut retried = false;
        let mut result = self.aws.start_automation_execution(&scope, &request).await;
        if matches!(&result, Err(e) if e.kind == ErrorKind::Network) {
            // The token makes the repeat idempotent: AWS returns the execution it already started.
            retried = true;
            result = self.aws.start_automation_execution(&scope, &request).await;
        }
        let (execution_id, outcome, kind, failure) = match result {
            Ok(eid) if validate_execution_id(&eid).is_ok() => {
                (Some(eid), Outcome::Success, None, None)
            }
            Ok(_) => (
                None,
                Outcome::Failure,
                Some(ErrorKind::OutcomeUnknown),
                Some(AppError::outcome_unknown(
                    "The response had no valid execution ID",
                )),
            ),
            Err(e) if ambiguous(&e) => (
                None,
                Outcome::Failure,
                Some(ErrorKind::OutcomeUnknown),
                Some(AppError::outcome_unknown(&e.detail_redacted)),
            ),
            Err(e) => (None, Outcome::Failure, Some(e.kind), Some(e)),
        };
        let mut sent = AuditRequest {
            action: AuditAction::CommandSent,
            ..intent
        };
        sent.session_id = execution_id.clone();
        if self
            .audit
            .record_outcome(sent, outcome, kind)
            .await
            .is_err()
        {
            self.warn("The audit outcome of the automation start could not be written");
        }
        let unknown = kind == Some(ErrorKind::OutcomeUnknown);
        if let (Some(e), false) = (failure, unknown) {
            return Err(e);
        }
        if !session.is_current() {
            return Err(AppError::context_invalidated(
                "The context changed while the execution was started",
            ));
        }
        if let Some(eid) = &execution_id {
            let now = self.clock.now();
            let mut st = self.lock();
            st.counter += 1;
            let opened = st.counter;
            st.tracked.retain(|t| &t.id != eid);
            st.tracked.push(Tracked {
                id: eid.clone(),
                context: ctx.clone(),
                started_here: true,
                audit_base: base_audit(&plan),
                execution: None,
                steps: Vec::new(),
                steps_error: None,
                denied: None,
                notice: None,
                cancel_requested: false,
                finish_audited: false,
                polls_done: 0,
                next_poll: now,
                calls: 0,
                opened,
            });
            trim_tracked(&mut st.tracked);
        }
        Ok(StartResult {
            execution_id,
            outcome_unknown: unknown,
            retried,
            notice: unknown.then(|| OUTCOME_UNKNOWN_TEXT.to_owned()),
        })
    }

    // ------------------------------------------------------------ monitor

    /// Open an execution (from the list or after a start) and poll it when due. Never faster than
    /// the schedule (3 s, growing to 15 s), whatever the caller does. A terminal execution is
    /// read once more only when it is opened again.
    pub async fn poll(&self, execution_id: &str) -> Result<ExecutionView, AppError> {
        validate_execution_id(execution_id)?;
        let ctx = self.sync().ok_or_else(no_context)?;
        let now = self.clock.now();
        {
            let mut st = self.lock();
            st.counter += 1;
            let opened = st.counter;
            if let Some(t) = st.tracked.iter_mut().find(|t| t.id == execution_id) {
                t.opened = opened;
                if now < t.next_poll || (t.terminal() && t.polls_done > 0) {
                    return Ok(t.view(now));
                }
                // Reserve the slot so a second caller cannot poll at the same time.
                t.next_poll = now + time::Duration::seconds(poll_delay_seconds(0));
            } else {
                st.tracked.push(Tracked {
                    id: execution_id.to_owned(),
                    context: ctx.clone(),
                    started_here: false,
                    audit_base: ExecAudit::default(),
                    execution: None,
                    steps: Vec::new(),
                    steps_error: None,
                    denied: None,
                    notice: None,
                    cancel_requested: false,
                    finish_audited: false,
                    polls_done: 0,
                    next_poll: now + time::Duration::seconds(poll_delay_seconds(0)),
                    calls: 0,
                    opened,
                });
                trim_tracked(&mut st.tracked);
            }
        }
        let session = self.ctx.session().await?;
        let scope = session.scope();
        let mut calls = 1u32;
        let got = self
            .aws
            .get_automation_execution(&scope, execution_id)
            .await;
        let (execution, denied, notice) = match got {
            Ok(e) => (Some(e), None, None),
            Err(e) if e.kind == ErrorKind::AccessDenied => {
                (None, e.denied_action(), Some(e.user_message))
            }
            Err(e) if matches!(e.kind, ErrorKind::NotFound | ErrorKind::Validation) => {
                (None, None, Some(e.user_message))
            }
            Err(e) => {
                self.note_failure(execution_id, calls);
                return Err(e);
            }
        };
        let mut steps = Vec::new();
        let mut steps_error = None;
        if execution.is_some() {
            let mut token: Option<String> = None;
            for _ in 0..MAX_STEP_PAGES {
                calls += 1;
                match self
                    .aws
                    .describe_automation_step_executions(&scope, execution_id, token.as_deref())
                    .await
                {
                    Ok(page) => {
                        steps.extend(page.items);
                        token = page.next_token;
                        if token.is_none() {
                            break;
                        }
                    }
                    Err(e) => {
                        steps_error = Some(redact(&e.user_message));
                        break;
                    }
                }
            }
        }
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        let finished = {
            let now = self.clock.now();
            let mut st = self.lock();
            let t = st
                .tracked
                .iter_mut()
                .find(|t| t.id == execution_id)
                .ok_or_else(unknown_execution)?;
            t.calls += calls;
            t.polls_done += 1;
            t.next_poll = now + time::Duration::seconds(poll_delay_seconds(t.polls_done));
            t.denied = denied;
            t.notice = notice.map(|n| redact(&n));
            if let Some(e) = execution {
                t.execution = Some(e);
                t.steps = steps;
                t.steps_error = steps_error;
            }
            let audit = if t.terminal() && t.started_here && !t.finish_audited {
                t.finish_audited = true;
                let status = t
                    .execution
                    .as_ref()
                    .map(|e| e.status.clone())
                    .unwrap_or_default();
                let mut exec = t.audit_base.clone();
                exec.command_status = Some(status.clone());
                let mut req = AuditRequest::new(AuditAction::ExecutionFinished, OpClass::Execute)
                    .with_context(&t.context);
                req.session_id = Some(t.id.clone());
                req.exec = Some(exec);
                let ok = matches!(status.as_str(), "Success" | "CompletedWithSuccess");
                Some((
                    req,
                    if ok {
                        Outcome::Success
                    } else {
                        Outcome::Failure
                    },
                ))
            } else {
                None
            };
            (audit, t.view(now))
        };
        let (audit, view) = finished;
        if let Some((req, outcome)) = audit {
            if self.audit.record_outcome(req, outcome, None).await.is_err() {
                self.warn("The audit record of the finished automation could not be written");
            }
        }
        Ok(view)
    }

    /// Recent executions in this account and Region. `status` wins over `problems_only`.
    pub async fn list_executions(
        &self,
        status: Option<&str>,
        document_prefix: Option<&str>,
        problems_only: bool,
        next_token: Option<&str>,
    ) -> Result<ExecutionListView, AppError> {
        if let Some(s) = status {
            validate_status_filter(s)?;
        }
        if let Some(p) = document_prefix {
            validate_search(p)?;
            if p.is_empty()
                || !p
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            {
                return Err(AppError::validation(
                    "The document filter is a name prefix (letters, digits, _ - .)",
                ));
            }
        }
        if let Some(t) = next_token {
            validate_page_token(t)?;
        }
        self.sync().ok_or_else(no_context)?;
        let statuses: Vec<String> = match (status, problems_only) {
            (Some(s), _) => vec![s.to_owned()],
            (None, true) => PROBLEM_STATUSES.iter().map(|s| (*s).to_owned()).collect(),
            (None, false) => Vec::new(),
        };
        let session = self.ctx.session().await?;
        let page = self
            .aws
            .list_automation_executions(
                &session.scope(),
                &ListAutomationExecutionsRequest {
                    statuses,
                    document_prefix: document_prefix.map(str::to_owned),
                    next_token: next_token.map(str::to_owned),
                },
            )
            .await?;
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        Ok(ExecutionListView {
            items: page.items.iter().map(execution_view).collect(),
            next_token: page.next_token,
        })
    }

    // ------------------------------------------------------------ stop

    /// Ask AWS to cancel an execution the user opened. Allowed with execute mode off (it reduces
    /// impact), refused in a read-only context. The state is "cancel requested" until a poll
    /// reports a terminal status. The app never stops an execution by itself.
    pub async fn stop(&self, execution_id: &str) -> Result<ExecutionView, AppError> {
        validate_execution_id(execution_id)?;
        let ctx = self.sync().ok_or_else(no_context)?;
        if ctx.read_only {
            return Err(AppError::read_only_context());
        }
        let base = {
            let st = self.lock();
            let t = st
                .tracked
                .iter()
                .find(|t| t.id == execution_id)
                .ok_or_else(unknown_execution)?;
            if t.terminal() {
                return Err(AppError::validation("The execution already finished"));
            }
            let mut base = t.audit_base.clone();
            if base.document_name.is_none() {
                base.document_name = t.execution.as_ref().map(|e| e.document_name.clone());
            }
            base
        };
        let session = self.ctx.session().await?;
        let mut req =
            AuditRequest::new(AuditAction::CancelRequested, OpClass::Execute).with_context(&ctx);
        req.session_id = Some(execution_id.to_owned());
        req.exec = Some(base);
        self.audit.record_intent(req.clone()).await?;
        let result = self
            .aws
            .stop_automation_execution(&session.scope(), execution_id)
            .await;
        let (outcome, kind) = match &result {
            Ok(()) => (Outcome::Success, None),
            Err(e) => (Outcome::Failure, Some(e.kind)),
        };
        if self.audit.record_outcome(req, outcome, kind).await.is_err() {
            self.warn("The audit outcome of the cancel request could not be written");
        }
        if let Err(e) = result {
            return Err(AppError::new(
                e.kind,
                STOP_NOT_CONFIRMED,
                &e.detail_redacted,
                true,
            ));
        }
        let now = self.clock.now();
        let mut st = self.lock();
        let t = st
            .tracked
            .iter_mut()
            .find(|t| t.id == execution_id)
            .ok_or_else(unknown_execution)?;
        t.cancel_requested = true;
        t.next_poll = now + time::Duration::seconds(poll_delay_seconds(0));
        t.polls_done = 0;
        Ok(t.view(now))
    }

    // ------------------------------------------------------------ internals

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn warn(&self, text: &str) {
        self.lock().warnings.push(text.to_owned());
    }

    fn note_failure(&self, id: &str, calls: u32) {
        let now = self.clock.now();
        if let Some(t) = self.lock().tracked.iter_mut().find(|t| t.id == id) {
            t.calls += calls;
            t.polls_done += 1;
            t.next_poll = now + time::Duration::seconds(poll_delay_seconds(t.polls_done));
        }
    }

    /// Drop plans and opened executions of another context. Polling simply stops: nothing is
    /// cancelled, and execution IDs stay in the audit file.
    fn sync(&self) -> Option<Context> {
        let current = self.ctx.current();
        let generation = current.as_ref().map(|c| c.generation);
        let mut st = self.lock();
        if st.generation != generation {
            st.generation = generation;
            st.plans.clear();
            st.tracked.clear();
        }
        current
    }
}

/// Keep the opened executions bounded: the oldest opened ones that were not started here go first.
fn trim_tracked(tracked: &mut Vec<Tracked>) {
    while tracked.len() > MAX_RECENT_VIEWS {
        let victim = tracked
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.started_here || t.terminal())
            .min_by_key(|(_, t)| t.opened)
            .map(|(i, _)| i)
            .unwrap_or(0);
        tracked.remove(victim);
    }
}

/// Fields every audit record of a plan carries. Parameter names and the digest only, never values.
fn base_audit(plan: &AutomationPlan) -> ExecAudit {
    ExecAudit {
        plan_hash: Some(plan.plan_hash()),
        document_name: Some(plan.document_name.clone()),
        document_version: Some(plan.document_version.clone()),
        parameter_names: plan.parameters.keys().cloned().collect(),
        parameters_sha256: Some(plan.parameters_sha256()),
        ..ExecAudit::default()
    }
}
