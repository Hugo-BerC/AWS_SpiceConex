//! `SessionService`: interactive shell sessions (docs/10 section 5, ADR-0005, ADR-0009).
//!
//! Order of an open: validate, class gate, optional confirmation, audit intent (fail closed),
//! `StartSession` (one attempt), generation check, plugin spawn with the response in the
//! environment only. Any failure after `StartSession` succeeded terminates the AWS session once.
use super::audit::{AuditRequest, AuditService};
use super::context::{ContextService, Session};
use super::fleet::FleetService;
use super::runs::{
    may_still_be_open, new_token, scope_matches, terminate_once, CONFIRMATION_TTL, KILL_GRACE,
    MAX_EVENTS_PER_POLL,
};
use crate::domain::audit::{AuditAction, OpClass, Outcome};
use crate::domain::confirm::{ConfirmationPrompt, ConfirmationRequirement};
use crate::domain::context::{Context, Generation};
use crate::domain::preflight::ConnectGate;
use crate::domain::readiness::Readiness;
use crate::domain::session::{RunId, SessionEvent, SessionRecord, SessionState};
use crate::domain::validate::{
    copy_cli_command, session_reason, validate_node_ids, validate_reason,
};
use crate::error::{AppError, ErrorKind};
use crate::ports::{
    AuditSink, AwsApi, Clock, CredentialSource, LaunchMode, PluginLaunch, ProcessEvent,
    ProcessHandle, ProcessHost, StartSessionRequest,
};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use time::OffsetDateTime;

/// Initial terminal size until the UI sends a resize.
pub const DEFAULT_ROWS: u16 = 24;
pub const DEFAULT_COLS: u16 = 80;
/// Largest `input` call (docs/10 section 6).
pub const MAX_INPUT_BYTES: usize = 64 * 1024;
/// Largest terminal dimension accepted by `resize`.
pub const MAX_TERMINAL_DIMENSION: u16 = 1000;

/// Result of `open_session`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenSessions {
    /// One run per node, in request order.
    Started(Vec<RunId>),
    /// Nothing started. Show `prompt` and call `confirm` with `token`.
    ConfirmationRequired {
        token: String,
        prompt: ConfirmationPrompt,
    },
}

#[derive(Clone)]
struct Pending {
    node_ids: Vec<String>,
    reason: Option<String>,
    generation: Generation,
    requirement: ConfirmationRequirement,
    expires: OffsetDateTime,
}

struct Entry<H> {
    record: SessionRecord,
    handle: Option<Arc<H>>,
    kill_at: Option<OffsetDateTime>,
    /// Last terminal size the UI asked for while the plugin was not running yet (rows, cols).
    pending_size: Option<(u16, u16)>,
}

struct Registry<H> {
    next_run: u64,
    next_token: u64,
    entries: Vec<Entry<H>>,
    pending: HashMap<String, Pending>,
    warnings: Vec<String>,
}

pub struct SessionService<A, C, S, K, P: ProcessHost> {
    ctx: Arc<ContextService<A, C, S, K>>,
    fleet: Arc<FleetService<A>>,
    aws: Arc<A>,
    audit: Arc<AuditService<S, K>>,
    clock: Arc<K>,
    host: Arc<P>,
    gate: ConnectGate,
    reg: Mutex<Registry<P::Handle>>,
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock, P: ProcessHost>
    SessionService<A, C, S, K, P>
{
    pub fn new(
        ctx: Arc<ContextService<A, C, S, K>>,
        fleet: Arc<FleetService<A>>,
        aws: Arc<A>,
        audit: Arc<AuditService<S, K>>,
        clock: Arc<K>,
        host: Arc<P>,
    ) -> Self {
        Self {
            ctx,
            fleet,
            aws,
            audit,
            clock,
            host,
            gate: ConnectGate::new(),
            reg: Mutex::new(Registry {
                next_run: 1,
                next_token: 1,
                entries: Vec::new(),
                pending: HashMap::new(),
                warnings: Vec::new(),
            }),
        }
    }

    /// Share the preflight gate: while it is closed, nothing connects.
    #[must_use]
    pub fn with_gate(mut self, gate: ConnectGate) -> Self {
        self.gate = gate;
        self
    }

    /// Open one session per node. Read-only contexts are refused before anything else. In a
    /// production context, or with more than 3 nodes, nothing starts until `confirm`.
    /// A failure stops the loop; runs already started stay in the registry.
    pub async fn open_session(
        &self,
        node_ids: &[String],
        reason: Option<&str>,
    ) -> Result<OpenSessions, AppError> {
        validate_node_ids(node_ids)?;
        if let Some(r) = reason {
            validate_reason(r)?;
        }
        if has_duplicates(node_ids) {
            return Err(AppError::validation("Each node can be selected once"));
        }
        self.gate.check()?;
        if let Some(c) = self.ctx.current() {
            ConfirmationRequirement::for_access(&c, node_ids.len()).ensure_allowed()?;
        }
        let session = self.ctx.session().await?;
        let requirement = ConfirmationRequirement::for_access(&session.context, node_ids.len());
        requirement.ensure_allowed()?;
        let targets = self.resolve_targets(node_ids)?;
        if requirement.needs_confirmation() {
            let token = self.store_pending(Pending {
                node_ids: node_ids.to_vec(),
                reason: reason.map(str::to_owned),
                generation: session.context.generation,
                requirement: requirement.clone(),
                expires: self.clock.now() + CONFIRMATION_TTL,
            });
            return Ok(OpenSessions::ConfirmationRequired {
                token,
                prompt: ConfirmationPrompt::new(
                    &session.context,
                    targets,
                    "shell session",
                    Vec::new(),
                    requirement,
                ),
            });
        }
        self.launch(&session, node_ids, reason)
            .await
            .map(OpenSessions::Started)
    }

    /// Answer a confirmation. The press of the button is the answer. A token works once and expires.
    pub async fn confirm(&self, token: &str) -> Result<Vec<RunId>, AppError> {
        self.gate.check()?;
        let pending = self
            .lock()
            .pending
            .get(token)
            .cloned()
            .ok_or_else(AppError::confirmation_invalid)?;
        if self.clock.now() >= pending.expires {
            self.lock().pending.remove(token);
            return Err(AppError::confirmation_invalid());
        }
        let session = self.ctx.session().await?;
        if session.context.generation != pending.generation {
            self.lock().pending.remove(token);
            return Err(AppError::confirmation_invalid());
        }
        pending.requirement.check()?;
        if self.lock().pending.remove(token).is_none() {
            return Err(AppError::confirmation_invalid());
        }
        self.launch(&session, &pending.node_ids, pending.reason.as_deref())
            .await
    }

    /// Stop a session: `TerminateSession` once, then the plugin gets 5 s to exit before
    /// `enforce_kill_deadlines` kills it. Returns false when AWS did not confirm the terminate
    /// (the process is still stopped).
    pub async fn stop(&self, run_id: &RunId) -> Result<bool, AppError> {
        let record = {
            let mut reg = self.lock();
            let entry = reg
                .entries
                .iter_mut()
                .find(|e| &e.record.run_id == run_id)
                .ok_or_else(|| AppError::validation("Unknown run"))?;
            match entry.record.state {
                SessionState::Ending => return Ok(true),
                SessionState::Ended | SessionState::Failed => {
                    return Err(AppError::validation("The session already ended"))
                }
                SessionState::Starting | SessionState::Active => {}
            }
            entry.record.apply(SessionEvent::StopRequested)?;
            entry.kill_at = Some(self.clock.now() + KILL_GRACE);
            entry.record.clone()
        };
        let confirmed = match record.session_id.as_deref() {
            Some(sid) => self.terminate_for_stop(&record, sid).await,
            None => true,
        };
        self.enforce_kill_deadlines().await;
        Ok(confirmed)
    }

    /// Stop every running session. The first error is returned after all were attempted.
    pub async fn stop_all(&self) -> Result<(), AppError> {
        let ids: Vec<RunId> = self.running().into_iter().map(|r| r.run_id).collect();
        let mut first = None;
        for id in ids {
            if let Err(e) = self.stop(&id).await {
                first.get_or_insert(e);
            }
        }
        first.map_or(Ok(()), Err)
    }

    /// Notice exits, then kill and end every session whose 5 s grace passed.
    pub async fn enforce_kill_deadlines(&self) {
        self.poll_exits().await;
        let now = self.clock.now();
        let due: Vec<(RunId, Option<Arc<P::Handle>>)> = self
            .lock()
            .entries
            .iter()
            .filter(|e| {
                e.record.state == SessionState::Ending && e.kill_at.is_some_and(|t| now >= t)
            })
            .map(|e| (e.record.run_id.clone(), e.handle.clone()))
            .collect();
        for (run_id, handle) in due {
            if let Some(h) = &handle {
                let killed = h.kill().is_ok();
                if !killed || h.try_exit().is_none() {
                    self.warn(format!(
                        "The plugin for {run_id} did not confirm that it exited"
                    ));
                }
            }
            self.finish(&run_id).await;
        }
    }

    /// Mark sessions whose plugin exited as Ended (also an unexpected exit of an Active one).
    pub async fn poll_exits(&self) {
        let exited: Vec<RunId> = self
            .lock()
            .entries
            .iter()
            .filter(|e| matches!(e.record.state, SessionState::Active | SessionState::Ending))
            .filter(|e| e.handle.as_ref().is_some_and(|h| h.try_exit().is_some()))
            .map(|e| e.record.run_id.clone())
            .collect();
        for run_id in exited {
            self.finish(&run_id).await;
        }
    }

    /// Terminal chunks produced since the last call (at most `MAX_EVENTS_PER_POLL`).
    pub fn drain_output(&self, run_id: &RunId) -> Result<Vec<Vec<u8>>, AppError> {
        let handle = self.handle_of(run_id)?;
        let mut out = Vec::new();
        for _ in 0..MAX_EVENTS_PER_POLL {
            match handle.poll_event() {
                Some(ProcessEvent::Terminal(b)) => out.push(b),
                Some(_) => {}
                None => break,
            }
        }
        Ok(out)
    }

    /// Send keystrokes to an Active session. At most 64 KiB per call.
    pub fn input(&self, run_id: &RunId, data: &[u8]) -> Result<(), AppError> {
        if data.len() > MAX_INPUT_BYTES {
            return Err(AppError::validation("Input is too large"));
        }
        self.active_handle(run_id)?.write(data)
    }

    /// Resize the terminal of an Active session. Rows and columns 1 to 1000.
    pub fn resize(&self, run_id: &RunId, rows: u16, cols: u16) -> Result<(), AppError> {
        let ok = |n: u16| (1..=MAX_TERMINAL_DIMENSION).contains(&n);
        if !ok(rows) || !ok(cols) {
            return Err(AppError::validation("Invalid terminal size"));
        }
        // Still Starting: remember the size. It is applied when the plugin starts.
        {
            let mut reg = self.lock();
            if let Some(e) = reg
                .entries
                .iter_mut()
                .find(|e| &e.record.run_id == run_id && e.record.state == SessionState::Starting)
            {
                e.pending_size = Some((rows, cols));
                return Ok(());
            }
        }
        self.active_handle(run_id)?.resize(rows, cols)
    }

    /// The `aws ssm start-session` command for a node in the current context. No token.
    pub fn copy_cli_command(&self, node_id: &str) -> Result<String, AppError> {
        let c = self
            .ctx
            .current()
            .ok_or_else(|| AppError::validation("No context selected"))?;
        copy_cli_command(node_id, c.profile.as_str(), c.region.as_str())
    }

    /// Every run, including ended and failed ones.
    pub fn list(&self) -> Vec<SessionRecord> {
        self.lock()
            .entries
            .iter()
            .map(|e| e.record.clone())
            .collect()
    }

    /// Runs that are not finished: what the quit dialog lists.
    pub fn running(&self) -> Vec<SessionRecord> {
        self.list()
            .into_iter()
            .filter(|r| !r.state.is_terminal())
            .collect()
    }

    /// Warnings raised since the last call (for the UI banner).
    pub fn take_warnings(&self) -> Vec<String> {
        std::mem::take(&mut self.lock().warnings)
    }

    async fn launch(
        &self,
        session: &Session,
        node_ids: &[String],
        reason: Option<&str>,
    ) -> Result<Vec<RunId>, AppError> {
        let mut runs = Vec::new();
        for node in node_ids {
            runs.push(self.open_one(session, node, reason).await?);
        }
        Ok(runs)
    }

    async fn open_one(
        &self,
        session: &Session,
        node: &str,
        reason: Option<&str>,
    ) -> Result<RunId, AppError> {
        let run_id = self.register(node, session.context.clone())?;
        let mut req = AuditRequest::new(AuditAction::SessionStart, OpClass::Access)
            .with_context(&session.context);
        req.targets = vec![node.to_owned()];
        // Fail closed: no intent record, no AWS call.
        if let Err(e) = self.audit.record_intent(req.clone()).await {
            self.fail(&run_id, None);
            return Err(e);
        }
        let request = StartSessionRequest {
            target: node.to_owned(),
            document: None,
            parameters: BTreeMap::new(),
            reason: session_reason(env!("CARGO_PKG_VERSION"), reason),
        };
        let started = match self.aws.start_session(&session.scope(), &request).await {
            Ok(s) => s,
            Err(e) => {
                self.fail(&run_id, None);
                self.outcome(req, Outcome::Failure, Some(e.kind)).await;
                return Err(e);
            }
        };
        let sid = started.session_id.clone();
        req.session_id = Some(sid.clone());
        if !session.is_current() {
            let e = AppError::context_invalidated("The context changed while starting the session");
            self.terminate_failed_start(session, &sid).await;
            self.fail(&run_id, Some(&sid));
            self.outcome(req, Outcome::Cancelled, Some(e.kind)).await;
            return Err(e);
        }
        if !self.is_starting(&run_id) {
            // stop/stop_all ran while StartSession was in flight and had no session id to end.
            return Err(self.cancel_started(session, &run_id, &sid, req).await);
        }
        // A size the UI sent while the session was still Starting is used for the PTY itself.
        let (rows, cols) = self
            .lock()
            .entries
            .iter()
            .find(|e| e.record.run_id == run_id)
            .and_then(|e| e.pending_size)
            .unwrap_or((DEFAULT_ROWS, DEFAULT_COLS));
        let launch = PluginLaunch {
            mode: LaunchMode::Pty { rows, cols },
            // Moved into the launch: the host drops it right after the spawn.
            response: started.response,
            region: session.context.region.as_str().to_owned(),
            profile: session.context.profile.as_str().to_owned(),
            request_json: serde_json::json!({ "Target": node }).to_string(),
        };
        let handle = match self.host.spawn(launch) {
            Ok(h) => h,
            Err(spawn_err) => {
                let still_open = !self.terminate_failed_start(session, &sid).await;
                self.fail(&run_id, Some(&sid));
                self.outcome(req, Outcome::Failure, Some(ErrorKind::LaunchFailed))
                    .await;
                let message = if still_open {
                    format!("Could not start the plugin. {}", may_still_be_open(&sid))
                } else {
                    "Could not start the plugin".to_owned()
                };
                return Err(AppError::new(
                    ErrorKind::LaunchFailed,
                    &message,
                    &spawn_err.detail_redacted,
                    !still_open,
                ));
            }
        };
        let handle = Arc::new(handle);
        let attached = {
            let mut reg = self.lock();
            match reg.entries.iter_mut().find(|e| e.record.run_id == run_id) {
                Some(e) => {
                    let ok = e.record.apply(SessionEvent::Started).is_ok();
                    if ok {
                        e.record.session_id = Some(sid.clone());
                        e.handle = Some(Arc::clone(&handle));
                        // A resize that arrived during the spawn is applied now (docs/10 edge cases).
                        if let Some((r, c)) = e.pending_size.take() {
                            if (r, c) != (rows, cols) {
                                let _ = handle.resize(r, c);
                            }
                        }
                    }
                    ok
                }
                None => false,
            }
        };
        if !attached {
            // Stopped during the spawn: do not leave a live plugin or AWS session behind.
            let _ = handle.kill();
            return Err(self.cancel_started(session, &run_id, &sid, req).await);
        }
        self.outcome(req, Outcome::Success, None).await;
        Ok(run_id)
    }

    fn is_starting(&self, run_id: &RunId) -> bool {
        self.lock()
            .entries
            .iter()
            .any(|e| &e.record.run_id == run_id && e.record.state == SessionState::Starting)
    }

    /// A stop arrived while the session was starting: end the AWS session once, audit it as
    /// cancelled and leave the run to nforce_kill_deadlines (it is already Ending or Ended).
    async fn cancel_started(
        &self,
        session: &Session,
        run_id: &RunId,
        sid: &str,
        req: AuditRequest,
    ) -> AppError {
        self.terminate_failed_start(session, sid).await;
        if let Some(e) = self
            .lock()
            .entries
            .iter_mut()
            .find(|e| &e.record.run_id == run_id)
        {
            e.record.session_id = Some(sid.to_owned());
        }
        let err = AppError::cancelled();
        self.outcome(req, Outcome::Cancelled, Some(err.kind)).await;
        err
    }

    /// Terminate a session that never became usable. True when AWS confirmed.
    async fn terminate_failed_start(&self, session: &Session, sid: &str) -> bool {
        match terminate_once(&*self.aws, &session.scope(), sid).await {
            Ok(()) => true,
            Err(_) => {
                self.warn(may_still_be_open(sid));
                false
            }
        }
    }

    async fn terminate_for_stop(&self, record: &SessionRecord, sid: &str) -> bool {
        let mut req = AuditRequest::new(AuditAction::Terminate, OpClass::Access)
            .with_context(&record.context);
        req.targets = vec![record.node_id.clone()];
        req.session_id = Some(sid.to_owned());
        // Stopping must work even when the audit file does not: intent is best effort here.
        if self.audit.record_intent(req.clone()).await.is_err() {
            self.warn("Audit log unavailable while stopping a session".to_owned());
        }
        let result = match self.ctx.session().await {
            Ok(current) => match scope_matches(&current, &record.context) {
                Ok(()) => terminate_once(&*self.aws, &current.scope(), sid).await,
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        };
        match result {
            Ok(()) => {
                self.outcome(req, Outcome::Success, None).await;
                true
            }
            Err(e) => {
                self.warn(format!(
                    "Terminate not confirmed. {}",
                    may_still_be_open(sid)
                ));
                self.outcome(req, Outcome::Failure, Some(e.kind)).await;
                false
            }
        }
    }

    /// Move a run to Ended and write the `SessionEnd` record.
    async fn finish(&self, run_id: &RunId) {
        let (record, did) = {
            let mut reg = self.lock();
            match reg.entries.iter_mut().find(|e| &e.record.run_id == run_id) {
                Some(e) => {
                    let did = e.record.apply(SessionEvent::Exited).is_ok();
                    (Some(e.record.clone()), did)
                }
                None => (None, false),
            }
        };
        if let (Some(r), true) = (record, did) {
            let mut req = AuditRequest::new(AuditAction::SessionEnd, OpClass::Access)
                .with_context(&r.context);
            req.targets = vec![r.node_id.clone()];
            req.session_id = r.session_id.clone();
            self.outcome(req, Outcome::Success, None).await;
        }
    }

    /// Final audit record. A failure to write it is reported, not hidden.
    async fn outcome(&self, req: AuditRequest, outcome: Outcome, kind: Option<ErrorKind>) {
        if self.audit.record_outcome(req, outcome, kind).await.is_err() {
            self.warn("An audit record could not be written".to_owned());
        }
    }

    fn resolve_targets(&self, node_ids: &[String]) -> Result<Vec<String>, AppError> {
        let snap = self
            .fleet
            .current(&self.ctx.gate())
            .ok_or_else(|| AppError::validation("Load the fleet first"))?;
        node_ids
            .iter()
            .map(|id| {
                let node = snap
                    .rows
                    .iter()
                    .find(|n| &n.id == id)
                    .ok_or_else(|| AppError::validation("Node is not in the loaded fleet"))?;
                if matches!(node.readiness, Readiness::NotReady(_)) {
                    return Err(AppError::validation("Node is not ready for a session"));
                }
                Ok(match &node.name {
                    Some(n) => format!("{n} ({id})"),
                    None => id.clone(),
                })
            })
            .collect()
    }

    fn register(&self, node: &str, context: Context) -> Result<RunId, AppError> {
        let mut reg = self.lock();
        let run_id = RunId::from_counter(reg.next_run);
        let record = SessionRecord::new(run_id.clone(), node, context)?;
        reg.next_run += 1;
        reg.entries.push(Entry {
            record,
            handle: None,
            kill_at: None,
            pending_size: None,
        });
        Ok(run_id)
    }

    fn fail(&self, run_id: &RunId, session_id: Option<&str>) {
        let mut reg = self.lock();
        if let Some(e) = reg.entries.iter_mut().find(|e| &e.record.run_id == run_id) {
            e.record.session_id = session_id.map(str::to_owned);
            let _ = e.record.apply(SessionEvent::StartFailed);
        }
    }

    fn store_pending(&self, p: Pending) -> String {
        let mut reg = self.lock();
        let now = self.clock.now();
        reg.pending.retain(|_, v| v.expires > now);
        let token = new_token(reg.next_token);
        reg.next_token += 1;
        reg.pending.insert(token.clone(), p);
        token
    }

    fn handle_of(&self, run_id: &RunId) -> Result<Arc<P::Handle>, AppError> {
        self.lock()
            .entries
            .iter()
            .find(|e| &e.record.run_id == run_id)
            .and_then(|e| e.handle.clone())
            .ok_or_else(|| AppError::validation("Unknown or finished run"))
    }

    fn active_handle(&self, run_id: &RunId) -> Result<Arc<P::Handle>, AppError> {
        let reg = self.lock();
        let entry = reg
            .entries
            .iter()
            .find(|e| &e.record.run_id == run_id)
            .ok_or_else(|| AppError::validation("Unknown run"))?;
        match (&entry.handle, entry.record.state) {
            (Some(h), SessionState::Active) => Ok(Arc::clone(h)),
            _ => Err(AppError::validation("The session is not active")),
        }
    }

    fn warn(&self, text: String) {
        self.lock().warnings.push(crate::redact::redact(&text));
    }

    fn lock(&self) -> MutexGuard<'_, Registry<P::Handle>> {
        self.reg.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn has_duplicates(ids: &[String]) -> bool {
    let mut seen = std::collections::HashSet::new();
    ids.iter().any(|i| !seen.insert(i))
}
