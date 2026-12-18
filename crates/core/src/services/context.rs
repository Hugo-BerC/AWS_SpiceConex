//! `ContextService`: the only writer of the `Context` (ADR-0008).
use super::audit::{audit_context, AuditRequest, AuditService};
use crate::domain::audit::{AuditAction, OpClass, Outcome};
use crate::domain::context::{Context, Generation, GenerationGate};
use crate::domain::patterns::ContextPatterns;
use crate::domain::region::{ProfileName, Region};
use crate::error::{AppError, ErrorKind};
use crate::ports::{
    AuditSink, AwsApi, Clock, CredentialSource, Credentials, ProfileInfo, ProfileKind,
    ProfileReport, Scope,
};
use std::sync::{Arc, Mutex, MutexGuard};
use time::Duration;
use tokio_util::sync::CancellationToken;

/// Credentials are refreshed when less than this remains (docs/11 section 2).
pub const REFRESH_BEFORE_EXPIRY: Duration = Duration::minutes(5);

/// A resolved context plus the in-memory credentials it runs under. Never serialised.
#[derive(Clone)]
pub struct Session {
    pub context: Context,
    credentials: Arc<Credentials>,
    gate: GenerationGate,
    cancel: CancellationToken,
}

impl Session {
    pub fn scope(&self) -> Scope<'_> {
        Scope {
            profile: self.context.profile.as_str(),
            region: &self.context.region,
            generation: self.context.generation,
            credentials: &self.credentials,
        }
    }

    /// False once the context changed or in-flight reads were cancelled.
    pub fn is_current(&self) -> bool {
        !self.cancel.is_cancelled() && self.gate.current() == self.context.generation
    }
}

struct State {
    session: Option<Session>,
    cancel: CancellationToken,
}

pub struct ContextService<A, C, S, K> {
    aws: Arc<A>,
    creds: Arc<C>,
    audit: Arc<AuditService<S, K>>,
    clock: Arc<K>,
    patterns: ContextPatterns,
    gate: GenerationGate,
    state: Mutex<State>,
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> ContextService<A, C, S, K> {
    pub fn new(
        aws: Arc<A>,
        creds: Arc<C>,
        audit: Arc<AuditService<S, K>>,
        clock: Arc<K>,
        patterns: ContextPatterns,
    ) -> Self {
        Self {
            aws,
            creds,
            audit,
            clock,
            patterns,
            gate: GenerationGate::default(),
            state: Mutex::new(State {
                session: None,
                cancel: CancellationToken::new(),
            }),
        }
    }

    /// Current time in Unix seconds (UTC), from the same clock as expiry checks.
    pub fn now_unix(&self) -> i64 {
        self.clock.now().unix_timestamp()
    }
    pub fn gate(&self) -> GenerationGate {
        self.gate.clone()
    }

    /// True when no marker pattern is configured (the UI shows its one-time notice).
    pub fn patterns_empty(&self) -> bool {
        self.patterns.is_empty()
    }
    pub fn current(&self) -> Option<Context> {
        self.lock().session.as_ref().map(|s| s.context.clone())
    }

    pub async fn list_profiles(&self) -> Result<Vec<ProfileInfo>, AppError> {
        self.creds.list_profiles().await
    }
    pub async fn profile_report(&self) -> Result<ProfileReport, AppError> {
        self.creds.profile_report().await
    }

    /// CLI facts for the Diagnostics panel (path, version, last runs).
    pub async fn diagnostics(&self, profile: &str) -> crate::ports::CliDiagnostics {
        self.creds.diagnostics(profile).await
    }
    /// The `region` configured for a profile, when it is a valid region code.
    pub async fn profile_region(&self, profile: &str) -> Option<String> {
        let r = self.creds.profile_region(profile).await?;
        crate::domain::region::Region::parse(&r)
            .ok()
            .map(|r| r.as_str().to_owned())
    }

    /// Validate, cancel in-flight reads, bump the generation, resolve, verify identity.
    /// Account ID and principal ARN come from STS, not from the profile file.
    pub async fn select_context(&self, profile: &str, region: &str) -> Result<Context, AppError> {
        let region = Region::parse(region)?;
        let (name, kind) = self.find_profile(profile).await?;
        if kind == ProfileKind::MfaUnsupported {
            return Err(AppError::unsupported(
                "Profiles with mfa_serial are not supported yet. Use IAM Identity Center.",
            ));
        }
        let (generation, cancel) = self.begin();
        let result = self.establish(&name, region, generation, &cancel).await;
        if let Err(e) = &result {
            self.audit_failure(AuditAction::ContextSelected, e).await;
        }
        result
    }

    /// Run `aws sso login` for `profile`. The caller re-selects the context afterwards.
    pub async fn sign_in(&self, profile: &str, cancel: &CancellationToken) -> Result<(), AppError> {
        let (name, _) = self.find_profile(profile).await?;
        let mut req = AuditRequest::new(AuditAction::SignIn, OpClass::Local);
        req.targets = vec![name.as_str().to_owned()];
        self.audit.record_intent(req.clone()).await?;
        let result = self.creds.sign_in(name.as_str(), cancel).await;
        let (outcome, kind) = match &result {
            Ok(()) => (Outcome::Success, None),
            Err(e) if e.kind == ErrorKind::Cancelled => (Outcome::Cancelled, Some(e.kind)),
            Err(e) => (Outcome::Failure, Some(e.kind)),
        };
        self.audit.record_outcome(req, outcome, kind).await?;
        result
    }

    /// The current session, refreshed once if under 5 minutes of credential life remain.
    pub async fn session(&self) -> Result<Session, AppError> {
        let s = self.snapshot()?;
        match s.credentials.expiration {
            Some(exp) if exp - self.clock.now() < REFRESH_BEFORE_EXPIRY => self.refresh().await,
            _ => Ok(s),
        }
    }

    /// Re-resolve credentials and re-verify the account. A different account invalidates the
    /// context (ADR-0008).
    pub async fn refresh(&self) -> Result<Session, AppError> {
        let old = self.snapshot()?;
        let profile = old.context.profile.as_str();
        let creds = Arc::new(self.creds.resolve(profile, &old.cancel).await?);
        let scope = Scope {
            credentials: &creds,
            ..old.scope()
        };
        let identity = self.aws.caller_identity(&scope).await?;
        if !old.is_current() {
            return Err(AppError::cancelled());
        }
        if identity.account_id != old.context.account_id {
            self.begin();
            let e = AppError::context_invalidated("Account changed after credential refresh");
            self.audit_failure_for(AuditAction::ContextSelected, &old.context, &e)
                .await;
            return Err(e);
        }
        let mut context = old.context.clone();
        context.principal_arn = identity.principal_arn;
        let fresh = Session {
            context,
            credentials: creds,
            gate: old.gate.clone(),
            cancel: old.cancel.clone(),
        };
        let mut st = self.lock();
        if !old.is_current() {
            return Err(AppError::cancelled());
        }
        st.session = Some(fresh.clone());
        Ok(fresh)
    }

    async fn establish(
        &self,
        name: &ProfileName,
        region: Region,
        generation: Generation,
        cancel: &CancellationToken,
    ) -> Result<Context, AppError> {
        let creds = Arc::new(self.creds.resolve(name.as_str(), cancel).await?);
        let scope = Scope {
            profile: name.as_str(),
            region: &region,
            generation,
            credentials: &creds,
        };
        let identity = self.aws.caller_identity(&scope).await?;
        let context = Context {
            profile: name.clone(),
            region,
            production: self
                .patterns
                .is_production(name.as_str(), &identity.account_id),
            matched_pattern: self
                .patterns
                .matched_production(name.as_str(), &identity.account_id),
            read_only: self
                .patterns
                .is_read_only(name.as_str(), &identity.account_id),
            account_id: identity.account_id,
            principal_arn: identity.principal_arn,
            generation,
        };
        if cancel.is_cancelled() || self.gate.current() != generation {
            return Err(AppError::cancelled());
        }
        let req = AuditRequest::new(AuditAction::ContextSelected, OpClass::Inspect)
            .with_context(&context);
        // Selecting a context only reads. When the audit log is unavailable (degraded start), the
        // read-only screens keep working: every Access and Execute action still fails closed on its
        // own intent record.
        match self.audit.record_outcome(req, Outcome::Success, None).await {
            Ok(_) => {}
            Err(e) if e.kind == crate::error::ErrorKind::AuditUnavailable => {}
            Err(e) => return Err(e),
        }
        let mut st = self.lock();
        if cancel.is_cancelled() || self.gate.current() != generation {
            return Err(AppError::cancelled());
        }
        st.session = Some(Session {
            context: context.clone(),
            credentials: creds,
            gate: self.gate.clone(),
            cancel: cancel.clone(),
        });
        Ok(context)
    }

    async fn find_profile(&self, profile: &str) -> Result<(ProfileName, ProfileKind), AppError> {
        let profiles = self.creds.list_profiles().await?;
        let names: Vec<String> = profiles.iter().map(|p| p.name.clone()).collect();
        let name = ProfileName::from_discovered(profile, &names)?;
        let kind = profiles
            .iter()
            .find(|p| p.name == profile)
            .map_or(ProfileKind::Static, |p| p.kind);
        Ok((name, kind))
    }

    /// Cancel in-flight reads, drop the session and move to the next generation.
    fn begin(&self) -> (Generation, CancellationToken) {
        let mut st = self.lock();
        st.cancel.cancel();
        st.cancel = CancellationToken::new();
        st.session = None;
        (self.gate.advance(), st.cancel.clone())
    }

    fn snapshot(&self) -> Result<Session, AppError> {
        self.lock()
            .session
            .clone()
            .ok_or_else(|| AppError::validation("No context selected"))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Best effort: the original error is more useful to the caller than an audit failure.
    async fn audit_failure(&self, action: AuditAction, e: &AppError) {
        let req = AuditRequest::new(action, OpClass::Inspect);
        let _ = self
            .audit
            .record_outcome(req, Outcome::Failure, Some(e.kind))
            .await;
    }

    async fn audit_failure_for(&self, action: AuditAction, ctx: &Context, e: &AppError) {
        let req = AuditRequest {
            context: Some(audit_context(ctx)),
            ..AuditRequest::new(action, OpClass::Inspect)
        };
        let _ = self
            .audit
            .record_outcome(req, Outcome::Failure, Some(e.kind))
            .await;
    }
}
