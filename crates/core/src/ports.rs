//! Ports: traits with a real adapter and a fake (docs/10 section 2).
//! Async methods return `impl Future + Send`; services are generic over the ports.
use crate::domain::audit::{AuditEntry, AuditRecord};
use crate::domain::context::Generation;
use crate::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use crate::domain::region::Region;
use crate::error::AppError;
use crate::secret::Secret;
use std::future::Future;
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;

/// Kind of AWS CLI profile, as discovered from the config file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileKind {
    Sso,
    Role,
    Static,
    Process,
    MfaUnsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileInfo {
    pub name: String,
    pub kind: ProfileKind,
}

/// Short-lived credentials. Never serialised, never printed.
pub struct Credentials {
    pub access_key_id: Secret<String>,
    pub secret_access_key: Secret<String>,
    pub session_token: Option<Secret<String>>,
    pub expiration: Option<OffsetDateTime>,
}

/// Identity returned by `sts:GetCallerIdentity`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub account_id: String,
    pub principal_arn: String,
}

/// What an AWS call runs under: credentials, region and the context generation they were built for.
pub struct Scope<'a> {
    pub profile: &'a str,
    pub region: &'a Region,
    pub generation: Generation,
    pub credentials: &'a Credentials,
}

/// One page of `DescribeInstanceInformation`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsmPage {
    pub items: Vec<SsmInstance>,
    pub next_token: Option<String>,
}

/// Read-only AWS operations of M2. No `StartSession` or `TerminateSession` here.
pub trait AwsApi: Send + Sync {
    fn caller_identity(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Identity, AppError>> + Send;

    fn describe_instance_information(
        &self,
        scope: &Scope<'_>,
        page_token: Option<&str>,
    ) -> impl Future<Output = Result<SsmPage, AppError>> + Send;

    fn describe_instances(
        &self,
        scope: &Scope<'_>,
        instance_ids: &[String],
    ) -> impl Future<Output = Result<Vec<Ec2Instance>, AppError>> + Send;
}

/// Credential resolution and sign-in through the AWS CLI.
pub trait CredentialSource: Send + Sync {
    fn list_profiles(&self) -> impl Future<Output = Result<Vec<ProfileInfo>, AppError>> + Send;

    fn resolve(
        &self,
        profile: &str,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<Credentials, AppError>> + Send;

    fn sign_in(
        &self,
        profile: &str,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

/// Append-only audit storage. The sink chains the entry onto the previous record.
pub trait AuditSink: Send + Sync {
    fn append(
        &self,
        entry: AuditEntry,
    ) -> impl Future<Output = Result<AuditRecord, AppError>> + Send;

    fn read_all(&self) -> impl Future<Output = Result<Vec<AuditRecord>, AppError>> + Send;
}

pub trait Clock: Send + Sync {
    fn now(&self) -> OffsetDateTime;
}
