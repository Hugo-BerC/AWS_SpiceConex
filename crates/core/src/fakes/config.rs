//! Fakes for Create config file (ADR-0019): an Organization and an AWS CLI config file in memory.
use super::credentials::{CANARY_ACCESS_KEY_ID, CANARY_SECRET_KEY, CANARY_SESSION_TOKEN};
use super::lock;
use crate::domain::config_gen::OrgAccount;
use crate::error::AppError;
use crate::ports::{
    AwsConfigFile, CredentialSource, Credentials, OrgAccountsPage, OrgApi, ProfileInfo,
    ProfileKind, Scope,
};
use crate::secret::Secret;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Demo organization: six accounts, one suspended. Synthetic IDs and names.
pub const DEMO_ORG_ACCOUNTS: [(&str, &str, &str); 6] = [
    ("111111111111", "demo-management", "ACTIVE"),
    ("222222222222", "demo-shared-services", "ACTIVE"),
    ("333333333333", "demo-dev", "ACTIVE"),
    ("444444444444", "demo-stage", "ACTIVE"),
    ("555555555555", "demo-prod", "ACTIVE"),
    ("666666666666", "demo-old-sandbox", "SUSPENDED"),
];

/// Fake Organizations. Pages of `page_size` accounts; `deny` makes every call AccessDenied.
pub struct FakeOrganizations {
    pub accounts: Vec<OrgAccount>,
    pub page_size: usize,
    deny: AtomicBool,
    calls: AtomicUsize,
}

impl FakeOrganizations {
    pub fn new(accounts: Vec<OrgAccount>) -> Self {
        Self {
            accounts,
            page_size: 2,
            deny: AtomicBool::new(false),
            calls: AtomicUsize::new(0),
        }
    }
    pub fn demo() -> Self {
        Self::new(
            DEMO_ORG_ACCOUNTS
                .iter()
                .map(|(id, name, status)| OrgAccount {
                    id: (*id).to_owned(),
                    name: (*name).to_owned(),
                    status: (*status).to_owned(),
                })
                .collect(),
        )
    }
    pub fn set_denied(&self, deny: bool) {
        self.deny.store(deny, Ordering::SeqCst);
    }
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl OrgApi for FakeOrganizations {
    async fn list_accounts(
        &self,
        _scope: &Scope<'_>,
        next_token: Option<&str>,
    ) -> Result<OrgAccountsPage, AppError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.deny.load(Ordering::SeqCst) {
            return Err(AppError::access_denied(
                "organizations:ListAccounts",
                "not authorized to perform: organizations:ListAccounts",
            ));
        }
        let start: usize = next_token.and_then(|t| t.parse().ok()).unwrap_or(0);
        let end = (start + self.page_size.max(1)).min(self.accounts.len());
        Ok(OrgAccountsPage {
            accounts: self.accounts[start.min(end)..end].to_vec(),
            next_token: (end < self.accounts.len()).then(|| end.to_string()),
        })
    }
}

/// One recorded call of a `FakeConfigFile`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigCall {
    Backup(String),
    Set {
        profile: String,
        key: String,
        value: String,
    },
}

/// AWS CLI config file in memory. Records backups and `set` calls in order. `fail_on_set`
/// makes the n-th `set` (0-based) fail.
#[derive(Default)]
pub struct FakeConfigFile {
    pub profiles: Mutex<BTreeMap<String, BTreeMap<String, String>>>,
    calls: Mutex<Vec<ConfigCall>>,
    fail_on_set: Mutex<Option<usize>>,
    sets: AtomicUsize,
    /// Profiles `sign_in` was called for, in order.
    pub sign_ins: Mutex<Vec<String>>,
    /// When false, `backup` reports that no file exists.
    pub exists: AtomicBool,
}

impl FakeConfigFile {
    pub fn new() -> Self {
        let f = Self::default();
        f.exists.store(true, Ordering::SeqCst);
        f
    }
    pub fn put(&self, profile: &str, key: &str, value: &str) {
        lock(&self.profiles)
            .entry(profile.to_owned())
            .or_default()
            .insert(key.to_owned(), value.to_owned());
    }
    pub fn calls(&self) -> Vec<ConfigCall> {
        lock(&self.calls).clone()
    }
    pub fn fail_on_set(&self, n: Option<usize>) {
        *lock(&self.fail_on_set) = n;
    }
    pub fn profile_names(&self) -> Vec<String> {
        lock(&self.profiles).keys().cloned().collect()
    }
}

/// The profiles of the fake file, as the AWS CLI would list them. Sign-in always succeeds and
/// `resolve` returns the canary credentials for a known profile.
impl CredentialSource for FakeConfigFile {
    async fn list_profiles(&self) -> Result<Vec<ProfileInfo>, AppError> {
        Ok(self
            .profile_names()
            .into_iter()
            .map(|name| ProfileInfo {
                name,
                kind: ProfileKind::Sso,
            })
            .collect())
    }
    async fn resolve(
        &self,
        profile: &str,
        cancel: &CancellationToken,
    ) -> Result<Credentials, AppError> {
        if cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        if !lock(&self.profiles).contains_key(profile) {
            return Err(AppError::validation("Unknown profile"));
        }
        Ok(Credentials {
            access_key_id: Secret::new(CANARY_ACCESS_KEY_ID.to_owned()),
            secret_access_key: Secret::new(CANARY_SECRET_KEY.to_owned()),
            session_token: Some(Secret::new(CANARY_SESSION_TOKEN.to_owned())),
            expiration: None,
        })
    }
    async fn sign_in(&self, profile: &str, cancel: &CancellationToken) -> Result<(), AppError> {
        if cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        lock(&self.sign_ins).push(profile.to_owned());
        Ok(())
    }
}

impl AwsConfigFile for FakeConfigFile {
    fn path(&self) -> Option<String> {
        Some("/home/test/.aws/config".to_owned())
    }
    async fn read(
        &self,
        profiles: &[String],
        keys: &[&'static str],
    ) -> Result<Vec<Vec<Option<String>>>, AppError> {
        let g = lock(&self.profiles);
        Ok(profiles
            .iter()
            .map(|p| {
                keys.iter()
                    .map(|k| g.get(p).and_then(|m| m.get(*k)).cloned())
                    .collect()
            })
            .collect())
    }
    async fn backup(&self, suffix: &str) -> Result<Option<String>, AppError> {
        if !self.exists.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let path = format!("/home/test/.aws/config{suffix}");
        lock(&self.calls).push(ConfigCall::Backup(path.clone()));
        Ok(Some(path))
    }
    async fn set(&self, profile: &str, key: &str, value: &str) -> Result<(), AppError> {
        let n = self.sets.fetch_add(1, Ordering::SeqCst);
        if *lock(&self.fail_on_set) == Some(n) {
            return Err(AppError::credential_error(
                "The AWS CLI could not write the config file",
                "configure set failed",
            ));
        }
        lock(&self.calls).push(ConfigCall::Set {
            profile: profile.to_owned(),
            key: key.to_owned(),
            value: value.to_owned(),
        });
        self.put(profile, key, value);
        self.exists.store(true, Ordering::SeqCst);
        Ok(())
    }
}
