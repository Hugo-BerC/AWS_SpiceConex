//! `SdkAws`: `AwsApi` over `aws-sdk-sts`, `aws-sdk-ssm` and `aws-sdk-ec2`.
use crate::errors::map_sdk_error;
use aws_credential_types::provider::SharedCredentialsProvider;
use aws_credential_types::Credentials as SdkCredentials;
use aws_smithy_async::rt::sleep::{SharedAsyncSleep, TokioSleep};
use aws_smithy_runtime_api::client::http::SharedHttpClient;
use aws_smithy_types::retry::RetryConfig;
use aws_smithy_types::timeout::TimeoutConfig;
use aws_types::region::Region as SdkRegion;
use aws_types::SdkConfig;
use core::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use core::domain::readiness::PingStatus;
use core::error::AppError;
use core::ports::{AwsApi, Identity, Scope, SsmPage};
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

/// IAM actions this adapter calls. The policy test compares them with `policies/`.
/// `sts:GetCallerIdentity` needs no permission and is not listed.
pub const ACTIONS_USED: &[&str] = &["ssm:DescribeInstanceInformation", "ec2:DescribeInstances"];

const SSM_PAGE_SIZE: i32 = 50;
const EC2_MAX_IDS: usize = 100;
const MAX_ATTEMPTS: u32 = 3;

/// Real implementation of the read-only AWS port.
#[derive(Clone, Default)]
pub struct SdkAws {
    http_client: Option<SharedHttpClient>,
    fast_retry: bool,
}

impl SdkAws {
    /// Production client: default HTTPS client, standard retry with the default backoff.
    pub fn new() -> Self {
        Self::default()
    }

    /// For tests: send requests through `client` (a replay client) and use a 1 ms initial backoff.
    pub fn with_http_client(client: SharedHttpClient) -> Self {
        Self {
            http_client: Some(client),
            fast_retry: true,
        }
    }

    /// Build the SDK configuration for one call. Credentials come from the scope, so a refresh is
    /// used at once and no client outlives its credentials.
    fn sdk_config(&self, scope: &Scope<'_>) -> SdkConfig {
        let c = scope.credentials;
        let expiry = c.expiration.map(SystemTime::from);
        let creds = SdkCredentials::new(
            c.access_key_id.expose().as_str(),
            c.secret_access_key.expose().as_str(),
            c.session_token.as_ref().map(|t| t.expose().clone()),
            expiry,
            "spiceconex",
        );
        let mut retry = RetryConfig::standard().with_max_attempts(MAX_ATTEMPTS);
        if self.fast_retry {
            retry = retry.with_initial_backoff(Duration::from_millis(1));
        }
        let timeouts = TimeoutConfig::builder()
            .operation_timeout(Duration::from_secs(20))
            .operation_attempt_timeout(Duration::from_secs(10))
            .connect_timeout(Duration::from_secs(5))
            .build();
        let mut builder = SdkConfig::builder()
            .behavior_version(
                aws_smithy_runtime_api::client::behavior_version::BehaviorVersion::latest(),
            )
            .region(SdkRegion::new(scope.region.as_str().to_owned()))
            .credentials_provider(SharedCredentialsProvider::new(creds))
            .retry_config(retry)
            .timeout_config(timeouts)
            .sleep_impl(SharedAsyncSleep::new(TokioSleep::new()));
        if let Some(h) = &self.http_client {
            builder = builder.http_client(h.clone());
        }
        builder.build()
    }
}

fn ping(status: Option<&aws_sdk_ssm::types::PingStatus>) -> PingStatus {
    use aws_sdk_ssm::types::PingStatus as P;
    match status {
        Some(P::Online) => PingStatus::Online,
        Some(P::ConnectionLost) => PingStatus::ConnectionLost,
        // `Inactive`, a missing value or a status added later: not reachable, never "ready".
        _ => PingStatus::Inactive,
    }
}

impl AwsApi for SdkAws {
    // Layer B (M3) implements the two session calls with a single attempt.
    async fn start_session(
        &self,
        _scope: &Scope<'_>,
        _request: &core::ports::StartSessionRequest,
    ) -> Result<core::ports::StartedSession, AppError> {
        Err(AppError::unsupported("StartSession is not wired yet"))
    }
    async fn terminate_session(
        &self,
        _scope: &Scope<'_>,
        _session_id: &str,
    ) -> Result<(), AppError> {
        Err(AppError::unsupported("TerminateSession is not wired yet"))
    }
    async fn caller_identity(&self, scope: &Scope<'_>) -> Result<Identity, AppError> {
        let client = aws_sdk_sts::Client::new(&self.sdk_config(scope));
        let out = client
            .get_caller_identity()
            .send()
            .await
            .map_err(|e| map_sdk_error("sts:GetCallerIdentity", &e))?;
        match (out.account(), out.arn()) {
            (Some(account), Some(arn)) => Ok(Identity {
                account_id: account.to_owned(),
                principal_arn: arn.to_owned(),
            }),
            _ => Err(AppError::network("GetCallerIdentity returned no identity")),
        }
    }

    async fn describe_instance_information(
        &self,
        scope: &Scope<'_>,
        page_token: Option<&str>,
    ) -> Result<SsmPage, AppError> {
        let client = aws_sdk_ssm::Client::new(&self.sdk_config(scope));
        let out = client
            .describe_instance_information()
            .max_results(SSM_PAGE_SIZE)
            .set_next_token(page_token.map(str::to_owned))
            .send()
            .await
            .map_err(|e| map_sdk_error("ssm:DescribeInstanceInformation", &e))?;
        let items = out
            .instance_information_list()
            .iter()
            .filter_map(|i| {
                Some(SsmInstance {
                    id: i.instance_id()?.to_owned(),
                    ping: ping(i.ping_status()),
                    agent_version: i.agent_version().map(str::to_owned),
                    platform: i.platform_name().map(str::to_owned),
                    computer_name: i.computer_name().map(str::to_owned),
                    ip_address: i.ip_address().map(str::to_owned),
                })
            })
            .collect();
        Ok(SsmPage {
            items,
            next_token: out.next_token().map(str::to_owned),
        })
    }

    async fn describe_instances(
        &self,
        scope: &Scope<'_>,
        instance_ids: &[String],
    ) -> Result<Vec<Ec2Instance>, AppError> {
        if instance_ids.len() > EC2_MAX_IDS {
            return Err(AppError::validation("At most 100 instance IDs per request"));
        }
        let client = aws_sdk_ec2::Client::new(&self.sdk_config(scope));
        let mut found = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let out = client
                .describe_instances()
                .set_instance_ids((!instance_ids.is_empty()).then(|| instance_ids.to_vec()))
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("ec2:DescribeInstances", &e))?;
            for instance in out.reservations().iter().flat_map(|r| r.instances()) {
                let Some(id) = instance.instance_id() else {
                    continue;
                };
                let tags: BTreeMap<String, String> = instance
                    .tags()
                    .iter()
                    .filter_map(|t| {
                        Some((
                            t.key()?.to_owned(),
                            t.value().unwrap_or_default().to_owned(),
                        ))
                    })
                    .collect();
                found.push(Ec2Instance {
                    id: id.to_owned(),
                    state: instance
                        .state()
                        .and_then(|s| s.name())
                        .map_or("unknown", |n| n.as_str())
                        .to_owned(),
                    private_ip: instance.private_ip_address().map(str::to_owned),
                    tags,
                });
            }
            token = out.next_token().map(str::to_owned);
            if token.is_none() {
                return Ok(found);
            }
        }
    }
}
