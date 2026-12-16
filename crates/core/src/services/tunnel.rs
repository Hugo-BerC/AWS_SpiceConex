//! `TunnelService`: named port forwards through a node (docs/10 section 5, ADR-0009).
//!
//! Order of an open: validate, class gate, local port checks (registry first, then the OS probe)
//! before any AWS call, optional confirmation, audit intent (fail closed), `StartSession` with the
//! port-forwarding document (one attempt), generation check, piped plugin spawn. A tunnel is Ready
//! only after the plugin's waiting line (no connect probe: it would open a stream to the node).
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
use crate::domain::session::RunId;
use crate::domain::tunnel::{
    is_waiting_line, LocalPort, TunnelEvent, TunnelMode, TunnelRecord, TunnelSpec, TunnelState,
};
use crate::domain::validate::{privileged_port_warning, session_reason, validate_reason};
use crate::error::{AppError, ErrorKind};
use crate::ports::{
    AuditSink, AwsApi, Clock, CredentialSource, LaunchMode, PluginLaunch, PortProbe, ProcessEvent,
    ProcessHandle, ProcessHost, StartSessionRequest,
};
use crate::redact::redact;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use time::{Duration, OffsetDateTime};

/// A tunnel that is not Ready within this time fails (docs/10 section 7).
pub const READY_DEADLINE: Duration = Duration::seconds(30);
/// Longest stderr excerpt kept for the error message.
const MAX_DETAIL_CHARS: usize = 2000;

/// The state detail followed by the last lines the plugin printed (already redacted).
fn detail_with_output(detail: Option<&str>, output: &str) -> Option<String> {
    let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(3)..].join(" | ");
    match (detail, tail.is_empty()) {
        (d, true) => d.map(str::to_owned),
        (None, false) => Some(format!("Plugin: {tail}")),
        (Some(d), false) => Some(format!("{d}. Plugin: {tail}")),
    }
}
/// A started tunnel (still Starting until `poll` sees the readiness line and the probe).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelStarted {
    pub run_id: RunId,
    pub local_port: u16,
    /// Privilege warning for ports below 1024. Never an elevation request.
    pub warning: Option<String>,
}

/// Result of `open_tunnel`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenTunnel {
    Started(TunnelStarted),
    ConfirmationRequired {
        token: String,
        prompt: ConfirmationPrompt,
    },
}

/// Registry row for the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelView {
    pub record: TunnelRecord,
    /// Redacted plugin stderr for a Failed tunnel.
    pub detail: Option<String>,
}

#[derive(Clone)]
struct Pending {
    spec: TunnelSpec,
    reason: Option<String>,
    generation: Generation,
    requirement: ConfirmationRequirement,
    expires: OffsetDateTime,
}

struct Entry<H> {
    record: TunnelRecord,
    handle: Option<Arc<H>>,
    saw_line: bool,
    stderr: String,
    detail: Option<String>,
    ready_deadline: OffsetDateTime,
    kill_at: Option<OffsetDateTime>,
}

struct Registry<H> {
    next_run: u64,
    next_token: u64,
    entries: Vec<Entry<H>>,
    pending: HashMap<String, Pending>,
    warnings: Vec<String>,
}

pub struct TunnelService<A, C, S, K, P: ProcessHost, Q> {
    ctx: Arc<ContextService<A, C, S, K>>,
    fleet: Arc<FleetService<A>>,
    aws: Arc<A>,
    audit: Arc<AuditService<S, K>>,
    clock: Arc<K>,
    host: Arc<P>,
    probe: Arc<Q>,
    gate: ConnectGate,
    reg: Mutex<Registry<P::Handle>>,
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock, P: ProcessHost, Q: PortProbe>
    TunnelService<A, C, S, K, P, Q>
{
    pub fn new(
        ctx: Arc<ContextService<A, C, S, K>>,
        fleet: Arc<FleetService<A>>,
        aws: Arc<A>,
        audit: Arc<AuditService<S, K>>,
        clock: Arc<K>,
        host: Arc<P>,
        probe: Arc<Q>,
    ) -> Self {
        Self {
            ctx,
            fleet,
            aws,
            audit,
            clock,
            host,
            probe,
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

    /// Open a tunnel. A busy local port is rejected before any AWS call. In a production
    /// context nothing starts until `confirm`. Read-only contexts are refused.
    pub async fn open_tunnel(
        &self,
        spec: TunnelSpec,
        reason: Option<&str>,
    ) -> Result<OpenTunnel, AppError> {
        if let Some(r) = reason {
            validate_reason(r)?;
        }
        self.gate.check()?;
        if let Some(c) = self.ctx.current() {
            ConfirmationRequirement::for_access(&c, 1).ensure_allowed()?;
        }
        let session = self.ctx.session().await?;
        let requirement = ConfirmationRequirement::for_access(&session.context, 1);
        requirement.ensure_allowed()?;
        let target = self.resolve_target(spec.node_id())?;
        // Early rejection. The reservation itself happens in `launch`, atomically.
        self.check_port(&spec)?;
        if requirement.needs_confirmation() {
            let token = self.store_pending(Pending {
                spec: spec.clone(),
                reason: reason.map(str::to_owned),
                generation: session.context.generation,
                requirement: requirement.clone(),
                expires: self.clock.now() + CONFIRMATION_TTL,
            });
            let prompt = ConfirmationPrompt::new(
                &session.context,
                vec![describe(&target, &spec)],
                &operation_text(&spec),
                prompt_ports(&spec),
                requirement,
            );
            return Ok(OpenTunnel::ConfirmationRequired { token, prompt });
        }
        self.launch(&session, spec, reason)
            .await
            .map(OpenTunnel::Started)
    }

    /// Answer a confirmation. The press of the button is the answer. A token works once and expires.
    pub async fn confirm(&self, token: &str) -> Result<TunnelStarted, AppError> {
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
        self.launch(&session, pending.spec, pending.reason.as_deref())
            .await
    }

    /// Stop a tunnel: `TerminateSession` once, then the plugin gets 5 s to exit before
    /// `enforce_kill_deadlines` kills it. Returns false when AWS did not confirm the terminate.
    pub async fn stop(&self, run_id: &RunId) -> Result<bool, AppError> {
        let record = {
            let mut reg = self.lock();
            let entry = reg
                .entries
                .iter_mut()
                .find(|e| &e.record.run_id == run_id)
                .ok_or_else(|| AppError::validation("Unknown run"))?;
            match entry.record.state {
                TunnelState::Ending => return Ok(true),
                TunnelState::Ended | TunnelState::Failed(_) => {
                    return Err(AppError::validation("The tunnel already ended"))
                }
                TunnelState::Starting | TunnelState::Ready => {}
            }
            entry.record.apply(TunnelEvent::StopRequested)?;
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

    /// Stop every running tunnel. The first error is returned after all were attempted.
    pub async fn stop_all(&self) -> Result<(), AppError> {
        let ids: Vec<RunId> = self
            .running()
            .into_iter()
            .map(|r| r.record.run_id)
            .collect();
        let mut first = None;
        for id in ids {
            if let Err(e) = self.stop(&id).await {
                first.get_or_insert(e);
            }
        }
        first.map_or(Ok(()), Err)
    }

    /// Read plugin output and exits, and move tunnels to Ready, Failed or Ended. Call on a timer.
    pub async fn poll(&self) {
        for (run_id, handle) in self.live_handles() {
            let (saw_line, stderr) = self.drain(&run_id, &handle);
            self.apply_output(&run_id, saw_line, stderr);
            if handle.try_exit().is_some() {
                self.on_exit(&run_id).await;
            } else {
                self.try_ready(&run_id).await;
            }
        }
    }

    /// Fail every Starting tunnel past its 30 s Ready deadline and terminate its session once.
    pub async fn check_timeouts(&self) {
        let now = self.clock.now();
        let due: Vec<TunnelRecord> = {
            let mut reg = self.lock();
            let mut out = Vec::new();
            for e in &mut reg.entries {
                if e.record.state == TunnelState::Starting
                    && e.handle.is_some()
                    && now >= e.ready_deadline
                    && e.record.apply(TunnelEvent::TimedOut).is_ok()
                {
                    e.detail = Some("The tunnel was not ready in time".to_owned());
                    out.push(e.record.clone());
                }
            }
            out
        };
        for record in due {
            self.end_failed(&record, true).await;
        }
    }

    /// Notice exits, then kill and end every tunnel whose 5 s grace passed.
    pub async fn enforce_kill_deadlines(&self) {
        self.poll().await;
        let now = self.clock.now();
        let due: Vec<(RunId, Option<Arc<P::Handle>>)> = self
            .lock()
            .entries
            .iter()
            .filter(|e| {
                e.record.state == TunnelState::Ending && e.kill_at.is_some_and(|t| now >= t)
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
            self.end(&run_id).await;
        }
    }

    pub fn list(&self) -> Vec<TunnelView> {
        self.lock()
            .entries
            .iter()
            .map(|e| TunnelView {
                record: e.record.clone(),
                detail: detail_with_output(e.detail.as_deref(), &e.stderr),
            })
            .collect()
    }

    /// Tunnels that are not finished: what the quit dialog lists.
    pub fn running(&self) -> Vec<TunnelView> {
        self.list()
            .into_iter()
            .filter(|v| !v.record.state.is_terminal())
            .collect()
    }

    pub fn take_warnings(&self) -> Vec<String> {
        std::mem::take(&mut self.lock().warnings)
    }

    async fn launch(
        &self,
        session: &Session,
        spec: TunnelSpec,
        reason: Option<&str>,
    ) -> Result<TunnelStarted, AppError> {
        let (run_id, local_port) = self.reserve(&spec, session.context.clone())?;
        let mut req = AuditRequest::new(AuditAction::TunnelStart, OpClass::Access)
            .with_context(&session.context);
        req.targets = vec![spec.node_id().to_owned()];
        req.local_port = Some(local_port);
        req.remote_host = spec.remote_host().map(str::to_owned);
        // Fail closed: no intent record, no AWS call.
        if let Err(e) = self.audit.record_intent(req.clone()).await {
            self.fail(&run_id, None, "Audit log unavailable");
            return Err(e);
        }
        let request = StartSessionRequest {
            target: spec.node_id().to_owned(),
            document: Some(spec.document().name().to_owned()),
            parameters: spec.parameters(local_port),
            reason: session_reason(env!("CARGO_PKG_VERSION"), reason),
        };
        let started = match self.aws.start_session(&session.scope(), &request).await {
            Ok(s) => s,
            Err(e) => {
                self.fail(&run_id, None, &e.user_message);
                self.outcome(req, Outcome::Failure, Some(e.kind)).await;
                return Err(e);
            }
        };
        let sid = started.session_id.clone();
        req.session_id = Some(sid.clone());
        if !session.is_current() {
            let e = AppError::context_invalidated("The context changed while starting the tunnel");
            self.terminate_failed_start(session, &sid).await;
            self.fail(&run_id, Some(&sid), "The context changed");
            self.outcome(req, Outcome::Cancelled, Some(e.kind)).await;
            return Err(e);
        }
        if !self.is_starting(&run_id) {
            // stop/stop_all ran while StartSession was in flight and had no session id to end.
            return Err(self.cancel_started(session, &run_id, &sid, req).await);
        }
        let launch = PluginLaunch {
            mode: LaunchMode::Piped,
            // Moved into the launch: the host drops it right after the spawn.
            response: started.response,
            region: session.context.region.as_str().to_owned(),
            profile: session.context.profile.as_str().to_owned(),
            request_json: request_json(&request),
        };
        let handle = match self.host.spawn(launch) {
            Ok(h) => h,
            Err(spawn_err) => {
                let still_open = !self.terminate_failed_start(session, &sid).await;
                self.fail(&run_id, Some(&sid), &spawn_err.detail_redacted);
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
                Some(e) if e.record.state == TunnelState::Starting => {
                    e.record.session_id = Some(sid.clone());
                    e.handle = Some(Arc::clone(&handle));
                    e.ready_deadline = self.clock.now() + READY_DEADLINE;
                    true
                }
                _ => false,
            }
        };
        if !attached {
            // Stopped during the spawn: do not leave a live plugin or AWS session behind.
            let _ = handle.kill();
            return Err(self.cancel_started(session, &run_id, &sid, req).await);
        }
        Ok(TunnelStarted {
            run_id,
            local_port,
            warning: privileged_port_warning(local_port),
        })
    }

    fn is_starting(&self, run_id: &RunId) -> bool {
        self.lock()
            .entries
            .iter()
            .any(|e| &e.record.run_id == run_id && e.record.state == TunnelState::Starting)
    }

    /// A stop arrived while the tunnel was starting: end the AWS session once, audit it as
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
    /// Registry check, then the OS probe. No AWS call, no reservation.
    fn check_port(&self, spec: &TunnelSpec) -> Result<(), AppError> {
        if let LocalPort::Fixed(p) = spec.local_port() {
            if self.port_in_registry(&self.lock(), p) {
                return Err(AppError::port_busy(p));
            }
            if !self.probe.is_free(p) {
                return Err(AppError::port_busy(p));
            }
        }
        Ok(())
    }

    /// Pick the port, check the registry before the probe, and record the run, all under one lock
    /// so two opens cannot take the same port.
    fn reserve(&self, spec: &TunnelSpec, context: Context) -> Result<(RunId, u16), AppError> {
        let mut reg = self.lock();
        let port = match spec.local_port() {
            LocalPort::Fixed(p) => {
                if self.port_in_registry(&reg, p) || !self.probe.is_free(p) {
                    return Err(AppError::port_busy(p));
                }
                p
            }
            LocalPort::Auto => {
                let mut picked = None;
                for _ in 0..16 {
                    let p = self.probe.pick_free()?;
                    if !self.port_in_registry(&reg, p) {
                        picked = Some(p);
                        break;
                    }
                }
                picked.ok_or_else(|| AppError::port_busy(0))?
            }
        };
        let run_id = RunId::from_counter(reg.next_run);
        reg.next_run += 1;
        let ready_deadline = self.clock.now() + READY_DEADLINE;
        reg.entries.push(Entry {
            record: TunnelRecord::new(run_id.clone(), spec.clone(), port, context),
            handle: None,
            saw_line: false,
            stderr: String::new(),
            detail: None,
            ready_deadline,
            kill_at: None,
        });
        Ok((run_id, port))
    }

    fn port_in_registry(&self, reg: &Registry<P::Handle>, port: u16) -> bool {
        reg.entries
            .iter()
            .any(|e| !e.record.state.is_terminal() && e.record.local_port == port)
    }

    fn live_handles(&self) -> Vec<(RunId, Arc<P::Handle>)> {
        self.lock()
            .entries
            .iter()
            .filter(|e| !e.record.state.is_terminal())
            .filter_map(|e| e.handle.clone().map(|h| (e.record.run_id.clone(), h)))
            .collect()
    }

    /// Read pending events: returns whether the waiting line was seen and the new stderr text.
    fn drain(&self, _run_id: &RunId, handle: &Arc<P::Handle>) -> (bool, String) {
        let mut saw = false;
        let mut stderr = String::new();
        for _ in 0..MAX_EVENTS_PER_POLL {
            match handle.poll_event() {
                Some(ProcessEvent::StdoutLine(l)) if is_waiting_line(&l) => saw = true,
                Some(ProcessEvent::StdoutLine(l)) => {
                    stderr.push_str(&clean(&l));
                    stderr.push('\n');
                }
                Some(ProcessEvent::StderrLine(l)) => {
                    stderr.push_str(&clean(&l));
                    stderr.push('\n');
                }
                Some(_) => {}
                None => break,
            }
        }
        (saw, stderr)
    }

    fn apply_output(&self, run_id: &RunId, saw_line: bool, stderr: String) {
        let mut reg = self.lock();
        if !stderr.trim().is_empty() {
            // Plugin output goes to the Log panel too (already cleaned and redacted).
            reg.warnings.push(redact(&format!(
                "Tunnel {run_id} plugin: {}",
                stderr.trim()
            )));
        }
        if let Some(e) = reg.entries.iter_mut().find(|e| &e.record.run_id == run_id) {
            e.saw_line |= saw_line;
            let room = MAX_DETAIL_CHARS.saturating_sub(e.stderr.chars().count());
            e.stderr.extend(stderr.chars().take(room));
        }
    }

    /// Ready needs the plugin's "waiting for connections" line.
    async fn try_ready(&self, run_id: &RunId) {
        let port = {
            let reg = self.lock();
            reg.entries
                .iter()
                .find(|e| &e.record.run_id == run_id)
                .filter(|e| e.record.state == TunnelState::Starting && e.saw_line)
                .map(|e| e.record.local_port)
        };
        // No connect probe here: the plugin forwards every accepted connection to the node, so
        // a probe would open a data stream to the remote port (and a refused remote port can
        // end the session). The user's "Test connection" is the on-demand check.
        if port.is_none() {
            return;
        }
        let record = {
            let mut reg = self.lock();
            match reg.entries.iter_mut().find(|e| &e.record.run_id == run_id) {
                Some(e) => e
                    .record
                    .apply(TunnelEvent::Ready)
                    .is_ok()
                    .then(|| e.record.clone()),
                None => None,
            }
        };
        if let Some(r) = record {
            self.outcome(
                self.audit_request(AuditAction::TunnelReady, &r),
                Outcome::Success,
                None,
            )
            .await;
        }
    }

    /// The plugin exited: Failed before Ready, Ended after.
    async fn on_exit(&self, run_id: &RunId) {
        let (record, early) = {
            let mut reg = self.lock();
            let Some(e) = reg.entries.iter_mut().find(|e| &e.record.run_id == run_id) else {
                return;
            };
            let early = e.record.state == TunnelState::Starting;
            if e.record.apply(TunnelEvent::Exited).is_err() {
                return;
            }
            if early {
                e.detail = Some(if e.stderr.trim().is_empty() {
                    "The plugin exited before the tunnel was ready".to_owned()
                } else {
                    e.stderr.trim().to_owned()
                });
            }
            (e.record.clone(), early)
        };
        if early {
            self.end_failed(&record, true).await;
        } else {
            self.outcome(
                self.audit_request(AuditAction::TunnelEnd, &record),
                Outcome::Success,
                None,
            )
            .await;
        }
    }

    /// Audit a failed tunnel and terminate its AWS session once (best effort).
    async fn end_failed(&self, record: &TunnelRecord, terminate: bool) {
        let handle = self.handle_of(&record.run_id);
        if let Some(h) = handle {
            let _ = h.kill();
        }
        if terminate {
            if let Some(sid) = record.session_id.as_deref() {
                self.terminate_recorded(record, sid).await;
            }
        }
        let kind = match record.state {
            TunnelState::Failed(crate::domain::tunnel::FailReason::Timeout) => ErrorKind::Network,
            _ => ErrorKind::LaunchFailed,
        };
        self.outcome(
            self.audit_request(AuditAction::TunnelEnd, record),
            Outcome::Failure,
            Some(kind),
        )
        .await;
    }

    async fn terminate_recorded(&self, record: &TunnelRecord, sid: &str) {
        let result = match self.ctx.session().await {
            Ok(cur) => match scope_matches(&cur, &record.context) {
                Ok(()) => terminate_once(&*self.aws, &cur.scope(), sid).await,
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        };
        if result.is_err() {
            self.warn(may_still_be_open(sid));
        }
    }

    async fn terminate_failed_start(&self, session: &Session, sid: &str) -> bool {
        match terminate_once(&*self.aws, &session.scope(), sid).await {
            Ok(()) => true,
            Err(_) => {
                self.warn(may_still_be_open(sid));
                false
            }
        }
    }

    async fn terminate_for_stop(&self, record: &TunnelRecord, sid: &str) -> bool {
        let mut req = self.audit_request(AuditAction::Terminate, record);
        req.session_id = Some(sid.to_owned());
        // Stopping must work even when the audit file does not: intent is best effort here.
        if self.audit.record_intent(req.clone()).await.is_err() {
            self.warn("Audit log unavailable while stopping a tunnel".to_owned());
        }
        let result = match self.ctx.session().await {
            Ok(cur) => match scope_matches(&cur, &record.context) {
                Ok(()) => terminate_once(&*self.aws, &cur.scope(), sid).await,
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

    /// Move a stopped tunnel to Ended and write the `TunnelEnd` record.
    async fn end(&self, run_id: &RunId) {
        let record = {
            let mut reg = self.lock();
            reg.entries
                .iter_mut()
                .find(|e| &e.record.run_id == run_id)
                .and_then(|e| {
                    e.record
                        .apply(TunnelEvent::Exited)
                        .is_ok()
                        .then(|| e.record.clone())
                })
        };
        if let Some(r) = record {
            self.outcome(
                self.audit_request(AuditAction::TunnelEnd, &r),
                Outcome::Success,
                None,
            )
            .await;
        }
    }

    fn audit_request(&self, action: AuditAction, r: &TunnelRecord) -> AuditRequest {
        let mut req = AuditRequest::new(action, OpClass::Access).with_context(&r.context);
        req.targets = vec![r.spec.node_id().to_owned()];
        req.session_id = r.session_id.clone();
        req.local_port = Some(r.local_port);
        req.remote_host = r.spec.remote_host().map(str::to_owned);
        req
    }

    /// Final audit record. A failure to write it is reported, not hidden.
    async fn outcome(&self, req: AuditRequest, outcome: Outcome, kind: Option<ErrorKind>) {
        if self.audit.record_outcome(req, outcome, kind).await.is_err() {
            self.warn("An audit record could not be written".to_owned());
        }
    }

    fn resolve_target(&self, node_id: &str) -> Result<String, AppError> {
        let snap = self
            .fleet
            .current(&self.ctx.gate())
            .ok_or_else(|| AppError::validation("Load the fleet first"))?;
        let node = snap
            .rows
            .iter()
            .find(|n| n.id == node_id)
            .ok_or_else(|| AppError::validation("Node is not in the loaded fleet"))?;
        if matches!(node.readiness, Readiness::NotReady(_)) {
            return Err(AppError::validation("Node is not ready for a tunnel"));
        }
        Ok(match &node.name {
            Some(n) => format!("{n} ({node_id})"),
            None => node_id.to_owned(),
        })
    }

    fn fail(&self, run_id: &RunId, session_id: Option<&str>, detail: &str) {
        let mut reg = self.lock();
        if let Some(e) = reg.entries.iter_mut().find(|e| &e.record.run_id == run_id) {
            e.record.session_id = session_id.map(str::to_owned);
            e.detail = Some(clean(detail));
            let _ = e.record.apply(TunnelEvent::StartFailed);
        }
    }

    fn handle_of(&self, run_id: &RunId) -> Option<Arc<P::Handle>> {
        self.lock()
            .entries
            .iter()
            .find(|e| &e.record.run_id == run_id)
            .and_then(|e| e.handle.clone())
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

    fn warn(&self, text: String) {
        self.lock().warnings.push(redact(&text));
    }

    fn lock(&self) -> MutexGuard<'_, Registry<P::Handle>> {
        self.reg.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Redacted text without control characters (plugin output is untrusted).
fn clean(text: &str) -> String {
    redact(text)
        .chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .collect()
}

fn operation_text(spec: &TunnelSpec) -> String {
    match (spec.mode(), spec.remote_host()) {
        (TunnelMode::RemoteHost, Some(h)) => {
            format!("tunnel to remote host {h}:{}", spec.remote_port())
        }
        _ => format!("tunnel to node port {}", spec.remote_port()),
    }
}

/// Fixed local port (if any) and the remote port, for the confirmation dialog.
fn prompt_ports(spec: &TunnelSpec) -> Vec<u16> {
    let mut ports = Vec::new();
    if let LocalPort::Fixed(p) = spec.local_port() {
        ports.push(p);
    }
    ports.push(spec.remote_port());
    ports
}

fn describe(target: &str, spec: &TunnelSpec) -> String {
    let local = match spec.local_port() {
        LocalPort::Auto => "a free local port".to_owned(),
        LocalPort::Fixed(p) => format!("local port {p}"),
    };
    match (spec.mode(), spec.remote_host()) {
        (TunnelMode::RemoteHost, Some(h)) => {
            format!("{target}: {local} to {h}:{}", spec.remote_port())
        }
        _ => format!("{target}: {local} to node port {}", spec.remote_port()),
    }
}

/// The parameters given to `StartSession`, as JSON, for the plugin's request argument.
fn request_json(r: &StartSessionRequest) -> String {
    serde_json::json!({
        "Target": r.target,
        "DocumentName": r.document,
        "Parameters": r.parameters,
    })
    .to_string()
}
