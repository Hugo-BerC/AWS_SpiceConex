use super::lock;
use crate::domain::context::GenerationGate;
use crate::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use crate::error::AppError;
use crate::ports::{AwsApi, Identity, Scope, SsmPage, StartSessionRequest, StartedSession};
use crate::secret::Secret;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::task::{Context as TaskContext, Poll};

/// Number of calls per operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CallCounts {
    pub identity: usize,
    pub ssm: usize,
    pub ec2: usize,
    pub start_session: usize,
    pub terminate_session: usize,
}

/// Token text inside the fake `StartSession` response. Tests grep for it.
pub const CANARY_START_SESSION_TOKEN: &str = "canary-start-session-token-0001";

/// Fake AWS backend. SSM pages are served by index; the page token is the next index.
pub struct FakeAws {
    pub identity: Identity,
    pub ssm_pages: Vec<Vec<SsmInstance>>,
    pub ec2_instances: Vec<Ec2Instance>,
    pub deny_ssm: bool,
    pub deny_ec2: bool,
    pub identity_error: Mutex<Option<AppError>>,
    identity_override: Mutex<Option<Identity>>,
    start_error: Mutex<Option<AppError>>,
    terminate_error: Mutex<Option<AppError>>,
    start_requests: Mutex<Vec<StartSessionRequest>>,
    terminated: Mutex<Vec<String>>,
    advance_on_start: Mutex<Option<GenerationGate>>,
    hold_start: AtomicBool,
    start_calls: AtomicUsize,
    terminate_calls: AtomicUsize,
    identity_calls: AtomicUsize,
    ssm_calls: AtomicUsize,
    ec2_calls: AtomicUsize,
}

impl FakeAws {
    pub fn new(identity: Identity) -> Self {
        Self {
            identity,
            ssm_pages: Vec::new(),
            ec2_instances: Vec::new(),
            deny_ssm: false,
            deny_ec2: false,
            identity_error: Mutex::new(None),
            identity_override: Mutex::new(None),
            start_error: Mutex::new(None),
            terminate_error: Mutex::new(None),
            start_requests: Mutex::new(Vec::new()),
            terminated: Mutex::new(Vec::new()),
            advance_on_start: Mutex::new(None),
            hold_start: AtomicBool::new(false),
            start_calls: AtomicUsize::new(0),
            terminate_calls: AtomicUsize::new(0),
            identity_calls: AtomicUsize::new(0),
            ssm_calls: AtomicUsize::new(0),
            ec2_calls: AtomicUsize::new(0),
        }
    }

    pub fn calls(&self) -> CallCounts {
        CallCounts {
            identity: self.identity_calls.load(Ordering::SeqCst),
            ssm: self.ssm_calls.load(Ordering::SeqCst),
            ec2: self.ec2_calls.load(Ordering::SeqCst),
            start_session: self.start_calls.load(Ordering::SeqCst),
            terminate_session: self.terminate_calls.load(Ordering::SeqCst),
        }
    }
    /// Make `start_session` fail with `err`; `None` clears it.
    pub fn set_start_error(&self, err: Option<AppError>) {
        *lock(&self.start_error) = err;
    }
    /// Make `terminate_session` fail with `err`; `None` clears it.
    pub fn set_terminate_error(&self, err: Option<AppError>) {
        *lock(&self.terminate_error) = err;
    }
    /// Advance this generation gate during the next `start_session` (a context change in flight).
    pub fn advance_generation_on_start(&self, gate: GenerationGate) {
        *lock(&self.advance_on_start) = Some(gate);
    }
    /// Keep the next start_session call pending until release_start is called.
    pub fn hold_start(&self) {
        self.hold_start.store(true, Ordering::SeqCst);
    }
    pub fn release_start(&self) {
        self.hold_start.store(false, Ordering::SeqCst);
    }
    pub fn start_requests(&self) -> Vec<StartSessionRequest> {
        lock(&self.start_requests).clone()
    }
    /// Session IDs passed to `terminate_session`, in call order.
    pub fn terminated_sessions(&self) -> Vec<String> {
        lock(&self.terminated).clone()
    }

    /// Make the next `caller_identity` return `Some(err)`; `None` clears it.
    pub fn set_identity_error(&self, err: Option<AppError>) {
        *lock(&self.identity_error) = err;
    }

    /// Change the identity returned from now on (account change after refresh).
    pub fn set_identity(&self, identity: Identity) {
        *lock(&self.identity_override) = Some(identity);
    }
    pub fn set_identity_account(&mut self, account_id: &str) {
        self.identity.account_id = account_id.to_owned();
    }
}

impl AwsApi for FakeAws {
    async fn caller_identity(&self, _scope: &Scope<'_>) -> Result<Identity, AppError> {
        self.identity_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(e) = lock(&self.identity_error).clone() {
            return Err(e);
        }
        Ok(lock(&self.identity_override)
            .clone()
            .unwrap_or_else(|| self.identity.clone()))
    }

    async fn describe_instance_information(
        &self,
        _scope: &Scope<'_>,
        page_token: Option<&str>,
    ) -> Result<SsmPage, AppError> {
        self.ssm_calls.fetch_add(1, Ordering::SeqCst);
        if self.deny_ssm {
            return Err(AppError::access_denied(
                "ssm:DescribeInstanceInformation",
                "not authorized",
            ));
        }
        let idx: usize = match page_token {
            None => 0,
            Some(t) => t
                .parse()
                .map_err(|_| AppError::validation("bad page token"))?,
        };
        let items = self.ssm_pages.get(idx).cloned().unwrap_or_default();
        let next_token = (idx + 1 < self.ssm_pages.len()).then(|| (idx + 1).to_string());
        Ok(SsmPage { items, next_token })
    }

    async fn describe_instances(
        &self,
        _scope: &Scope<'_>,
        instance_ids: &[String],
    ) -> Result<Vec<Ec2Instance>, AppError> {
        self.ec2_calls.fetch_add(1, Ordering::SeqCst);
        if self.deny_ec2 {
            return Err(AppError::access_denied(
                "ec2:DescribeInstances",
                "not authorized",
            ));
        }
        Ok(self
            .ec2_instances
            .iter()
            .filter(|e| instance_ids.is_empty() || instance_ids.contains(&e.id))
            .cloned()
            .collect())
    }
    async fn start_session(
        &self,
        _scope: &Scope<'_>,
        request: &StartSessionRequest,
    ) -> Result<StartedSession, AppError> {
        let n = self.start_calls.fetch_add(1, Ordering::SeqCst) + 1;
        lock(&self.start_requests).push(request.clone());
        while self.hold_start.load(Ordering::SeqCst) {
            YieldOnce(false).await;
        }
        if let Some(gate) = lock(&self.advance_on_start).take() {
            gate.advance();
        }
        if let Some(e) = lock(&self.start_error).clone() {
            return Err(e);
        }
        let session_id = format!("alice-{n:04}");
        let response = format!(
            r#"{{"SessionId":"{session_id}","StreamUrl":"wss://fake.invalid/{n}","TokenValue":"{CANARY_START_SESSION_TOKEN}"}}"#
        );
        Ok(StartedSession {
            session_id,
            response: Secret::new(response),
        })
    }
    async fn terminate_session(
        &self,
        _scope: &Scope<'_>,
        session_id: &str,
    ) -> Result<(), AppError> {
        self.terminate_calls.fetch_add(1, Ordering::SeqCst);
        lock(&self.terminated).push(session_id.to_owned());
        match lock(&self.terminate_error).clone() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

/// Runtime-free cooperative yield (core has no async runtime dependency).
struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}
