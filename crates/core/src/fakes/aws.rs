use super::lock;
use crate::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use crate::error::AppError;
use crate::ports::{AwsApi, Identity, Scope, SsmPage};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Number of calls per operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CallCounts {
    pub identity: usize,
    pub ssm: usize,
    pub ec2: usize,
}

/// Fake AWS backend. SSM pages are served by index; the page token is the next index.
pub struct FakeAws {
    pub identity: Identity,
    pub ssm_pages: Vec<Vec<SsmInstance>>,
    pub ec2_instances: Vec<Ec2Instance>,
    pub deny_ssm: bool,
    pub deny_ec2: bool,
    pub identity_error: Mutex<Option<AppError>>,
    identity_override: Mutex<Option<Identity>>,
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
        }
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
}
