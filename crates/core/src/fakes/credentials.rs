use super::lock;
use crate::error::AppError;
use crate::ports::{CredentialSource, Credentials, ProfileInfo};
use crate::secret::Secret;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;

/// Canary values: tests assert these never appear in logs, audit, UI state, argv or errors.
pub const CANARY_ACCESS_KEY_ID: &str = "AKIACANARY0000000001";
pub const CANARY_SECRET_KEY: &str = "canary-secret-access-key-0001";
pub const CANARY_SESSION_TOKEN: &str = "canary-session-token-0001";

/// Fake credential source. `expired` makes `resolve` return `SignInRequired` until `sign_in` runs.
pub struct FakeCredentials {
    pub profiles: Vec<ProfileInfo>,
    pub expired: Mutex<bool>,
    pub expiration: Mutex<Option<OffsetDateTime>>,
    resolves: AtomicUsize,
    sign_ins: AtomicUsize,
    regions: Mutex<Vec<(String, String)>>,
}

impl FakeCredentials {
    pub fn new(profiles: Vec<ProfileInfo>) -> Self {
        Self {
            profiles,
            expired: Mutex::new(false),
            expiration: Mutex::new(None),
            resolves: AtomicUsize::new(0),
            sign_ins: AtomicUsize::new(0),
            regions: Mutex::new(Vec::new()),
        }
    }

    pub fn set_expired(&self, expired: bool) {
        *lock(&self.expired) = expired;
    }

    pub fn set_expiration(&self, at: Option<OffsetDateTime>) {
        *lock(&self.expiration) = at;
    }

    pub fn resolve_calls(&self) -> usize {
        self.resolves.load(Ordering::SeqCst)
    }

    /// The
    /// The region that `profile_region` reports for `profile`.
    pub fn set_region(&self, profile: &str, region: &str) {
        lock(&self.regions).push((profile.to_owned(), region.to_owned()));
    }
    pub fn sign_in_calls(&self) -> usize {
        self.sign_ins.load(Ordering::SeqCst)
    }
}

impl CredentialSource for FakeCredentials {
    async fn list_profiles(&self) -> Result<Vec<ProfileInfo>, AppError> {
        Ok(self.profiles.clone())
    }
    async fn profile_region(&self, profile: &str) -> Option<String> {
        lock(&self.regions)
            .iter()
            .rev()
            .find(|(p, _)| p == profile)
            .map(|(_, r)| r.clone())
    }

    async fn resolve(
        &self,
        profile: &str,
        cancel: &CancellationToken,
    ) -> Result<Credentials, AppError> {
        self.resolves.fetch_add(1, Ordering::SeqCst);
        if cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        if !self.profiles.iter().any(|p| p.name == profile) {
            return Err(AppError::validation("Unknown profile"));
        }
        if *lock(&self.expired) {
            return Err(AppError::sign_in_required("SSO Token has expired"));
        }
        Ok(Credentials {
            access_key_id: Secret::new(CANARY_ACCESS_KEY_ID.to_owned()),
            secret_access_key: Secret::new(CANARY_SECRET_KEY.to_owned()),
            session_token: Some(Secret::new(CANARY_SESSION_TOKEN.to_owned())),
            expiration: *lock(&self.expiration),
        })
    }

    async fn sign_in(&self, _profile: &str, cancel: &CancellationToken) -> Result<(), AppError> {
        self.sign_ins.fetch_add(1, Ordering::SeqCst);
        if cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        self.set_expired(false);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use crate::ports::ProfileKind;

    fn fake() -> FakeCredentials {
        FakeCredentials::new(vec![ProfileInfo {
            name: "dev".to_owned(),
            kind: ProfileKind::Sso,
        }])
    }

    #[tokio::test]
    async fn expired_then_sign_in_then_resolve() {
        let f = fake();
        let t = CancellationToken::new();
        f.set_expired(true);
        let e = f.resolve("dev", &t).await.err().map(|e| e.kind);
        assert_eq!(e, Some(ErrorKind::SignInRequired));
        assert!(f.sign_in("dev", &t).await.is_ok());
        let c = f.resolve("dev", &t).await;
        assert_eq!(
            c.map(|c| c.access_key_id.expose().clone()).ok().as_deref(),
            Some(CANARY_ACCESS_KEY_ID)
        );
    }

    #[tokio::test]
    async fn cancelled_token_cancels() {
        let f = fake();
        let t = CancellationToken::new();
        t.cancel();
        assert_eq!(
            f.sign_in("dev", &t).await.err().map(|e| e.kind),
            Some(ErrorKind::Cancelled)
        );
    }
}
